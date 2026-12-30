use std::path::PathBuf;

use landscape_common::{
    config_service::iface::IfaceCpuSoftBalance, database::error::DbError,
    lan_service::lan_ipv6::mark_wan_iid,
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
pub(crate) fn setting_iface_balance(
    iface_name: &str,
    balance: IfaceCpuSoftBalance,
) -> Result<(), DbError> {
    let queues_path = PathBuf::from(format!("/sys/class/net/{}/queues", iface_name));
    if !queues_path.exists() {
        return Ok(());
    }

    let mut failures: Vec<String> = Vec::new();
    // (路径, 原值)：失败时按相反顺序还原。
    let mut applied: Vec<(PathBuf, String)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(queues_path) {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();

            let targets: Vec<(PathBuf, &str, &str)> = if name.starts_with("tx-") {
                vec![(entry.path().join("xps_cpus"), balance.xps.as_str(), "xps_cpus")]
            } else if name.starts_with("rx-") {
                vec![(entry.path().join("rps_cpus"), balance.rps.as_str(), "rps_cpus")]
            } else {
                continue;
            };

            for (path, value, label) in targets {
                if !path.exists() {
                    continue;
                }
                let previous = std::fs::read_to_string(&path).unwrap_or_default();
                match std::fs::write(&path, value) {
                    Ok(()) => applied.push((path, previous)),
                    Err(e) => {
                        tracing::error!(
                            "setting {} for {} at {:?} error: {:?}",
                            label,
                            name,
                            path,
                            e
                        );
                        failures.push(format!("{} ({})", path.to_string_lossy(), e));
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

    Err(DbError::Internal(format!(
        "failed to apply xps_rps on '{}': {}",
        iface_name,
        failures.join(", ")
    )))
}

pub fn cpu_nums() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

#[cfg(test)]
mod tests {

    use landscape_common::config_service::iface::IfaceCpuSoftBalance;

    use super::setting_iface_balance;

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
}
