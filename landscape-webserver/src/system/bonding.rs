//! 链路聚合（bonding / LACP）。
//!
//! 这一层只做三件事：把几个空着的物理口并成一个聚合口、按 sysfs 如实报每个成员的状态、
//! 失败时按相反顺序撤回。成员准入、模式集合与边界都写在
//! `docs/design/bonding-2026-12-26.md`，本文件只在代码里照着判。
//!
//! 为什么拒绝「带地址的口」：有地址说明这个口正在被谁用（管理面、静态 LAN、WAN），
//! 把它拉进 bond 会让那份配置瞬间失联。挡在准入这一层，界面上就不需要一句劝阻。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

const CONFIG_FILE: &str = "bonding.json";
const MIN_SLAVES: usize = 2;
const MAX_SLAVES: usize = 8;
const MAX_IFACE_NAME: usize = 15;
const MIN_MIIMON_MS: u16 = 10;
const MAX_MIIMON_MS: u16 = 1000;
const DEFAULT_MIIMON_MS: u16 = 100;

/// 两个模式的内核名字，同时也是接口里 `mode` 的取值。
const MODE_LACP: &str = "802.3ad";
const MODE_ACTIVE_BACKUP: &str = "active-backup";

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BondingConfig {
    pub bond: Option<Bond>,
}

