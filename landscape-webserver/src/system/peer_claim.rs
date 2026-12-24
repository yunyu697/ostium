//! 自动发现与手工接线的差异清单（K4）。
//!
//! - LLDP 邻居代表「现实」，`<LAND_HOME_PATH>/topology/peer-claims.json` 是用户确认过的「台账」；
//! - 差异就是两条集合的差集：邻居有、台账无 → `new_links`（没被记下来的线）；
//!   两边都有 → `confirmed_links`；台账有、邻居没了 → `vanished_links`（拔线或对端关了 LLDP）；
//! - 「收编」只写这份台账，绝不写接口配置——手工接线永远优先，K2 的只读叠加口径不变。
//!
//! 台账是一份很小的 JSON（上限 512 条），同步读写、原子替换，目录 0700 / 文件 0600。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use axum::extract::{Path as AxumPath, State};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{JsonBody, LandscapeApiResp};
use crate::app::LandscapeApp;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::system::lldp::{LldpNeighbor, LldpSnapshot};

/// 台账文件版本。
const STORE_VERSION: u32 = 1;
/// 单个标识字段的长度上限（接口名 / 机箱 ID / 端口 ID）。
const MAX_ID_TEXT: usize = 128;
/// 类型字段（机箱类型 / 端口类型）的长度上限。
const MAX_KIND_TEXT: usize = 32;
/// 备注长度上限。
const MAX_NOTE: usize = 200;
/// 台账条数上限，超出直接拒绝，不做静默淘汰。
const MAX_CLAIMS: usize = 512;

/// 一条「已确认的外接线」。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct PeerClaim {
    /// 台账内唯一 id（`c0001` 递增）。
    pub id: String,
    /// 本机接口名。
    pub iface: String,
    /// 对端机箱 ID。
    pub chassis_id: String,
    /// 对端机箱 ID 类型（mac / local / other）。
    pub chassis_kind: String,
    /// 对端端口 ID。
    pub port_id: String,
    /// 对端端口 ID 类型。
    pub port_kind: String,
    /// 收编时的对端系统名，只作展示，后续不覆盖。
    pub system_name: Option<String>,
    /// 用户备注。
    pub note: Option<String>,
    /// 确认时间（unix 秒）。
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ClaimFile {
    version: u32,
    next_id: u64,
    claims: Vec<PeerClaim>,
}

impl Default for ClaimFile {
    fn default() -> Self {
        Self {
            version: STORE_VERSION,
            next_id: 1,
            claims: Vec::new(),
        }
    }
}

/// 一条差异条目（邻居侧）。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DiffLink {
    pub iface: String,
    pub chassis_id: String,
    pub chassis_kind: String,
    pub port_id: String,
    pub port_kind: String,
    pub system_name: Option<String>,
    pub mgmt_addr: Option<String>,
    pub last_seen: i64,
    pub claim_id: Option<String>,
    pub note: Option<String>,
}

/// 台账里有、当前收不到的线。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct VanishedLink {
    pub claim: PeerClaim,
    /// `iface_absent`：本机已没有这个接口；`not_heard`：接口还在，但当前收不到该邻居。
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PeerDiffCounts {
    pub neighbors: usize,
    pub new_links: usize,
    pub confirmed: usize,
    pub vanished: usize,
}

/// 差异清单（只读视图 + 两侧条数）。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PeerDiffView {
    pub generated_at: i64,
    pub supported: bool,
    pub listening: usize,
    pub new_links: Vec<DiffLink>,
    pub confirmed_links: Vec<DiffLink>,
    pub vanished_links: Vec<VanishedLink>,
    pub counts: PeerDiffCounts,
}

/// 收编请求。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ClaimRequest {
    pub iface: String,
    pub chassis_id: String,
    #[serde(default)]
    pub chassis_kind: String,
    pub port_id: String,
    #[serde(default)]
    pub port_kind: String,
    #[serde(default)]
    pub system_name: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn link_key(iface: &str, chassis_id: &str, port_id: &str) -> (String, String, String) {
    (iface.to_string(), chassis_id.to_string(), port_id.to_string())
}

