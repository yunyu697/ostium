use std::path::PathBuf;

use landscape_common::{
    config_service::iface::IfaceCpuSoftBalance, lan_service::lan_ipv6::mark_wan_iid,
};

pub mod dhcpv4_client;
pub mod ipv6pd_client;
pub mod pppd_service;
pub mod pppoe_client;
pub mod wan_route_service;

/// Generate a WAN namespace IID for IPv6 PD / static NAT6 sharing.
pub fn generate_wan_iid() -> u64 {
    mark_wan_iid(rand::random::<u64>())
}

/// 写 XPS/RPS 位图。
///
/// 以前队列文件写失败只 `tracing::error!` 一条仍然 `Ok(())`，上层据此把「设了」写进配置库，
/// 设备侧其实没变。现在按「先记原值 → 写 → 失败即把已写的队列还原」的顺序做，
/// 失败要连带回滚，不能把网卡停在半套值上。
///
/// 注意：`xps_cpus` 在 virtio 等虚拟网卡上可能"文件在、写不进"（内核返回 ENOENT），
/// 这种情况同样算失败——不假装设成功了。
///
/// 位图为空串（`""`）表示**这一侧不动**：网卡不支持 TX 队列亲和时，前端只提交 RX 那一半，
/// 不能因为「再写一遍 xps」把整次保存连带失败。
///
/// 失败时用 [`BalanceApplyFailure`] 说明是**哪一侧**写不进，界面据此只停用那一段。
pub(crate) fn setting_iface_balance(
    iface_name: &str,
    balance: IfaceCpuSoftBalance,
) -> Result<(), BalanceApplyFailure> {
    let queues_path = PathBuf::from(format!("/sys/class/net/{}/queues", iface_name));
    if !queues_path.exists() {
        return Ok(());
    }

    let mut failures: Vec<String> = Vec::new();
    let mut failed_sides: Vec<&'static str> = Vec::new();
    // (路径, 原值)：失败时按相反顺序还原。
    let mut applied: Vec<(PathBuf, String)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(queues_path) {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();

            // 空串＝这一侧不动（网卡不支持时前端只提交还能写的那一半）
            let (side, file): (&'static str, &str) = if name.starts_with("tx-") {
                ("xps", "xps_cpus")
            } else if name.starts_with("rx-") {
                ("rps", "rps_cpus")
            } else {
                continue;
            };
            let value = if side == "xps" { balance.xps.as_str() } else { balance.rps.as_str() };
            if value.is_empty() {
                continue;
            }

            let path = entry.path().join(file);
            if !path.exists() {
                continue;
            }
            let previous = std::fs::read_to_string(&path).unwrap_or_default();
            match std::fs::write(&path, value) {
                Ok(()) => applied.push((path, previous)),
                Err(e) => {
                    tracing::error!("setting {} for {} at {:?} error: {:?}", file, name, path, e);
                    failures.push(format!("{} ({})", path.to_string_lossy(), e));
                    if !failed_sides.contains(&side) {
                        failed_sides.push(side);
                    }
                }
            }
        }
    }

    if failures.is_empty() {
        return Ok(());
    }

    for (path, previous) in applied.iter().rev() {
        if previous.is_empty() {
            continue;
        }
        if let Err(e) = std::fs::write(path, previous) {
            tracing::error!("rollback {:?} to {:?} error: {:?}", path, previous, e);
        }
    }

    Err(BalanceApplyFailure {
        sides: failed_sides,
        detail: format!("failed to apply xps_rps on '{}': {}", iface_name, failures.join(", ")),
    })
}

/// 队列亲和写入失败：`sides` 指出是哪一侧（`xps` = TX 队列亲和、`rps` = RX 队列亲和）写不进，
/// `detail` 保留最初失败明细（sysfs 路径 + errno）。
#[derive(Debug)]
pub(crate) struct BalanceApplyFailure {
    pub sides: Vec<&'static str>,
    pub detail: String,
}

impl BalanceApplyFailure {
    /// `iface.apply_failed` 的 `attr`：单侧失败就报那一侧，两侧都失败才用合并名，
    /// 界面据此只停用真写不进的那一段。
    pub fn attr_label(&self) -> String {
        if self.sides.len() == 1 { self.sides[0].to_string() } else { "xps_rps".to_string() }
    }
}

impl std::fmt::Display for BalanceApplyFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.detail)
    }
}

pub fn cpu_nums() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

#[cfg(test)]
mod tests {

    use landscape_common::config_service::iface::IfaceCpuSoftBalance;

    use super::{BalanceApplyFailure, setting_iface_balance};

    #[test]
    fn test_setting_balance() {
        setting_iface_balance("ens6", IfaceCpuSoftBalance { xps: "6".into(), rps: "6".into() })
            .unwrap();
    }

    #[test]
    fn test_reset_balance() {
        setting_iface_balance("ens6", IfaceCpuSoftBalance { xps: "0".into(), rps: "0".into() })
            .unwrap();
    }

    #[test]
    fn test_failure_attr_label() {
        let one = BalanceApplyFailure { sides: vec!["xps"], detail: String::new() };
        assert_eq!(one.attr_label(), "xps");
        let one_rps = BalanceApplyFailure { sides: vec!["rps"], detail: String::new() };
        assert_eq!(one_rps.attr_label(), "rps");
        let both = BalanceApplyFailure { sides: vec!["xps", "rps"], detail: String::new() };
        assert_eq!(both.attr_label(), "xps_rps");
    }
}