/// 落盘形态：模式存内核名字符串，读的时候再校验，避免 serde 枚举拒收时吐英文 `unknown variant`。
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Bond {
    pub name: String,
    pub mode: String,
    pub miimon_ms: u16,
    pub slaves: Vec<String>,
    pub created_at: u64,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct BondCreateInput {
    pub name: String,
    /// `802.3ad` 或 `active-backup`。
    pub mode: String,
    pub slaves: Vec<String>,
    /// 留空用默认 100 ms。
    pub miimon_ms: Option<u16>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct BondSlaveView {
    pub name: String,
    /// `up` / `down`；读不到是 null。
    pub operstate: Option<String>,
    pub carrier: Option<bool>,
    /// Mbps；读不到或非正数是 null。
    pub speed_mbps: Option<i64>,
    /// `full` / `half`；读不到是 null。
    pub duplex: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct BondView {
    /// sysfs 里这个聚合口是否存在。配置有、现场没有时是 false（如实报，不修补）。
    pub present: bool,
    pub name: String,
    pub mode: String,
    pub miimon_ms: u16,
    pub slaves: Vec<BondSlaveView>,
    /// 当前承载流量的成员；主备模式下就是「主的那个」。
    pub active_slave: Option<String>,
    pub operstate: String,
    pub created_at: u64,
}

/// 能当成员的口。
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct BondCandidate {
    pub name: String,
    pub operstate: Option<String>,
    pub speed_mbps: Option<i64>,
    pub carrier: Option<bool>,
}

/// 不能当成员的口，附上一条可翻译的原因码。
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct BondBlocked {
    pub name: String,
    /// `has_address` / `in_bridge` / `has_upper` / `not_ethernet`
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct BondingSnapshot {
    pub bond: Option<BondView>,
    pub candidates: Vec<BondCandidate>,
    pub blocked: Vec<BondBlocked>,
    /// Linux 且 `ip` 可用、内核有 bonding 模块。
    pub supported: bool,
    pub unsupported_reason: Option<String>,
    pub min_slaves: usize,
    pub max_slaves: usize,
    pub modes: Vec<String>,
    pub default_miimon_ms: u16,
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn sysfs(name: &str) -> PathBuf {
    Path::new("/sys/class/net").join(name)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_config() -> BondingConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_config(config: &BondingConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(config).map_err(|e| format!("序列化失败：{e}"))?;
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

fn read_trim(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|raw| raw.trim().to_string()).filter(|s| !s.is_empty())
}

fn read_i64(path: &Path) -> Option<i64> {
    read_trim(path).and_then(|s| s.parse::<i64>().ok())
}

/// `bonding/mode` 是 `802.3ad [balance-rr]` 这种带方括号标记的行，取方括号里的值。
fn parse_mode_line(raw: &str) -> Option<String> {
    let marked =
        raw.split_whitespace().find(|token| token.starts_with('[') && token.ends_with(']'));
    match marked {
        Some(token) => Some(token.trim_matches(|c| c == '[' || c == ']').to_string()),
        // 没有标记行时退回第一个词，保证「读到什么就报什么」。
        None => raw.split_whitespace().next().map(|s| s.to_string()),
    }
}

fn supported_mode(mode: &str) -> bool {
    mode == MODE_LACP || mode == MODE_ACTIVE_BACKUP
}

fn normalize_mode(raw: &str) -> Result<String, String> {
    let mode = raw.trim();
    if mode.is_empty() {
        return Err(format!("模式不能为空（可选 {MODE_LACP} 或 {MODE_ACTIVE_BACKUP}）"));
    }
    if !supported_mode(mode) {
        return Err(format!(
            "不支持的模式 {mode}：只提供 {MODE_LACP}（需交换机配 LACP）与 {MODE_ACTIVE_BACKUP}（主备，交换机不用配）"
        ));
    }
    Ok(mode.to_string())
}

fn valid_iface_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_IFACE_NAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn normalize_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if !valid_iface_name(name) {
        return Err(format!("聚合口名字不合法（1–{MAX_IFACE_NAME} 个字符，仅字母、数字、_ -）"));
    }
    Ok(name.to_string())
}

fn normalize_slaves(raw: &[String]) -> Result<Vec<String>, String> {
    let mut slaves: Vec<String> = Vec::new();
    for item in raw {
        let name = item.trim();
        if !valid_iface_name(name) {
            return Err(format!(
                "成员接口名 {item} 不合法（1–{MAX_IFACE_NAME} 个字符，仅字母、数字、_ -）"
            ));
        }
        if slaves.iter().any(|s| s == name) {
            return Err(format!("成员 {name} 重复"));
        }
        slaves.push(name.to_string());
    }
    if slaves.len() < MIN_SLAVES {
        return Err(format!("至少需要 {MIN_SLAVES} 个成员口"));
    }
    if slaves.len() > MAX_SLAVES {
        return Err(format!("成员口最多 {MAX_SLAVES} 个"));
    }
    Ok(slaves)
}

fn validate_input(input: &BondCreateInput) -> Result<Bond, String> {
    let name = normalize_name(&input.name)?;
    if name == "br-lan" {
        return Err("聚合口不能用 LAN 桥的名字".into());
    }
    let mode = normalize_mode(&input.mode)?;
    let slaves = normalize_slaves(&input.slaves)?;
    if slaves.iter().any(|s| s == &name) {
        return Err(format!("成员里不能包含聚合口自己（{name}）"));
    }
    let miimon_ms = input.miimon_ms.unwrap_or(DEFAULT_MIIMON_MS);
    if !(MIN_MIIMON_MS..=MAX_MIIMON_MS).contains(&miimon_ms) {
        return Err(format!("链路检测间隔必须在 {MIN_MIIMON_MS}–{MAX_MIIMON_MS} 毫秒之间"));
    }
    Ok(Bond { name, mode, miimon_ms, slaves, created_at: 0 })
}

fn slaves_from_line(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(|s| s.to_string()).collect()
}

/// 这个地址算不算「口正在被使用」。
///
/// IPv6 链路本地（`fe80::/10`）是内核给每个 up 起来的以太网口自动配的，物理网卡
/// 天生就有一条，它不代表这个口被谁在用。按「有地址=在用」判会把所有实际网口都挡
/// 在门外（220 上把 veth 对端 up 之后就是这么撞上的）。IPv4 地址与全局 IPv6 才是
/// 真在被使用的证据。
fn addr_counts_as_in_use(family: &str, local: &str) -> bool {
    match family {
        "inet" => !local.is_empty(),
        "inet6" => {
            let lower = local.to_ascii_lowercase();
            !local.is_empty() && !lower.starts_with("fe80:") && !lower.starts_with("fe80::")
        }
        _ => false,
    }
}

/// 成员口能否进聚合口的判据：只看事实，不读系统（AGENTS §11 硬句 R-6038e830）。
/// 以太网口（ARPHRD_ETHER=1）→ 不在桥/聚合口里（`master`/`bonding`/`bridge` 任一存在）
/// → 没有上层（`upper_*`，VLAN 等）→ 没有在用地址。
fn block_reason_from(
    type_id: Option<i64>,
    attached: bool,
    has_upper: bool,
    in_use_addresses: bool,
) -> Option<&'static str> {
    if type_id != Some(1) {
        return Some("not_ethernet");
    }
    if attached {
        return Some("in_bridge");
    }
    if has_upper {
        return Some("has_upper");
    }
    if in_use_addresses {
        return Some("has_address");
    }
    None
}

/// 一个口为什么不能当成员；能当成员时返回 None。
fn block_reason(name: &str, in_use_addresses: bool) -> Option<&'static str> {
    let dir = sysfs(name);
    // 只让以太网口做成员：`type` 读出来是 ARPHRD_ETHER(1) 才算。这一条同时把
    // 回环（772）、tun / tailscale / zerotier（点对点）挡在外面；veth 与 dummy
    // 是以太网口，物理上能进 bond，容器与虚拟化场景要用，所以不再按「有没有
    // `device` 目录」来判断——那是按「是不是物理网卡」来的，会把 veth 一并误挡。
    let type_id = read_i64(&dir.join("type"));
    let attached =
        dir.join("master").exists() || dir.join("bonding").exists() || dir.join("bridge").exists();
    let has_upper = fs::read_dir(&dir)
        .map(|entries| {
            entries.flatten().any(|entry| entry.file_name().to_string_lossy().starts_with("upper_"))
        })
        .unwrap_or(false);
    block_reason_from(type_id, attached, has_upper, in_use_addresses)
}

fn slave_view_at(dir: &Path, name: &str) -> BondSlaveView {
    BondSlaveView {
        name: name.to_string(),
        operstate: read_trim(&dir.join("operstate")),
        carrier: read_i64(&dir.join("carrier")).map(|v| v == 1),
        speed_mbps: read_i64(&dir.join("speed")).filter(|v| *v > 0),
        duplex: read_trim(&dir.join("duplex")),
    }
}

fn slave_view(name: &str) -> BondSlaveView {
    slave_view_at(&sysfs(name), name)
}

fn bond_view(bond: &Bond) -> BondView {
    let dir = sysfs(&bond.name);
    let present = dir.exists();
    let live_slaves = read_trim(&dir.join("bonding/slaves")).map(|raw| slaves_from_line(&raw));
    let slaves: Vec<BondSlaveView> = match live_slaves {
        Some(ref names) if !names.is_empty() => names.iter().map(|n| slave_view(n)).collect(),
        // 现场没有这个聚合口时，成员状态一律 missing，不拿配置文件冒充实时状态。
        _ => bond.slaves.iter().map(|n| slave_view(n)).collect(),
    };
    let mode = read_trim(&dir.join("bonding/mode"))
        .and_then(|raw| parse_mode_line(&raw))
        .unwrap_or_else(|| bond.mode.clone());
    BondView {
        present,
        name: bond.name.clone(),
        mode,
        miimon_ms: bond.miimon_ms,
        slaves,
        active_slave: read_trim(&dir.join("bonding/active_slave")).filter(|s| !s.is_empty()),
        operstate: read_trim(&dir.join("operstate")).unwrap_or_else(|| "unknown".to_string()),
        created_at: bond.created_at,
    }
}

fn kernel_bonding_ready() -> bool {
    Path::new("/sys/class/net/bonding_masters").exists()
        || Path::new("/sys/module/bonding").exists()
        || Path::new("/sys/class/net/bond0/bonding").exists()
}

async fn run_ip(args: &[&str]) -> Result<(), String> {
    let (code, out, err) = run_timeout("ip", args, 12).await?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out } else { err };
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            format!("ip {} 失败（code={code}）", args.join(" "))
        } else {
            detail.to_string()
        });
    }
    Ok(())
}