/// 去掉首尾空白并校验长度与控制字符。
fn clean_field(name: &str, value: &str, max: usize) -> Result<String, LandscapeApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(LandscapeApiError::PeerClaimInvalid(format!("{name}不能为空")));
    }
    if trimmed.chars().count() > max {
        return Err(LandscapeApiError::PeerClaimInvalid(format!(
            "{name}过长（上限 {max} 个字符）"
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(LandscapeApiError::PeerClaimInvalid(format!("{name}不能包含控制字符")));
    }
    Ok(trimmed.to_string())
}

fn clean_kind(name: &str, value: &str) -> Result<String, LandscapeApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.chars().count() > MAX_KIND_TEXT {
        return Err(LandscapeApiError::PeerClaimInvalid(format!(
            "{name}过长（上限 {MAX_KIND_TEXT} 个字符）"
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(LandscapeApiError::PeerClaimInvalid(format!("{name}不能包含控制字符")));
    }
    Ok(trimmed.to_string())
}

fn clean_opt(
    name: &str,
    value: Option<String>,
    max: usize,
) -> Result<Option<String>, LandscapeApiError> {
    let Some(raw) = value else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > max {
        return Err(LandscapeApiError::PeerClaimInvalid(format!(
            "{name}过长（上限 {max} 个字符）"
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(LandscapeApiError::PeerClaimInvalid(format!("{name}不能包含控制字符")));
    }
    Ok(Some(trimmed.to_string()))
}

fn claim_path(home_path: &Path) -> PathBuf {
    home_path.join("topology").join("peer-claims.json")
}

fn load_state(path: &Path) -> ClaimFile {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<ClaimFile>(&bytes) {
            Ok(mut file) => {
                if file.next_id == 0 {
                    file.next_id = 1;
                }
                file.version = STORE_VERSION;
                file
            }
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "peer claim store is invalid; starting empty");
                ClaimFile::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ClaimFile::default(),
        Err(error) => {
            tracing::error!(%error, path = %path.display(), "read peer claim store failed");
            ClaimFile::default()
        }
    }
}

fn persist(path: &Path, file: &ClaimFile) -> Result<(), LandscapeApiError> {
    let Some(dir) = path.parent() else {
        return Err(LandscapeApiError::PeerClaimStore("台账路径没有父目录".into()));
    };
    std::fs::create_dir_all(dir)
        .map_err(|e| LandscapeApiError::PeerClaimStore(format!("创建台账目录失败：{e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let bytes = serde_json::to_vec_pretty(file)
        .map_err(|e| LandscapeApiError::PeerClaimStore(format!("序列化台账失败：{e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes)
        .map_err(|e| LandscapeApiError::PeerClaimStore(format!("写临时台账失败：{e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)
        .map_err(|e| LandscapeApiError::PeerClaimStore(format!("替换台账失败：{e}")))?;
    Ok(())
}

/// 读一眼内核当前有哪些网卡（判 `iface_absent` 用）。
///
/// 不听监听器的接口表：那张表由 supervisor 每 60 秒补扫，删掉网卡后最多要等一个周期才更新，
/// 期间会把「接口已经没了」误报成「收不到帧」。这里直接读 `/sys/class/net`，删了就是删了。
fn live_ifaces() -> Vec<String> {
    match std::fs::read_dir("/sys/class/net") {
        Ok(entries) => entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect(),
        Err(_) => Vec::new(),
    }
}

type IfaceLister = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// 收编台账：LLDP 看见的线里，哪些已被确认过。
pub struct PeerClaimStore {
    path: PathBuf,
    file: RwLock<ClaimFile>,
    iface_lister: IfaceLister,
}

impl PeerClaimStore {
    pub fn new(home_path: PathBuf) -> Self {
        Self::with_iface_lister(home_path, Arc::new(live_ifaces))
    }

    /// 注入网卡枚举（单测用；读不到时退回监听器视图）。
    pub fn with_iface_lister(home_path: PathBuf, iface_lister: IfaceLister) -> Self {
        let path = claim_path(&home_path);
        let file = load_state(&path);
        Self { path, file: RwLock::new(file), iface_lister }
    }

    /// 只读差异清单：邻居集合 − 台账、交集、台账 − 邻居。
    pub fn diff(&self, snapshot: &LldpSnapshot) -> PeerDiffView {
        let file = match self.file.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut by_key: HashMap<(String, String, String), &PeerClaim> = HashMap::new();
        for claim in &file.claims {
            by_key.insert(link_key(&claim.iface, &claim.chassis_id, &claim.port_id), claim);
        }

        let mut new_links = Vec::new();
        let mut confirmed_links = Vec::new();
        let mut matched: HashSet<(String, String, String)> = HashSet::new();
        let mut neighbors = snapshot.neighbors.iter().collect::<Vec<&LldpNeighbor>>();
        neighbors.sort_by(|a, b| {
            (a.iface.as_str(), a.chassis_id.as_str(), a.port_id.as_str()).cmp(&(
                b.iface.as_str(),
                b.chassis_id.as_str(),
                b.port_id.as_str(),
            ))
        });

        for neighbor in neighbors {
            let key = link_key(&neighbor.iface, &neighbor.chassis_id, &neighbor.port_id);
            let claim = by_key.get(&key).copied();
            let entry = DiffLink {
                iface: neighbor.iface.clone(),
                chassis_id: neighbor.chassis_id.clone(),
                chassis_kind: neighbor.chassis_kind.clone(),
                port_id: neighbor.port_id.clone(),
                port_kind: neighbor.port_kind.clone(),
                system_name: neighbor.system_name.clone(),
                mgmt_addr: neighbor.mgmt_addr.clone(),
                last_seen: neighbor.last_seen,
                claim_id: claim.map(|c| c.id.clone()),
                note: claim.and_then(|c| c.note.clone()),
            };
            if claim.is_some() {
                matched.insert(key);
                confirmed_links.push(entry);
            } else {
                new_links.push(entry);
            }
        }

        let live = (self.iface_lister)();
        let present: HashSet<&str> = if live.is_empty() {
            // 读不到内核网卡表时退回监听器视图，宁可说「收不到」也不乱报「接口没了」。
            snapshot.ifaces.iter().map(|s| s.name.as_str()).collect()
        } else {
            live.iter().map(|name| name.as_str()).collect()
        };
        let mut vanished_links: Vec<VanishedLink> = file
            .claims
            .iter()
            .filter(|claim| {
                !matched.contains(&link_key(&claim.iface, &claim.chassis_id, &claim.port_id))
            })
            .map(|claim| VanishedLink {
                reason: if present.contains(claim.iface.as_str()) {
                    "not_heard".to_string()
                } else {
                    "iface_absent".to_string()
                },
                claim: claim.clone(),
            })
            .collect();
        vanished_links.sort_by(|a, b| a.claim.id.cmp(&b.claim.id));

        let counts = PeerDiffCounts {
            neighbors: snapshot.neighbors.len(),
            new_links: new_links.len(),
            confirmed: confirmed_links.len(),
            vanished: vanished_links.len(),
        };
        PeerDiffView {
            generated_at: now_secs(),
            supported: snapshot.supported,
            listening: snapshot.listening,
            new_links,
            confirmed_links,
            vanished_links,
            counts,
        }
    }

    /// 收编一条线：只写台账，不动接口配置。
    pub fn add(&self, request: ClaimRequest) -> Result<PeerClaim, LandscapeApiError> {
        let iface = clean_field("接口名", &request.iface, MAX_ID_TEXT)?;
        let chassis_id = clean_field("对端机箱 ID", &request.chassis_id, MAX_ID_TEXT)?;
        let port_id = clean_field("对端端口 ID", &request.port_id, MAX_ID_TEXT)?;
        let chassis_kind = clean_kind("机箱 ID 类型", &request.chassis_kind)?;
        let port_kind = clean_kind("端口 ID 类型", &request.port_kind)?;
        let system_name = clean_opt("对端系统名", request.system_name, MAX_ID_TEXT)?;
        let note = clean_opt("备注", request.note, MAX_NOTE)?;

        let mut file = match self.file.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if file.claims.iter().any(|claim| {
            claim.iface == iface && claim.chassis_id == chassis_id && claim.port_id == port_id
        }) {
            return Err(LandscapeApiError::PeerClaimConflict(format!(
                "{iface} 上的 {chassis_id}/{port_id} 已经确认过，不需要重复收编"
            )));
        }
        if file.claims.len() >= MAX_CLAIMS {
            return Err(LandscapeApiError::PeerClaimConflict(format!(
                "台账已达上限 {MAX_CLAIMS} 条，请先移除不再使用的条目"
            )));
        }
        let claim = PeerClaim {
            id: format!("c{:04}", file.next_id),
            iface,
            chassis_id,
            chassis_kind,
            port_id,
            port_kind,
            system_name,
            note,
            created_at: now_secs(),
        };
        file.next_id += 1;
        file.claims.push(claim.clone());
        file.version = STORE_VERSION;
        persist(&self.path, &file)?;
        Ok(claim)
    }

    /// 移除一条收编记录（不动物理连接，只是不再算「已确认」）。
    pub fn remove(&self, id: &str) -> Result<PeerClaim, LandscapeApiError> {
        let id = id.trim();
        if id.is_empty() {
            return Err(LandscapeApiError::PeerClaimInvalid("台账 id 不能为空".into()));
        }
        let mut file = match self.file.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let position = file.claims.iter().position(|claim| claim.id == id).ok_or_else(|| {
            LandscapeApiError::PeerClaimNotFound(format!("台账里没有 id={id} 的记录"))
        })?;
        let claim = file.claims.remove(position);
        persist(&self.path, &file)?;
        Ok(claim)
    }
}

#[utoipa::path(
    get,
    path = "/lldp/diff",
    tag = "System Config",
    operation_id = "get_lldp_peer_diff",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<PeerDiffView>)))
)]
pub async fn get_peer_diff(State(app): State<LandscapeApp>) -> LandscapeApiResult<PeerDiffView> {
    let snapshot = app.lldp.snapshot();
    LandscapeApiResp::success(app.peer_claim.diff(&snapshot))
}

#[utoipa::path(
    post,
    path = "/lldp/claims",
    tag = "System Config",
    operation_id = "create_lldp_peer_claim",
    request_body = ClaimRequest,
    responses(
        (status = 200, description = "Success", body = inline(CommonApiResp<PeerClaim>)),
        (status = 400, description = "字段不合法"),
        (status = 409, description = "已确认过或台账已满")
    )
)]
pub async fn create_peer_claim(
    State(app): State<LandscapeApp>,
    JsonBody(payload): JsonBody<ClaimRequest>,
) -> LandscapeApiResult<PeerClaim> {
    LandscapeApiResp::success(app.peer_claim.add(payload)?)
}

#[utoipa::path(
    delete,
    path = "/lldp/claims/{id}",
    tag = "System Config",
    operation_id = "delete_lldp_peer_claim",
    params(("id" = String, Path, description = "台账 id")),
    responses(
        (status = 200, description = "Success", body = inline(CommonApiResp<PeerClaim>)),
        (status = 404, description = "台账里没有这条记录")
    )
)]
pub async fn delete_peer_claim(
    State(app): State<LandscapeApp>,
    AxumPath(id): AxumPath<String>,
) -> LandscapeApiResult<PeerClaim> {
    LandscapeApiResp::success(app.peer_claim.remove(&id)?)
}

pub fn get_lldp_claim_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(get_peer_diff, create_peer_claim, delete_peer_claim))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::lldp::{LldpIfaceState, LldpNeighbor, LldpSnapshot};

    fn neighbor(iface: &str, chassis: &str, port: &str) -> LldpNeighbor {
        LldpNeighbor {
            iface: iface.to_string(),
            chassis_id: chassis.to_string(),
            chassis_kind: "mac".to_string(),
            port_id: port.to_string(),
            port_kind: "ifname".to_string(),
            port_desc: None,
            system_name: Some("sw-lab-1".to_string()),
            system_desc: None,
            mgmt_addr: Some("192.168.5.2".to_string()),
            ttl_secs: 120,
            first_seen: 1,
            last_seen: 10,
            expires_at: 130,
        }
    }

    fn iface(name: &str) -> LldpIfaceState {
        LldpIfaceState {
            name: name.to_string(),
            listening: true,
            frames: 3,
            last_frame_at: Some(10),
            last_error: None,
        }
    }

    fn snapshot(neighbors: Vec<LldpNeighbor>, ifaces: Vec<LldpIfaceState>) -> LldpSnapshot {
        LldpSnapshot {
            supported: true,
            listening: ifaces.len(),
            ifaces,
            neighbors,
            frames_total: 9,
            malformed_total: 0,
            last_error: None,
            collected_at: 20,
        }
    }

    fn temp_store(tag: &str) -> (PathBuf, PeerClaimStore) {
        let dir =
            std::env::temp_dir().join(format!("ostium-peer-claim-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // 注入空枚举 = 读不到内核网卡表，退回监听器视图（单测不依赖跑测机器的网卡）。
        let store = PeerClaimStore::with_iface_lister(dir.clone(), Arc::new(Vec::new));
        (dir, store)
    }

    fn request(iface: &str, chassis: &str, port: &str) -> ClaimRequest {
        ClaimRequest {
            iface: iface.to_string(),
            chassis_id: chassis.to_string(),
            chassis_kind: "mac".to_string(),
            port_id: port.to_string(),
            port_kind: "ifname".to_string(),
            system_name: Some("sw-lab-1".to_string()),
            note: None,
        }
    }

    #[test]
    fn diff_splits_new_confirmed_and_vanished_with_reason() {
        let (dir, store) = temp_store("split");
        store.add(request("lanp0", "aa:bb", "Gi1/0/24")).unwrap();
        store.add(request("lanp9", "aa:cc", "Gi1/0/25")).unwrap();

        let snap = snapshot(
            vec![neighbor("lanp0", "aa:bb", "Gi1/0/24"), neighbor("lanp1", "aa:bb", "Gi1/0/26")],
            vec![iface("lanp0"), iface("lanp1")],
        );
        let view = store.diff(&snap);
        assert_eq!(view.counts.neighbors, 2);
        assert_eq!(view.counts.new_links, 1);
        assert_eq!(view.counts.confirmed, 1);
        assert_eq!(view.counts.vanished, 1);
        assert_eq!(view.new_links[0].iface, "lanp1");
        assert_eq!(view.confirmed_links[0].iface, "lanp0");
        assert!(view.confirmed_links[0].claim_id.is_some());
        assert_eq!(view.vanished_links[0].claim.iface, "lanp9");
        // lanp9 不在监听列表里 → 接口已不存在；对照 lanp0 这类在场接口不出现。
        assert_eq!(view.vanished_links[0].reason, "iface_absent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn vanished_reason_is_not_heard_when_iface_still_listening() {
        let (dir, store) = temp_store("notheard");
        store.add(request("lanp0", "aa:bb", "Gi1/0/24")).unwrap();
        let snap = snapshot(vec![], vec![iface("lanp0")]);
        let view = store.diff(&snap);
        assert_eq!(view.counts.vanished, 1);
        assert_eq!(view.vanished_links[0].reason, "not_heard");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn vanished_reason_follows_live_ifaces_not_listener_snapshot() {
        // 网卡刚被删掉：监听器的接口表还没补扫（仍列 lanp0），但内核里已经没有它了。
        // 判据必须以内核为准，否则要等一个 60 秒补扫周期才肯说「接口没了」。
        let dir =
            std::env::temp_dir().join(format!("ostium-peer-claim-{}-live", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = PeerClaimStore::with_iface_lister(
            dir.clone(),
            Arc::new(|| vec!["ens18".to_string(), "br-lan".to_string()]),
        );
        store.add(request("lanp0", "aa:bb", "Gi1/0/24")).unwrap();
        let snap = snapshot(vec![], vec![iface("lanp0")]);
        let view = store.diff(&snap);
        assert_eq!(view.counts.vanished, 1);
        assert_eq!(view.vanished_links[0].reason, "iface_absent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn add_rejects_blank_duplicate_and_control_chars() {
        let (dir, store) = temp_store("validate");
        let blank = store.add(request("  ", "aa:bb", "Gi1/0/24"));
        assert!(matches!(blank, Err(LandscapeApiError::PeerClaimInvalid(_))));

        let control = store.add(request("lanp0", "aa\u{1}bb", "Gi1/0/24"));
        assert!(matches!(control, Err(LandscapeApiError::PeerClaimInvalid(_))));

        store.add(request("lanp0", "aa:bb", "Gi1/0/24")).unwrap();
        let duplicate = store.add(request("lanp0", "aa:bb", "Gi1/0/24"));
        assert!(matches!(duplicate, Err(LandscapeApiError::PeerClaimConflict(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn add_persists_and_ids_increase() {
        let (dir, store) = temp_store("persist");
        let first = store.add(request("lanp0", "aa:bb", "Gi1/0/24")).unwrap();
        let second = store.add(request("lanp1", "aa:bb", "Gi1/0/26")).unwrap();
        assert_eq!(first.id, "c0001");
        assert_eq!(second.id, "c0002");

        let reloaded = PeerClaimStore::with_iface_lister(dir.clone(), Arc::new(Vec::new));
        let snap = snapshot(
            vec![neighbor("lanp0", "aa:bb", "Gi1/0/24"), neighbor("lanp1", "aa:bb", "Gi1/0/26")],
            vec![iface("lanp0"), iface("lanp1")],
        );
        let view = reloaded.diff(&snap);
        assert_eq!(view.counts.confirmed, 2);
        assert_eq!(view.counts.new_links, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remove_reports_missing_id_and_survives_reload() {
        let (dir, store) = temp_store("remove");
        let claim = store.add(request("lanp0", "aa:bb", "Gi1/0/24")).unwrap();
        assert!(matches!(store.remove("c9999"), Err(LandscapeApiError::PeerClaimNotFound(_))));
        assert!(matches!(store.remove("  "), Err(LandscapeApiError::PeerClaimInvalid(_))));
        store.remove(&claim.id).unwrap();

        let reloaded = PeerClaimStore::with_iface_lister(dir.clone(), Arc::new(Vec::new));
        let snap = snapshot(vec![neighbor("lanp0", "aa:bb", "Gi1/0/24")], vec![iface("lanp0")]);
        let view = reloaded.diff(&snap);
        assert_eq!(view.counts.confirmed, 0);
        assert_eq!(view.counts.new_links, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn note_is_trimmed_and_capped() {
        let (dir, store) = temp_store("note");
        let mut payload = request("lanp0", "aa:bb", "Gi1/0/24");
        payload.note = Some("  上联到客厅交换机  ".to_string());
        let claim = store.add(payload).unwrap();
        assert_eq!(claim.note.as_deref(), Some("上联到客厅交换机"));

        let mut too_long = request("lanp1", "aa:bb", "Gi1/0/25");
        too_long.note = Some("x".repeat(MAX_NOTE + 1));
        assert!(matches!(store.add(too_long), Err(LandscapeApiError::PeerClaimInvalid(_))));
        let _ = std::fs::remove_dir_all(dir);
    }
}