async fn ip_available() -> bool {
    matches!(run_timeout("ip", &["-V"], 3).await, Ok((0, _, _)))
}

/// 逐条执行创建步骤，失败时按相反顺序撤回已经做成的那部分。
async fn create_link(bond: &Bond) -> Result<(), String> {
    let miimon = bond.miimon_ms.to_string();
    let mut link_args = vec![
        "link",
        "add",
        "name",
        bond.name.as_str(),
        "type",
        "bond",
        "mode",
        bond.mode.as_str(),
        "miimon",
        miimon.as_str(),
    ];
    if bond.mode == MODE_LACP {
        // 1 秒一次 LACPDU，对端掉线更快被发现；主备模式不需要这个参数。
        link_args.extend_from_slice(&["lacp_rate", "fast"]);
    }
    run_ip(&link_args).await.map_err(|e| format!("创建聚合口失败：{e}"))?;

    let mut joined: Vec<String> = Vec::new();
    for slave in &bond.slaves {
        // 内核不接受「up 着的口」进聚合口（`Device can not be enslaved while up`）：
        // 现网里空闲口常被 NetworkManager / systemd 拉成 up，所以先 down 再加。
        // 聚合口 up 之后，内核会把成员重新拉起，不需要手工补 up。
        if let Err(error) = run_ip(&["link", "set", slave, "down"]).await {
            teardown(&bond.name, &joined).await;
            return Err(format!("把 {slave} 置为 down 失败：{error}"));
        }
        if let Err(error) = run_ip(&["link", "set", slave, "master", bond.name.as_str()]).await {
            teardown(&bond.name, &joined).await;
            return Err(format!("把 {slave} 加入聚合口失败：{error}"));
        }
        joined.push(slave.clone());
    }
    if let Err(error) = run_ip(&["link", "set", bond.name.as_str(), "up"]).await {
        teardown(&bond.name, &bond.slaves).await;
        return Err(format!("拉起聚合口失败：{error}"));
    }
    Ok(())
}

/// 撤回：先 down 再解绑成员再删口。每一步都不再判错——本来就可能只做成一半。
async fn teardown(name: &str, slaves: &[String]) {
    let _ = run_ip(&["link", "set", name, "down"]).await;
    for slave in slaves {
        let _ = run_ip(&["link", "set", slave, "nomaster"]).await;
    }
    let _ = run_ip(&["link", "delete", name]).await;
}

async fn build_candidates() -> (Vec<BondCandidate>, Vec<BondBlocked>) {
    let mut candidates = Vec::new();
    let mut blocked = Vec::new();
    let Ok(entries) = fs::read_dir(Path::new("/sys/class/net")) else {
        return (candidates, blocked);
    };
    let mut names: Vec<String> =
        entries.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect();
    names.sort();

    // 有没有地址要问内核：`ip -j addr show` 一次拿全，避免逐口 fork。
    let addresses: Vec<(String, bool)> = match run_timeout("ip", &["-j", "addr", "show"], 8).await {
        Ok((0, out, _)) => serde_json::from_str::<Vec<serde_json::Value>>(&out)
            .map(|list| {
                list.into_iter()
                    .filter_map(|entry| {
                        let ifname = entry.get("ifname")?.as_str()?.to_string();
                        let has = entry
                            .get("addr_info")
                            .and_then(|v| v.as_array())
                            .map(|items| {
                                items.iter().any(|info| {
                                    addr_counts_as_in_use(
                                        info.get("family").and_then(|v| v.as_str()).unwrap_or(""),
                                        info.get("local").and_then(|v| v.as_str()).unwrap_or(""),
                                    )
                                })
                            })
                            .unwrap_or(false);
                        Some((ifname, has))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    for name in names {
        let has_addr =
            addresses.iter().find(|(n, _)| n == &name).map(|(_, has)| *has).unwrap_or(false);
        match block_reason(&name, has_addr) {
            Some(reason) => blocked.push(BondBlocked { name, reason: reason.to_string() }),
            None => {
                let dir = sysfs(&name);
                candidates.push(BondCandidate {
                    operstate: read_trim(&dir.join("operstate")),
                    speed_mbps: read_i64(&dir.join("speed")).filter(|v| *v > 0),
                    carrier: read_i64(&dir.join("carrier")).map(|v| v == 1),
                    name,
                })
            }
        }
    }
    (candidates, blocked)
}

/// bonding 是不是真能用。模块没加载时先试着 `modprobe` 一次再复核——Debian / 部分
/// 发行版把 bonding 编成模块，不加载时 `/sys/class/net/bonding_masters` 根本不存在，
/// 直接判「内核不支持」会让一个只差一条 modprobe 的功能在界面上显示为不可用。
/// 加载模块本身无副作用（不建口、不改配置），所以现场与接口两处都走这条。
async fn ensure_bonding_module() -> bool {
    if kernel_bonding_ready() {
        return true;
    }
    let _ = run_timeout("modprobe", &["bonding"], 8).await;
    kernel_bonding_ready()
}

async fn snapshot_supported() -> (bool, Option<String>) {
    if !cfg!(target_os = "linux") {
        return (false, Some("链路聚合只在 Linux 主机上可用".into()));
    }
    if !ensure_bonding_module().await {
        return (false, Some("内核没有 bonding 模块，无法创建聚合口".into()));
    }
    (true, None)
}

#[utoipa::path(
    get,
    path = "/bonding",
    tag = "System Config",
    operation_id = "get_bonding",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<BondingSnapshot>)))
)]
pub async fn get_bonding() -> LandscapeApiResult<BondingSnapshot> {
    let config = load_config();
    let (candidates, blocked) =
        if cfg!(target_os = "linux") { build_candidates().await } else { (Vec::new(), Vec::new()) };
    let ip_ok = cfg!(target_os = "linux") && ip_available().await;
    let (supported, unsupported_reason) = snapshot_supported().await;
    let supported = supported && ip_ok;
    let unsupported_reason = match (supported, unsupported_reason) {
        (true, _) => None,
        (false, Some(reason)) => Some(reason),
        (false, None) => Some("主机缺少 iproute2 的 ip 命令，无法创建聚合口".into()),
    };
    LandscapeApiResp::success(BondingSnapshot {
        bond: config.bond.as_ref().map(bond_view),
        candidates,
        blocked,
        supported,
        unsupported_reason,
        min_slaves: MIN_SLAVES,
        max_slaves: MAX_SLAVES,
        modes: vec![MODE_LACP.to_string(), MODE_ACTIVE_BACKUP.to_string()],
        default_miimon_ms: DEFAULT_MIIMON_MS,
    })
}

#[utoipa::path(
    post,
    path = "/bonding",
    tag = "System Config",
    operation_id = "create_bonding",
    request_body = BondCreateInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<BondView>)))
)]
pub async fn create_bonding(
    State(_app): State<LandscapeApp>,
    Json(input): Json<BondCreateInput>,
) -> LandscapeApiResult<BondView> {
    let mut bond = validate_input(&input).map_err(LandscapeApiError::BondingInvalid)?;
    let (supported, reason) = snapshot_supported().await;
    if !supported {
        return Err(LandscapeApiError::BondingInvalid(
            reason.unwrap_or_else(|| "当前主机不支持链路聚合".into()),
        ));
    }

    let _guard = LOCK.lock().await;
    let mut config = load_config();
    if config.bond.is_some() {
        return Err(LandscapeApiError::BondingConflict(
            "已经有一个聚合口，先拆掉旧的再建新的".into(),
        ));
    }
    if sysfs(&bond.name).exists() {
        return Err(LandscapeApiError::BondingConflict(format!("接口 {} 已经存在", bond.name)));
    }
    // 成员再按现场复核一遍：上次 GET 到这次 POST 之间，口可能已经被人配了地址或挂进桥。
    let (candidates, _) = build_candidates().await;
    for slave in &bond.slaves {
        if candidates.iter().any(|c| &c.name == slave) {
            continue;
        }
        let reason = match block_reason(slave, true) {
            Some("in_bridge") => "已在某个桥或聚合口里",
            Some("has_upper") => "上面挂了 VLAN",
            Some("has_address") => "正在使用（已有地址）",
            Some("not_ethernet") => "不是以太网口",
            _ => "不是可用的网口",
        };
        return Err(LandscapeApiError::BondingInvalid(format!("成员 {slave} {reason}")));
    }

    create_link(&bond).await.map_err(LandscapeApiError::BondingApplyFailed)?;
    bond.created_at = now_secs();
    config.bond = Some(bond.clone());
    if let Err(error) = write_config(&config) {
        // 配置没落盘就别留下一个「重启就消失」的聚合口。
        teardown(&bond.name, &bond.slaves).await;
        return Err(LandscapeApiError::BondingStore(error));
    }
    LandscapeApiResp::success(bond_view(&bond))
}

#[utoipa::path(
    delete,
    path = "/bonding",
    tag = "System Config",
    operation_id = "delete_bonding",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Vec<String>>)))
)]
pub async fn delete_bonding(State(_app): State<LandscapeApp>) -> LandscapeApiResult<Vec<String>> {
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let Some(bond) = config.bond.clone() else {
        // 已经拆过就再拆一次也算成功：重复点「拆分」（或网络重试导致重复请求）不该
        // 换来一句 400。顺带把内核里可能残留的同名口清掉，避免「配置空、内核有」。
        let live = bond_masters(read_trim(Path::new("/sys/class/net/bonding_masters")).as_deref());
        return match clear_bond_masters(live, &mut config).await {
            Ok(out) => LandscapeApiResp::success(out),
            Err(error) => Err(LandscapeApiError::BondingStore(error)),
        };
    };
    // 现场成员优先：用户可能手工加过一条腿，拆的时候要一起解绑。
    let live = read_trim(&sysfs(&bond.name).join("bonding/slaves"))
        .map(|raw| slaves_from_line(&raw))
        .filter(|names| !names.is_empty())
        .unwrap_or_else(|| bond.slaves.clone());
    teardown(&bond.name, &live).await;
    config.bond = None;
    write_config(&config).map_err(LandscapeApiError::BondingStore)?;
    LandscapeApiResp::success(live)
}

/// 拆分时没有落盘配置也照样成功：清掉 `bonding_masters` 里的残留口，返回空列表。
fn bond_masters(raw: Option<&str>) -> Vec<String> {
    raw.map(slaves_from_line).unwrap_or_default()
}

async fn clear_bond_masters(
    live: Vec<String>,
    config: &mut BondingConfig,
) -> Result<Vec<String>, String> {
    for name in &live {
        teardown(name, &[]).await;
    }
    if !live.is_empty() {
        write_config(config)?;
    }
    Ok(Vec::new())
}

/// 启动时按落盘配置重建。失败只记日志，不让一个聚合口挡住整个面板启动。
pub async fn apply_persisted_bond() -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Ok(());
    }
    let config = load_config();
    let Some(bond) = config.bond else {
        return Ok(());
    };
    if !kernel_bonding_ready() {
        return Err("内核没有 bonding 模块，跳过聚合口重建".into());
    }
    let dir = sysfs(&bond.name);
    if !dir.exists() {
        return create_link(&bond).await;
    }
    let live_mode = read_trim(&dir.join("bonding/mode"))
        .and_then(|raw| parse_mode_line(&raw))
        .unwrap_or_default();
    let live_slaves = read_trim(&dir.join("bonding/slaves"))
        .map(|raw| slaves_from_line(&raw))
        .unwrap_or_default();
    if live_mode == bond.mode && live_slaves == bond.slaves {
        return run_ip(&["link", "set", bond.name.as_str(), "up"]).await;
    }
    // 配置是权威，现场是派生：成员或模式不符就拆掉重建。
    teardown(&bond.name, &live_slaves).await;
    create_link(&bond).await
}

pub fn get_bonding_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_bonding))
        .routes(routes!(create_bonding))
        .routes(routes!(delete_bonding))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> BondCreateInput {
        BondCreateInput {
            name: "bond0".into(),
            mode: MODE_LACP.into(),
            slaves: vec!["ens19".into(), "ens20".into()],
            miimon_ms: None,
        }
    }

    #[test]
    fn mode_line_prefers_bracketed_value() {
        assert_eq!(parse_mode_line("[802.3ad] balance-rr").as_deref(), Some("802.3ad"));
        assert_eq!(parse_mode_line("active-backup [balance-xor]").as_deref(), Some("balance-xor"));
        assert_eq!(parse_mode_line("802.3ad").as_deref(), Some("802.3ad"));
    }

    #[test]
    fn only_two_modes_are_accepted() {
        assert_eq!(normalize_mode("802.3ad").unwrap(), MODE_LACP);
        assert_eq!(normalize_mode(" active-backup ").unwrap(), MODE_ACTIVE_BACKUP);
        let error = normalize_mode("balance-rr").unwrap_err();
        assert!(error.contains("不支持的模式"), "{error}");
    }

    #[test]
    fn slaves_need_two_and_no_duplicates() {
        let mut one = input();
        one.slaves = vec!["ens19".into()];
        assert!(normalize_slaves(&one.slaves).unwrap_err().contains("至少需要"));

        let mut dup = input();
        dup.slaves = vec!["ens19".into(), "ens19".into()];
        assert!(normalize_slaves(&dup.slaves).unwrap_err().contains("重复"));

        let mut many = input();
        many.slaves = (0..9).map(|i| format!("veth{i}")).collect();
        assert!(normalize_slaves(&many.slaves).unwrap_err().contains("最多"));
    }

    #[test]
    fn miimon_bounds_are_enforced() {
        let mut too_fast = input();
        too_fast.miimon_ms = Some(5);
        assert!(validate_input(&too_fast).unwrap_err().contains("毫秒"));

        let mut too_slow = input();
        too_slow.miimon_ms = Some(2000);
        assert!(validate_input(&too_slow).is_err());

        let ok = validate_input(&input()).unwrap();
        assert_eq!(ok.miimon_ms, DEFAULT_MIIMON_MS);
    }

    #[test]
    fn names_must_be_iface_safe() {
        let mut bad = input();
        bad.name = "bond 0".into();
        assert!(validate_input(&bad).unwrap_err().contains("不合法"));

        let mut long = input();
        long.name = "a".repeat(16);
        assert!(validate_input(&long).is_err());

        let mut bridge = input();
        bridge.name = "br-lan".into();
        assert!(validate_input(&bridge).unwrap_err().contains("LAN 桥"));
    }

    #[test]
    fn bond_cannot_be_its_own_slave() {
        let mut bad = input();
        bad.slaves = vec!["bond0".into(), "ens19".into()];
        assert!(validate_input(&bad).unwrap_err().contains("自己"));
    }

    #[test]
    fn link_local_v6_does_not_mark_port_in_use() {
        // 每个 up 着的以太网口都自带一条 fe80::，不能拿它当「口在用」。
        assert!(!addr_counts_as_in_use("inet6", "fe80::be16:e0ff:fe3e:98f9"));
        assert!(!addr_counts_as_in_use("inet6", "FE80::1"));
        // 全局 IPv6 与 IPv4 才算在用。
        assert!(addr_counts_as_in_use("inet6", "2408:8207::1"));
        assert!(addr_counts_as_in_use("inet", "10.0.0.220"));
        assert!(!addr_counts_as_in_use("inet", ""));
        assert!(!addr_counts_as_in_use("", "fe80::1"));
    }

    #[test]
    fn slaves_line_splits_on_whitespace() {
        assert_eq!(
            slaves_from_line("ens19 veth0\n"),
            vec!["ens19".to_string(), "veth0".to_string()]
        );
        assert!(slaves_from_line("  \n").is_empty());
    }

    /// AGENTS §11 硬句 R-c32cc8b7：只提供 802.3ad 与 active-backup，其余内核模式一律不开放，
    /// 且每种被拒模式理由写在专题文档里。
    #[test]
    fn only_lacp_and_active_backup_among_all_kernel_modes() {
        for mode in ["balance-rr", "broadcast", "balance-xor", "balance-tlb", "balance-alb"] {
            assert!(!supported_mode(mode), "{mode} 不得开放");
            assert!(normalize_mode(mode).unwrap_err().contains("不支持的模式"), "{mode}");
        }
        for mode in [MODE_LACP, MODE_ACTIVE_BACKUP] {
            assert!(supported_mode(mode));
            assert_eq!(normalize_mode(mode).unwrap(), mode);
        }
        // 理由写在专题文档里；文档挪走或删掉理由，这里编译/断言就红。
        let doc = include_str!("../../../docs/design/bonding-2026-12-26.md");
        for mode in ["balance-rr", "broadcast", "balance-xor", "balance-tlb", "balance-alb"] {
            assert!(doc.contains(mode), "专题文档缺 {mode} 的理由");
        }
        assert!(doc.contains("乱序"), "缺 balance-rr 乱序理由");
        assert!(doc.contains("风暴"), "缺 broadcast 风暴理由");
        assert!(doc.contains("静态聚合"), "缺 balance-xor/tlb/alb 依赖交换机静态聚合的理由");
    }

    /// AGENTS §11 硬句 R-6038e830：成员必须无 IP、无上层（不是桥/VLAN/别的聚合口成员）、
    /// 且是以太网口（type==1）。
    #[test]
    fn slave_eligibility_requires_empty_ethernet_port() {
        // 空口（以太网、不在任何桥/聚合口、无 upper、无地址）才合格。
        assert_eq!(block_reason_from(Some(1), false, false, false), None);
        // 非以太网：回环 772、点对点 tun 65534、读不到 type。
        assert_eq!(block_reason_from(Some(772), false, false, false), Some("not_ethernet"));
        assert_eq!(block_reason_from(Some(65534), false, false, false), Some("not_ethernet"));
        assert_eq!(block_reason_from(None, false, false, false), Some("not_ethernet"));
        // 已是别的口成员/桥成员。
        assert_eq!(block_reason_from(Some(1), true, false, false), Some("in_bridge"));
        // 上面挂了 VLAN 等上层。
        assert_eq!(block_reason_from(Some(1), false, true, false), Some("has_upper"));
        // 有地址在用（管理口一定走这条）。
        assert_eq!(block_reason_from(Some(1), false, false, true), Some("has_address"));
        // 多重不合规时按固定顺序报第一个原因。
        assert_eq!(block_reason_from(Some(772), true, true, true), Some("not_ethernet"));
        assert_eq!(block_reason_from(Some(1), true, true, true), Some("in_bridge"));
    }

    /// AGENTS §11 硬句 R-a845c1ef：一台机器只允许一个聚合口；第二个聚合一创建就
    /// 409 bonding.conflict，改成员/模式必须先把旧的拆掉再重建，没有就地改写的入口。
    #[test]
    fn single_bond_conflict_maps_409_and_rejects_in_place_changes() {
        let error =
            LandscapeApiError::BondingConflict("已经有一个聚合口，先拆掉旧的再建新的".into());
        assert_eq!(error.error_id(), "bonding.conflict");
        assert_eq!(error.http_status().as_u16(), 409);

        let source = include_str!("bonding.rs");
        let production = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        let validate_at = production
            .find("validate_input(&input).map_err(LandscapeApiError::BondingInvalid)?")
            .unwrap();
        let config_at = production.find("if config.bond.is_some() {").unwrap();
        let name_at = production.find("if sysfs(&bond.name).exists() {").unwrap();
        let link_at = production.find("create_link(&bond).await").unwrap();
        assert!(validate_at < config_at && config_at < name_at && name_at < link_at);
        let config_tail = &production[config_at..name_at];
        assert!(config_tail.contains("LandscapeApiError::BondingConflict"));
        assert!(config_tail.contains("已经有一个聚合口，先拆掉旧的再建新的"));
        let name_tail = &production[name_at..link_at];
        assert!(name_tail.contains("LandscapeApiError::BondingConflict"));
        assert!(name_tail.contains("接口 {} 已经存在"));

        // 创建只接受新口；写配置失败时按反序拆掉刚建的口，不留半个聚合口。
        let create_at = production.find("pub async fn create_bonding(").unwrap();
        let create_tail = &production[create_at..];
        let write_at = create_tail.find("if let Err(error) = write_config(&config) {").unwrap();
        let rollback_at = create_tail.find("teardown(&bond.name, &bond.slaves).await;").unwrap();
        assert!(write_at < rollback_at);

        // 拆旧：先 teardown 再清配置落盘；只有 GET/POST/DELETE，无就地修改成员或模式的路由。
        let delete_at = production.find("pub async fn delete_bonding(").unwrap();
        let delete_tail = &production[delete_at..];
        let teardown_at = delete_tail.find("teardown(&bond.name, &live).await;").unwrap();
        let clear_at = delete_tail.find("config.bond = None;").unwrap();
        let save_at = delete_tail.find("write_config(&config)").unwrap();
        assert!(teardown_at < clear_at && clear_at < save_at);
        let routes_at = production.find("pub fn get_bonding_paths()").unwrap();
        let routes_tail = &production[routes_at..];
        assert!(routes_tail.contains("routes!(get_bonding)"));
        assert!(routes_tail.contains("routes!(create_bonding)"));
        assert!(routes_tail.contains("routes!(delete_bonding)"));
        assert!(!routes_tail.contains("update_bonding"));
        assert!(!routes_tail.contains("patch("));
        assert!(!routes_tail.contains("put("));
    }

    #[test]
    fn sysfs_member_readings_are_null_when_missing_and_never_zero() {
        let base = std::env::temp_dir().join(format!(
            "ostium-bond-sysfs-{}-{}",
            std::process::id(),
            now_secs()
        ));
        let absent = base.join("absent");
        fs::create_dir_all(&absent).unwrap();
        let empty = slave_view_at(&absent, "ens19");
        assert_eq!(empty.operstate, None);
        assert_eq!(empty.carrier, None);
        assert_eq!(empty.speed_mbps, None);
        assert_eq!(empty.duplex, None);

        let present = base.join("present");
        fs::create_dir_all(&present).unwrap();
        fs::write(present.join("operstate"), "up\n").unwrap();
        fs::write(present.join("carrier"), "1\n").unwrap();
        fs::write(present.join("speed"), "1000\n").unwrap();
        fs::write(present.join("duplex"), "full\n").unwrap();
        let live = slave_view_at(&present, "ens19");
        assert_eq!(live.operstate.as_deref(), Some("up"));
        assert_eq!(live.carrier, Some(true));
        assert_eq!(live.speed_mbps, Some(1000));
        assert_eq!(live.duplex.as_deref(), Some("full"));

        let broken = base.join("broken");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("speed"), "-1\n").unwrap();
        fs::write(broken.join("carrier"), "0\n").unwrap();
        let down = slave_view_at(&broken, "ens20");
        assert_eq!(down.speed_mbps, None);
        assert_eq!(down.carrier, Some(false));

        let src = include_str!("bonding.rs");
        assert!(!src.contains("\"ethtool\""));
        assert!(src.contains("bonding/slaves"));
        assert!(src.contains("bonding/mode"));
        assert!(src.contains("bonding/active_slave"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn bond_masters_list_is_parsed_for_cleanup() {
        assert!(bond_masters(None).is_empty());
        assert!(bond_masters(Some("  \n")).is_empty());
        assert_eq!(
            bond_masters(Some("bond0 bond1\n")),
            vec!["bond0".to_string(), "bond1".to_string()]
        );
    }

    #[tokio::test]
    async fn no_bond_delete_is_idempotent_success() {
        let mut config = BondingConfig::default();
        let out = clear_bond_masters(Vec::new(), &mut config).await;
        assert_eq!(out.unwrap(), Vec::<String>::new());
        assert!(config.bond.is_none());
    }
}
