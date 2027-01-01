//! 设备治理：按设备 MAC 阻断经路由器转发的流量。
//!
//! - 状态落 `<LAND_HOME_PATH>/device_guard/state.json`（目录 0700、文件 0600），
//!   原子替换；同名 `.tmp` 只用于同目录 rename。
//! - 数据面用独立的 `inet ostium_device_guard` 表，`forward` 钩子按 `ether saddr`
//!   丢弃，并叠加设备当前 IPv4/IPv6 地址集合兜底（MAC 缺失或跨 VLAN 时仍能命中）。
//! - 暂停有到期时间，后台 30 秒 tick 清理并自动恢复；隔离无到期时间，只能手动恢复。
//! - 每日配额按本地自然日累计连接历史里的上下行字节，超出后阻断，跨日自动恢复。
//! - 阻断只作用于 `forward`，设备仍能访问 Ostium 管理页，不会被彻底锁死。

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use chrono::{Datelike, Local, TimeZone, Timelike};
use landscape::metric::MetricService;
use landscape_common::{metric::connect::ConnectHistoryQueryParams, net::MacAddr};
use landscape_core::lan_device::LanDeviceDirectory;
use landscape_ebpf::maps::LandscapeMapPath;

use serde::{Deserialize, Serialize};
use tokio::{io::AsyncWriteExt, sync::Mutex};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::system::management_access::run_nft_script;

const STATE_FILE: &str = "state.json";
const NFT_TABLE: &str = "ostium_device_guard";
const AUDIT_LIMIT: usize = 200;
const STARTUP_EXPIRE_LOG: &str = "startup";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceGuardMode {
    Pause,
    Isolate,
    Schedule,
    Quota,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceGuardAction {
    Pause,
    Isolate,
    Schedule,
    Quota,
    Resume,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceGuardSchedule {
    /// 0=周一 … 6=周日。
    pub days: Vec<u8>,
    /// 本地时间当天第几分钟，0–1439。
    pub start_minute: u16,
    /// 结束分钟，不含；大于 `start_minute` 表示不跨午夜，小于表示跨午夜。
    pub end_minute: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceGuardQuota {
    /// 每日允许的上下行总字节数；按本地自然日重置。
    pub limit_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuardPauseDuration {
    #[serde(rename = "minutes_30")]
    Minutes30,
    #[serde(rename = "hour_1")]
    Hour1,
    Tomorrow,
}

impl GuardPauseDuration {
    fn deadline_ms(self, now_ms: f64) -> f64 {
        match self {
            Self::Minutes30 => now_ms + 30.0 * 60_000.0,
            Self::Hour1 => now_ms + 60.0 * 60_000.0,
            Self::Tomorrow => tomorrow_midnight_ms(now_ms),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceGuardAuditAction {
    Pause,
    Isolate,
    Schedule,
    Quota,
    Resume,
    Expired,
    ScheduleBlocked,
    ScheduleOpen,
    QuotaBlocked,
    QuotaReset,
    ApplyFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceGuardControl {
    /// 持久键：优先 MAC，缺失时退化为 `entry:<uuid>`。重启后 entry_id 会变，
    /// 所以不能用 entry_id 作为跨重启键。
    pub key: String,
    pub entry_id: Uuid,
    #[schema(value_type = Option<String>)]
    pub mac: Option<MacAddr>,
    #[schema(value_type = Option<String>)]
    pub ipv4: Option<std::net::Ipv4Addr>,
    #[schema(value_type = Vec<String>)]
    pub ipv6: Vec<std::net::Ipv6Addr>,
    pub mode: DeviceGuardMode,
    /// 暂停到期时间；隔离为 null；时间表为下一次切换时间。
    pub until: Option<f64>,
    /// 当前是否处于阻断状态。时间表会随窗口切换；暂停/隔离恒为 true。
    #[serde(default)]
    pub blocked: Option<bool>,
    /// 时间表模式下的周计划。
    #[serde(default)]
    pub schedule: Option<DeviceGuardSchedule>,
    /// 每日配额模式下的限额。
    #[serde(default)]
    pub quota: Option<DeviceGuardQuota>,
    /// 配额模式最近一次统计的今日已用字节；其它模式为 null。
    #[serde(default)]
    pub used_bytes: Option<u64>,
    pub note: Option<String>,
    pub created_at: f64,
    pub updated_at: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceGuardAuditEntry {
    pub id: u64,
    pub at: f64,
    pub action: DeviceGuardAuditAction,
    pub entry_id: Uuid,
    #[schema(value_type = Option<String>)]
    pub mac: Option<MacAddr>,
    #[schema(value_type = Option<String>)]
    pub mode: Option<DeviceGuardMode>,
    pub until: Option<f64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct GuardFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    next_audit_id: u64,
    #[serde(default)]
    controls: Vec<DeviceGuardControl>,
    #[serde(default)]
    audit: Vec<DeviceGuardAuditEntry>,
    #[serde(default)]
    last_applied_at: Option<f64>,
    #[serde(default)]
    last_error: Option<String>,
}

fn default_version() -> u32 {
    1
}

/// 状态键优先 MAC，缺失才退化为 `entry:<uuid>`。
fn state_key(mac: Option<MacAddr>, entry_id: Uuid) -> String {
    mac.map(|mac| mac.to_string()).unwrap_or_else(|| format!("entry:{entry_id}"))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceGuardStateView {
    pub server_time: f64,
    pub available: bool,
    #[schema(nullable = false)]
    pub last_error: Option<String>,
    #[schema(nullable = false)]
    pub last_applied_at: Option<f64>,
    pub controls: Vec<DeviceGuardControl>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceGuardAuditResponse {
    pub total: usize,
    pub entries: Vec<DeviceGuardAuditEntry>,
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceGuardError {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Apply(String),
}

#[derive(Clone)]
pub struct DeviceGuardService {
    path: PathBuf,
    inner: Arc<Mutex<GuardFile>>,
    directory: Arc<LanDeviceDirectory>,
    metric: MetricService,
    ebpf_paths: Arc<LandscapeMapPath>,
}
impl DeviceGuardService {
    pub fn new(
        home_path: PathBuf,
        directory: Arc<LanDeviceDirectory>,
        metric: MetricService,
        ebpf_paths: Arc<LandscapeMapPath>,
    ) -> Self {
        let path = home_path.join("device_guard").join(STATE_FILE);
        let file = load_state(&path);
        let service = Self {
            path,
            inner: Arc::new(Mutex::new(file)),
            directory,
            metric,
            ebpf_paths,
        };

        // 启动时先处理停机期间到期的暂停，再重建数据面；表可能因重启丢失，
        // 所以每次启动都无条件重建，不能假设上一代规则还在。
        let clone = service.clone();
        tokio::spawn(async move {
            clone.expire_and_apply(STARTUP_EXPIRE_LOG).await;
            let mut tick = tokio::time::interval(Duration::from_secs(30));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                clone.expire_and_apply("tick").await;
            }
        });

        service
    }

    pub async fn state(&self) -> DeviceGuardStateView {
        let inner = self.inner.lock().await;
        let now = now_ms();
        DeviceGuardStateView {
            server_time: now,
            available: inner.last_error.is_none(),
            last_error: inner.last_error.clone(),
            last_applied_at: inner.last_applied_at,
            controls: inner.controls.clone(),
        }
    }

    pub async fn audit(&self, limit: usize) -> DeviceGuardAuditResponse {
        let inner = self.inner.lock().await;
        let limit = limit.clamp(1, AUDIT_LIMIT);
        let total = inner.audit.len();
        let start = total.saturating_sub(limit);
        DeviceGuardAuditResponse { total, entries: inner.audit[start..].to_vec() }
    }

    /// 汇总配额设备今天（本地自然日）至现在的上下行字节。
    ///
    /// 只查当前 IP：设备换地址后，旧地址上的历史用量不会追回；这是本轮的已知边界。
    /// 没有可用 IP 的设备不返回用量，调用方应保留上一次状态，不能按 0 放行。
    async fn quota_usage(&self) -> Result<HashMap<String, u64>, String> {
        let controls = {
            let inner = self.inner.lock().await;
            inner
                .controls
                .iter()
                .filter(|control| control.mode == DeviceGuardMode::Quota)
                .cloned()
                .collect::<Vec<_>>()
        };
        if controls.is_empty() {
            return Ok(HashMap::new());
        }

        let snapshot = self.directory.snapshot();
        let mut device_ips: HashMap<String, Vec<String>> = HashMap::new();
        let mut all_ips: HashSet<String> = HashSet::new();
        for control in &controls {
            let entry = snapshot
                .entries
                .values()
                .find(|entry| entry.mac == control.mac && control.mac.is_some())
                .or_else(|| snapshot.entries.get(&control.entry_id));
            let mut ips = Vec::new();
            if let Some(entry) = entry {
                if let Some(ip) = entry.ipv4 {
                    ips.push(canonical_ip(IpAddr::V4(ip)));
                }
                for ip in entry.ipv6_addrs.keys() {
                    ips.push(canonical_ip(IpAddr::V6(*ip)));
                }
            } else {
                if let Some(ip) = control.ipv4 {
                    ips.push(canonical_ip(IpAddr::V4(ip)));
                }
                for ip in &control.ipv6 {
                    ips.push(canonical_ip(IpAddr::V6(*ip)));
                }
            }
            ips.sort();
            ips.dedup();
            for ip in &ips {
                all_ips.insert(ip.clone());
            }
            if !ips.is_empty() {
                device_ips.insert(control.key.clone(), ips);
            }
        }

        if all_ips.is_empty() {
            return Ok(HashMap::new());
        }

        let now = now_ms();
        let start = local_midnight_ms(now);
        let ips = all_ips.into_iter().collect::<Vec<_>>();
        let mut ip_bytes: HashMap<String, u64> = HashMap::new();
        for chunk in ips.chunks(200) {
            let params = ConnectHistoryQueryParams {
                start_time: Some(start as u64),
                end_time: Some(now as u64),
                limit: Some(chunk.len()),
                src_ips: Some(chunk.to_vec()),
                ..Default::default()
            };
            let rows = self
                .metric
                .history_src_ip_stats(params)
                .await
                .map_err(|error| format!("配额用量查询失败：{error}"))?;
            for row in rows {
                let bytes = row.total_ingress_bytes.saturating_add(row.total_egress_bytes);
                let entry = ip_bytes.entry(canonical_ip(row.ip)).or_insert(0);
                *entry = entry.saturating_add(bytes);
            }
        }

        let mut usage = HashMap::new();
        for (key, ips) in device_ips {
            let used = ips
                .iter()
                .filter_map(|ip| ip_bytes.get(ip))
                .fold(0u64, |total, bytes| total.saturating_add(*bytes));
            usage.insert(key, used);
        }
        Ok(usage)
    }

    async fn usage_for_ips(&self, ips: &[String]) -> Result<u64, String> {
        if ips.is_empty() {
            return Ok(0);
        }
        let now = now_ms();
        let start = local_midnight_ms(now);
        let mut total = 0u64;
        for chunk in ips.chunks(200) {
            let params = ConnectHistoryQueryParams {
                start_time: Some(start as u64),
                end_time: Some(now as u64),
                limit: Some(chunk.len()),
                src_ips: Some(chunk.to_vec()),
                ..Default::default()
            };
            let rows = self
                .metric
                .history_src_ip_stats(params)
                .await
                .map_err(|error| format!("配额用量查询失败：{error}"))?;
            total = total.saturating_add(quota_total(
                rows.into_iter().map(|row| (row.total_ingress_bytes, row.total_egress_bytes)),
            ));
        }
        Ok(total)
    }

    pub async fn apply_action(
        &self,
        entry_id: Uuid,
        action: DeviceGuardAction,
        duration: Option<GuardPauseDuration>,
        schedule: Option<DeviceGuardSchedule>,
        quota: Option<DeviceGuardQuota>,
        note: Option<String>,
    ) -> Result<Option<DeviceGuardControl>, DeviceGuardError> {
        let entry =
            self.directory.snapshot().entries.get(&entry_id).map(|entry| entry.as_ref().clone());
        let Some(entry) = entry else {
            return Err(DeviceGuardError::NotFound(format!(
                "设备 {entry_id} 不在当前局域网设备表中"
            )));
        };

        let now = now_ms();
        let mac = entry.mac;
        let key = state_key(mac, entry_id);
        let ipv4 = entry.ipv4;
        let ipv6 = entry.ipv6_addrs.keys().copied().collect::<Vec<_>>();

        let mut quota_ips = Vec::new();
        if let Some(ip) = ipv4 {
            quota_ips.push(canonical_ip(IpAddr::V4(ip)));
        }
        for ip in &ipv6 {
            quota_ips.push(canonical_ip(IpAddr::V6(*ip)));
        }
        let quota_used = if action == DeviceGuardAction::Quota {
            Some(self.usage_for_ips(&quota_ips).await.map_err(DeviceGuardError::Apply)?)
        } else {
            None
        };

        if mac.is_none() && ipv4.is_none() && ipv6.is_empty() {
            return Err(DeviceGuardError::Conflict(
                "该设备既没有 MAC 也没有可用的 IP，无法下发拦截".into(),
            ));
        }

        let mut inner = self.inner.lock().await;
        let position = inner.controls.iter().position(|control| control.key == key);

        let control = if action == DeviceGuardAction::Resume {
            let Some(position) = position else {
                return Err(DeviceGuardError::NotFound("该设备当前没有暂停或隔离策略".into()));
            };
            let old = inner.controls.remove(position);
            let audit_id = inner.next_audit_id;
            push_audit(
                &mut inner,
                DeviceGuardAuditEntry {
                    id: audit_id,
                    at: now,
                    action: DeviceGuardAuditAction::Resume,
                    entry_id,
                    mac,
                    mode: Some(old.mode),
                    until: old.until,
                    note: note.map(clean_note),
                },
            );
            inner.next_audit_id += 1;
            persist(&self.path, &inner).await?;
            drop(inner);
            self.apply_active().await?;
            return Ok(None);
        } else {
            let spec = action_spec(
                action,
                duration,
                schedule,
                quota,
                quota_used,
                !quota_ips.is_empty(),
                now,
            )?;
            let (mode, until, blocked, schedule, quota, used_bytes) =
                (spec.mode, spec.until, spec.blocked, spec.schedule, spec.quota, spec.used_bytes);
            let audit_action = mode_audit_action(mode);
            let created_at = position
                .and_then(|index| inner.controls.get(index))
                .map(|control| control.created_at)
                .unwrap_or(now);
            let control = DeviceGuardControl {
                key,
                entry_id,
                mac,
                ipv4,
                ipv6,
                mode,
                until,
                blocked: Some(blocked),
                schedule,
                quota,
                used_bytes,
                note: note.map(clean_note).filter(|note| !note.is_empty()),
                created_at,
                updated_at: now,
            };
            upsert_control(&mut inner.controls, control.clone());
            let audit_id = inner.next_audit_id;
            push_audit(
                &mut inner,
                DeviceGuardAuditEntry {
                    id: audit_id,
                    at: now,
                    action: audit_action,
                    entry_id,
                    mac,
                    mode: Some(mode),
                    until,
                    note: control.note.clone(),
                },
            );
            inner.next_audit_id += 1;
            if mode == DeviceGuardMode::Quota && blocked {
                let used = used_bytes.unwrap_or(0);
                let limit = control.quota.as_ref().map(|quota| quota.limit_bytes).unwrap_or(0);
                let audit_id = inner.next_audit_id;
                push_audit(
                    &mut inner,
                    DeviceGuardAuditEntry {
                        id: audit_id,
                        at: now,
                        action: DeviceGuardAuditAction::QuotaBlocked,
                        entry_id,
                        mac,
                        mode: Some(DeviceGuardMode::Quota),
                        until,
                        note: Some(format!(
                            "设置时今日已用 {used} B，超出配额 {limit} B，立即阻断"
                        )),
                    },
                );
                inner.next_audit_id += 1;
            }
            persist(&self.path, &inner).await?;
            control
        };

        drop(inner);
        self.apply_active().await?;
        Ok(Some(control))
    }

    async fn expire_and_apply(&self, source: &str) {
        let quota_usage = match self.quota_usage().await {
            Ok(usage) => Some(usage),
            Err(error) => {
                tracing::warn!(%error, source, "device guard quota usage query failed");
                None
            }
        };
        let mut expired = vec![];
        let mut changed = false;
        {
            let mut inner = self.inner.lock().await;
            let now = now_ms();
            let mut kept = Vec::with_capacity(inner.controls.len());
            for control in inner.controls.drain(..) {
                if control.mode == DeviceGuardMode::Pause
                    && control.until.is_some_and(|deadline| deadline <= now)
                {
                    expired.push(control);
                } else {
                    kept.push(control);
                }
            }
            inner.controls = kept;
            for control in &expired {
                tracing::info!(
                    mac = ?control.mac,
                    entry_id = %control.entry_id,
                    source,
                    "device guard pause expired"
                );
                let audit_id = inner.next_audit_id;
                push_audit(
                    &mut inner,
                    DeviceGuardAuditEntry {
                        id: audit_id,
                        at: now,
                        action: DeviceGuardAuditAction::Expired,
                        entry_id: control.entry_id,
                        mac: control.mac,
                        mode: Some(control.mode),
                        until: control.until,
                        note: Some(format!("到期自动恢复（{source}）")),
                    },
                );
                inner.next_audit_id += 1;
            }

            // 时间表与配额控制没有到期清理，只推进阻断状态，并在翻转时写审计。
            let mut transitions: Vec<(
                Uuid,
                Option<MacAddr>,
                DeviceGuardAuditAction,
                DeviceGuardMode,
                f64,
                String,
            )> = Vec::new();
            for control in &mut inner.controls {
                match control.mode {
                    DeviceGuardMode::Pause | DeviceGuardMode::Isolate => {
                        if control.blocked.is_none() {
                            control.blocked = Some(true);
                            changed = true;
                        }
                    }
                    DeviceGuardMode::Schedule => {
                        let Some(schedule) = control.schedule.clone() else {
                            continue;
                        };
                        let inside = schedule_inside(&schedule, now);
                        let next = schedule_next_transition(&schedule, now);
                        if let Some((blocked, action, note)) =
                            schedule_tick_update(control.blocked, inside)
                        {
                            transitions.push((
                                control.entry_id,
                                control.mac,
                                action,
                                DeviceGuardMode::Schedule,
                                next,
                                note.to_string(),
                            ));
                            control.blocked = Some(blocked);
                            control.updated_at = now;
                            changed = true;
                        }
                        if control.until != Some(next) {
                            control.until = Some(next);
                            changed = true;
                        }
                    }
                    DeviceGuardMode::Quota => {
                        let Some(quota) = control.quota.clone() else {
                            continue;
                        };
                        // 用量查询失败或设备暂时没有 IP：保留上一次状态，不能按 0 放行。
                        let Some((used, blocked)) = quota_tick_reading(
                            quota_usage.as_ref().and_then(|usage| usage.get(&control.key).copied()),
                            quota.limit_bytes,
                        ) else {
                            continue;
                        };
                        let next = tomorrow_midnight_ms(now);
                        if control.used_bytes != Some(used) {
                            control.used_bytes = Some(used);
                            changed = true;
                        }
                        if control.blocked != Some(blocked) {
                            let (action, note) = if blocked {
                                (
                                    DeviceGuardAuditAction::QuotaBlocked,
                                    format!(
                                        "今日已用 {used} B，达到配额 {} B，暂停上网",
                                        quota.limit_bytes
                                    ),
                                )
                            } else {
                                (
                                    DeviceGuardAuditAction::QuotaReset,
                                    format!(
                                        "跨日重置，今日已用 {used} B，低于配额 {} B，恢复放行",
                                        quota.limit_bytes
                                    ),
                                )
                            };
                            transitions.push((
                                control.entry_id,
                                control.mac,
                                action,
                                DeviceGuardMode::Quota,
                                next,
                                note,
                            ));
                            control.blocked = Some(blocked);
                            control.updated_at = now;
                            changed = true;
                        }
                        if control.until != Some(next) {
                            control.until = Some(next);
                            changed = true;
                        }
                    }
                }
            }
            for (entry_id, mac, action, mode, next, note) in transitions {
                push_audit(
                    &mut inner,
                    DeviceGuardAuditEntry {
                        id: 0,
                        at: now,
                        action,
                        entry_id,
                        mac,
                        mode: Some(mode),
                        until: Some(next),
                        note: Some(note),
                    },
                );
                inner.next_audit_id += 1;
                tracing::info!(?mac, ?action, source, "device guard control switched");
            }

            if (!expired.is_empty() || changed)
                && let Err(error) = persist(&self.path, &inner).await
            {
                tracing::warn!(%error, "persist device guard expiry failed");
            }
        }

        if let Err(error) = self.apply_active().await {
            tracing::warn!(%error, source, "device guard dataplane apply failed");
        }
    }

    async fn apply_active(&self) -> Result<(), DeviceGuardError> {
        let active = {
            let inner = self.inner.lock().await;
            let now = now_ms();
            inner
                .controls
                .iter()
                .filter(|control| control_is_blocked(control, now))
                .cloned()
                .collect::<Vec<_>>()
        };

        let snapshot = self.directory.snapshot();
        let mut targets = Vec::with_capacity(active.len());
        for control in &active {
            let entry = snapshot
                .entries
                .values()
                .find(|entry| entry.mac == control.mac && control.mac.is_some())
                .or_else(|| snapshot.entries.get(&control.entry_id));
            let mut mac = control.mac;
            let mut v4 = control.ipv4;
            let mut v6 = control.ipv6.clone();
            if let Some(entry) = entry {
                if mac.is_none() {
                    mac = entry.mac;
                }
                v4 = entry.ipv4.or(v4);
                v6 = entry.ipv6_addrs.keys().copied().collect();
            }
            targets.push((mac, v4, v6));
        }

        let script = render_nft_script(&targets);
        // `delete` 单独执行：表不存在时 nft 会非零退出；和 add 放同一事务会
        // 整个中止，导致首次启用永远建不出表。
        let _ = run_nft_script(&format!("delete table inet {NFT_TABLE}")).await;
        let nft_result = run_nft_script(&script).await;
        // TC 层 redirect 在 netfilter 之前，nft 的 `forward` 链看不到这些包。
        // eBPF 侧集合才是真正生效的阻断，nft 保留为兜底和可视化记录。
        let blocked_macs: Vec<[u8; 6]> = targets
            .iter()
            .filter_map(|(mac, _v4, _v6)| mac.map(|mac| [mac.0, mac.1, mac.2, mac.3, mac.4, mac.5]))
            .collect();
        let ebpf_result = landscape_ebpf::maps::route::set_device_guard_blocked_macs(
            &self.ebpf_paths,
            &blocked_macs,
        );
        tracing::debug!(count = blocked_macs.len(), "device guard eBPF block set synced");
        let result = match (nft_result, ebpf_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(error), _) => Err(error),
            (Ok(()), Err(error)) => Err(error),
        };

        let mut inner = self.inner.lock().await;
        match result {
            Ok(()) => {
                inner.last_error = None;
                inner.last_applied_at = Some(now_ms());
                if let Err(error) = persist(&self.path, &inner).await {
                    tracing::warn!(%error, "persist device guard apply result failed");
                }
                Ok(())
            }
            Err(error) => {
                inner.last_error = Some(error.clone());
                let audit_id = inner.next_audit_id;
                push_audit(
                    &mut inner,
                    DeviceGuardAuditEntry {
                        id: audit_id,
                        at: now_ms(),
                        action: DeviceGuardAuditAction::ApplyFailed,
                        entry_id: Uuid::nil(),
                        mac: None,
                        mode: None,
                        until: None,
                        note: Some(error.clone()),
                    },
                );
                inner.next_audit_id += 1;
                let _ = persist(&self.path, &inner).await;
                Err(DeviceGuardError::Apply(format!("规则已保存，但数据面下发失败：{error}")))
            }
        }
    }
}

fn now_ms() -> f64 {
    landscape_common::utils::time::get_f64_timestamp()
}

fn clean_note(note: String) -> String {
    note.trim().chars().take(80).collect()
}

fn tomorrow_midnight_ms(now_ms: f64) -> f64 {
    let now = Local
        .timestamp_millis_opt(now_ms as i64)
        .single()
        .unwrap_or_else(|| Local.timestamp_millis_opt(0).unwrap());
    let next_date = now.date_naive().succ_opt().unwrap_or(now.date_naive());
    let naive = next_date.and_hms_opt(0, 0, 0).unwrap_or(now.naive_local());
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|date| date.timestamp_millis() as f64)
        .unwrap_or(now_ms + 24.0 * 3_600_000.0)
}

fn local_midnight_ms(now_ms: f64) -> f64 {
    let now = Local
        .timestamp_millis_opt(now_ms as i64)
        .single()
        .unwrap_or_else(|| Local.timestamp_millis_opt(0).unwrap());
    let naive = now.date_naive().and_hms_opt(0, 0, 0).unwrap_or(now.naive_local());
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|date| date.timestamp_millis() as f64)
        .unwrap_or(now_ms - 24.0 * 3_600_000.0)
}

fn canonical_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => {
            v6.to_ipv4_mapped().map(|v4| v4.to_string()).unwrap_or_else(|| v6.to_string())
        }
        IpAddr::V4(v4) => v4.to_string(),
    }
}

fn validate_quota(quota: &DeviceGuardQuota) -> Result<(), DeviceGuardError> {
    if quota.limit_bytes == 0 {
        return Err(DeviceGuardError::Conflict("每日配额必须大于 0".into()));
    }
    Ok(())
}

fn validate_schedule(schedule: &DeviceGuardSchedule) -> Result<(), DeviceGuardError> {
    if schedule.days.is_empty() {
        return Err(DeviceGuardError::Conflict("时间表至少要选一天".into()));
    }
    if schedule.days.iter().any(|day| *day > 6) {
        return Err(DeviceGuardError::Conflict("时间表的星期取值必须是 0–6".into()));
    }
    if schedule.start_minute >= 1440 || schedule.end_minute >= 1440 {
        return Err(DeviceGuardError::Conflict("时间表的时必须是 00:00–23:59".into()));
    }
    if schedule.start_minute == schedule.end_minute {
        return Err(DeviceGuardError::Conflict("时间表的开始与结束不能相同".into()));
    }
    Ok(())
}

fn local_minute_ms(date: chrono::NaiveDate, minute: u16) -> Option<f64> {
    let hour = minute / 60;
    let minute = minute % 60;
    let naive = date.and_hms_opt(hour as u32, minute as u32, 0)?;
    Local.from_local_datetime(&naive).earliest().map(|value| value.timestamp_millis() as f64)
}

/// 时间表定义的是“允许窗口”：落在窗口内不阻断，否则阻断。
fn schedule_inside(schedule: &DeviceGuardSchedule, now_ms: f64) -> bool {
    let now = match Local.timestamp_millis_opt(now_ms as i64).single() {
        Some(now) => now,
        None => return false,
    };
    let minute = (now.hour() * 60 + now.minute()) as u16;
    let day = now.weekday().num_days_from_monday() as u8;
    let start = schedule.start_minute;
    let end = schedule.end_minute;
    if start < end {
        schedule.days.contains(&day) && minute >= start && minute < end
    } else if minute >= start {
        schedule.days.contains(&day)
    } else if minute < end {
        let previous = if day == 0 { 6 } else { day - 1 };
        schedule.days.contains(&previous)
    } else {
        false
    }
}

fn schedule_next_transition(schedule: &DeviceGuardSchedule, now_ms: f64) -> f64 {
    let now = match Local.timestamp_millis_opt(now_ms as i64).single() {
        Some(now) => now,
        None => return now_ms + 7.0 * 86_400_000.0,
    };
    let mut best: Option<f64> = None;
    for offset in 0..=8 {
        let Some(date) = now.date_naive().checked_add_signed(chrono::Duration::days(offset)) else {
            continue;
        };
        let day = date.weekday().num_days_from_monday() as u8;
        if !schedule.days.contains(&day) {
            continue;
        }
        let Some(start_at) = local_minute_ms(date, schedule.start_minute) else {
            continue;
        };
        let end_date = if schedule.end_minute <= schedule.start_minute {
            date.checked_add_signed(chrono::Duration::days(1))
        } else {
            Some(date)
        };
        let Some(end_date) = end_date else {
            continue;
        };
        let Some(end_at) = local_minute_ms(end_date, schedule.end_minute) else {
            continue;
        };
        for at in [start_at, end_at] {
            if at > now_ms + 1_000.0 && best.is_none_or(|current| at < current) {
                best = Some(at);
            }
        }
    }
    best.unwrap_or(now_ms + 7.0 * 86_400_000.0)
}

struct DeviceGuardActionSpec {
    mode: DeviceGuardMode,
    until: Option<f64>,
    blocked: bool,
    schedule: Option<DeviceGuardSchedule>,
    quota: Option<DeviceGuardQuota>,
    used_bytes: Option<u64>,
}

fn quota_blocked(used: u64, limit: u64) -> bool {
    used >= limit
}

fn mode_audit_action(mode: DeviceGuardMode) -> DeviceGuardAuditAction {
    match mode {
        DeviceGuardMode::Pause => DeviceGuardAuditAction::Pause,
        DeviceGuardMode::Isolate => DeviceGuardAuditAction::Isolate,
        DeviceGuardMode::Schedule => DeviceGuardAuditAction::Schedule,
        DeviceGuardMode::Quota => DeviceGuardAuditAction::Quota,
    }
}

fn action_spec(
    action: DeviceGuardAction,
    duration: Option<GuardPauseDuration>,
    schedule: Option<DeviceGuardSchedule>,
    quota: Option<DeviceGuardQuota>,
    quota_used: Option<u64>,
    has_quota_ips: bool,
    now: f64,
) -> Result<DeviceGuardActionSpec, DeviceGuardError> {
    match action {
        DeviceGuardAction::Pause => {
            let Some(duration) = duration else {
                return Err(DeviceGuardError::Conflict("暂停必须带时长".into()));
            };
            Ok(DeviceGuardActionSpec {
                mode: DeviceGuardMode::Pause,
                until: Some(duration.deadline_ms(now)),
                blocked: true,
                schedule: None,
                quota: None,
                used_bytes: None,
            })
        }
        DeviceGuardAction::Isolate => Ok(DeviceGuardActionSpec {
            mode: DeviceGuardMode::Isolate,
            until: None,
            blocked: true,
            schedule: None,
            quota: None,
            used_bytes: None,
        }),
        DeviceGuardAction::Schedule => {
            let Some(schedule) = schedule else {
                return Err(DeviceGuardError::Conflict("时间表必须带周计划".into()));
            };
            validate_schedule(&schedule)?;
            let inside = schedule_inside(&schedule, now);
            let next = schedule_next_transition(&schedule, now);
            Ok(DeviceGuardActionSpec {
                mode: DeviceGuardMode::Schedule,
                until: Some(next),
                blocked: !inside,
                schedule: Some(schedule),
                quota: None,
                used_bytes: None,
            })
        }
        DeviceGuardAction::Quota => {
            let Some(quota) = quota else {
                return Err(DeviceGuardError::Conflict("每日配额必须带限额".into()));
            };
            validate_quota(&quota)?;
            if !has_quota_ips {
                return Err(DeviceGuardError::Conflict(
                    "该设备没有可用于统计的 IP，无法启用每日配额".into(),
                ));
            }
            let used = quota_used.unwrap_or(0);
            Ok(DeviceGuardActionSpec {
                mode: DeviceGuardMode::Quota,
                until: Some(tomorrow_midnight_ms(now)),
                blocked: quota_blocked(used, quota.limit_bytes),
                schedule: None,
                quota: Some(quota),
                used_bytes: Some(used),
            })
        }
        DeviceGuardAction::Resume => unreachable!(),
    }
}

fn upsert_control(controls: &mut Vec<DeviceGuardControl>, control: DeviceGuardControl) {
    if let Some(existing) = controls.iter_mut().find(|existing| existing.key == control.key) {
        *existing = control;
    } else {
        controls.push(control);
    }
}

/// 时间表控制每次 tick 的翻转结果；状态未变返回 None，不重复写审计。
fn schedule_tick_update(
    previous_blocked: Option<bool>,
    inside: bool,
) -> Option<(bool, DeviceGuardAuditAction, &'static str)> {
    let blocked = !inside;
    if previous_blocked == Some(blocked) {
        return None;
    }
    if blocked {
        Some((true, DeviceGuardAuditAction::ScheduleBlocked, "进入时间表暂停窗口"))
    } else {
        Some((false, DeviceGuardAuditAction::ScheduleOpen, "离开暂停窗口，恢复放行"))
    }
}

fn quota_total<I: IntoIterator<Item = (u64, u64)>>(rows: I) -> u64 {
    rows.into_iter()
        .fold(0u64, |total, (ingress, egress)| total.saturating_add(ingress).saturating_add(egress))
}

/// 用量查询缺失（失败或无 IP）返回 None，调用方保留上一次阻断状态，不能按 0 放行。
fn quota_tick_reading(usage: Option<u64>, limit: u64) -> Option<(u64, bool)> {
    let used = usage?;
    Some((used, quota_blocked(used, limit)))
}

/// 一条控制此刻是否处于阻断态（AGENTS §11 硬句 R-5597a80e：下发只取阻断的控制，
/// 放行的设备不得留在 nft/eBPF 集合里）。
fn control_is_blocked(control: &DeviceGuardControl, now: f64) -> bool {
    match control.mode {
        DeviceGuardMode::Pause => !control.until.is_some_and(|deadline| deadline <= now),
        DeviceGuardMode::Isolate => true,
        DeviceGuardMode::Schedule => control.blocked.unwrap_or_else(|| {
            control
                .schedule
                .as_ref()
                .map(|schedule| !schedule_inside(schedule, now))
                .unwrap_or(false)
        }),
        DeviceGuardMode::Quota => control.blocked.unwrap_or(false),
    }
}

fn push_audit(inner: &mut GuardFile, mut entry: DeviceGuardAuditEntry) {
    entry.id = inner.next_audit_id;
    inner.audit.push(entry);
    if inner.audit.len() > AUDIT_LIMIT {
        let excess = inner.audit.len() - AUDIT_LIMIT;
        inner.audit.drain(0..excess);
    }
}

fn render_nft_script(
    targets: &[(Option<MacAddr>, Option<std::net::Ipv4Addr>, Vec<std::net::Ipv6Addr>)],
) -> String {
    // 旧表已由调用方单独删除；这里只做一次事务内重建。
    let mut script = String::new();
    script.push_str(&format!("add table inet {NFT_TABLE}\n"));
    script.push_str(&format!(
        "add chain inet {NFT_TABLE} forward {{ type filter hook forward priority 0; policy accept; }}\n"
    ));
    script.push_str(&format!("add set inet {NFT_TABLE} blocked_mac {{ type ether_addr; }}\n"));
    script.push_str(&format!("add set inet {NFT_TABLE} blocked4 {{ type ipv4_addr; }}\n"));
    script.push_str(&format!("add set inet {NFT_TABLE} blocked6 {{ type ipv6_addr; }}\n"));

    let mut macs = HashSet::new();
    let mut ips4 = HashSet::new();
    let mut ips6 = HashSet::new();
    for (mac, ipv4, ipv6) in targets {
        if let Some(mac) = mac {
            macs.insert(mac.to_string());
        }
        if let Some(ip) = ipv4 {
            ips4.insert(ip.to_string());
        }
        for ip in ipv6 {
            ips6.insert(ip.to_string());
        }
    }
    for mac in macs {
        script.push_str(&format!("add element inet {NFT_TABLE} blocked_mac {{ {mac} }}\n"));
    }
    for ip in ips4 {
        script.push_str(&format!("add element inet {NFT_TABLE} blocked4 {{ {ip} }}\n"));
    }
    for ip in ips6 {
        script.push_str(&format!("add element inet {NFT_TABLE} blocked6 {{ {ip} }}\n"));
    }

    // MAC 是主判据；IP 集合兜底 MAC 缺失或设备换到没有 L2 头的路径。
    script.push_str(&format!("add rule inet {NFT_TABLE} forward ether saddr @blocked_mac drop\n"));
    script.push_str(&format!("add rule inet {NFT_TABLE} forward ip saddr @blocked4 drop\n"));
    script.push_str(&format!("add rule inet {NFT_TABLE} forward ip6 saddr @blocked6 drop\n"));
    script
}

fn load_state(path: &Path) -> GuardFile {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<GuardFile>(&bytes) {
            Ok(file) => file,
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "device guard state is invalid; starting empty");
                GuardFile {
                    version: default_version(),
                    next_audit_id: 1,
                    ..GuardFile::default()
                }
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => GuardFile {
            version: default_version(),
            next_audit_id: 1,
            ..GuardFile::default()
        },
        Err(error) => {
            tracing::error!(%error, path = %path.display(), "read device guard state failed");
            GuardFile {
                version: default_version(),
                next_audit_id: 1,
                ..GuardFile::default()
            }
        }
    }
}

async fn persist(path: &Path, file: &GuardFile) -> Result<(), DeviceGuardError> {
    let Some(dir) = path.parent() else {
        return Err(DeviceGuardError::Apply("设备治理状态路径没有父目录".into()));
    };
    if let Err(error) = tokio::fs::create_dir_all(dir).await {
        return Err(DeviceGuardError::Apply(format!("创建设备治理目录失败：{error}")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let bytes = serde_json::to_vec_pretty(file)
        .map_err(|error| DeviceGuardError::Apply(format!("序列化设备治理状态失败：{error}")))?;
    let tmp = path.with_extension("json.tmp");
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut handle = options
        .open(&tmp)
        .await
        .map_err(|error| DeviceGuardError::Apply(format!("写入设备治理临时文件失败：{error}")))?;
    handle
        .write_all(&bytes)
        .await
        .map_err(|error| DeviceGuardError::Apply(format!("写入设备治理状态失败：{error}")))?;
    handle
        .sync_all()
        .await
        .map_err(|error| DeviceGuardError::Apply(format!("同步设备治理状态失败：{error}")))?;
    drop(handle);
    tokio::fs::rename(&tmp, path)
        .await
        .map_err(|error| DeviceGuardError::Apply(format!("替换设备治理状态失败：{error}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn fixed_pause_deadlines_are_exact() {
        let now = 1_000_000.0;
        assert_eq!(GuardPauseDuration::Minutes30.deadline_ms(now), now + 1_800_000.0);
        assert_eq!(GuardPauseDuration::Hour1.deadline_ms(now), now + 3_600_000.0);
    }

    #[test]
    fn tomorrow_deadline_lands_on_next_local_midnight() {
        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 10, 30, 0).single().unwrap().timestamp_millis()
                as f64;
        let deadline = GuardPauseDuration::Tomorrow.deadline_ms(now);
        let at = Local.timestamp_millis_opt(deadline as i64).single().unwrap();
        assert_eq!(at.date_naive(), chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap());
        assert_eq!((at.hour(), at.minute(), at.second()), (0, 0, 0));
    }

    #[test]
    fn schedule_window_handles_same_day_and_cross_midnight() {
        let day_window = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 8 * 60,
            end_minute: 22 * 60,
        };
        let at = |y, m, d, h, min| {
            Local.with_ymd_and_hms(y, m, d, h, min, 0).single().unwrap().timestamp_millis() as f64
        };
        // 2026-12-19 是周六。
        assert!(schedule_inside(&day_window, at(2026, 12, 19, 9, 0)));
        assert!(!schedule_inside(&day_window, at(2026, 12, 19, 23, 0)));
        assert!(!schedule_inside(&day_window, at(2026, 12, 20, 9, 0)));

        let night_window = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 20 * 60,
            end_minute: 6 * 60,
        };
        assert!(schedule_inside(&night_window, at(2026, 12, 19, 21, 0)));
        assert!(schedule_inside(&night_window, at(2026, 12, 20, 3, 0)));
        assert!(!schedule_inside(&night_window, at(2026, 12, 20, 12, 0)));
        assert!(!schedule_inside(&night_window, at(2026, 12, 19, 12, 0)));
    }

    #[test]
    fn schedule_rejects_empty_or_equal_windows() {
        let empty = DeviceGuardSchedule { days: vec![], start_minute: 60, end_minute: 120 };
        assert!(validate_schedule(&empty).is_err());
        let equal = DeviceGuardSchedule { days: vec![1], start_minute: 60, end_minute: 60 };
        assert!(validate_schedule(&equal).is_err());
        let bad_day = DeviceGuardSchedule { days: vec![9], start_minute: 60, end_minute: 120 };
        assert!(validate_schedule(&bad_day).is_err());
    }

    #[test]
    fn next_transition_is_the_nearest_boundary() {
        let schedule = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 20 * 60,
            end_minute: 22 * 60,
        };
        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 12, 30, 0).single().unwrap().timestamp_millis()
                as f64;
        let next = schedule_next_transition(&schedule, now);
        let at = Local.timestamp_millis_opt(next as i64).single().unwrap();
        assert_eq!((at.hour(), at.minute()), (20, 0));
    }

    #[test]
    fn quota_rejects_zero_limit() {
        assert!(validate_quota(&DeviceGuardQuota { limit_bytes: 0 }).is_err());
        assert!(validate_quota(&DeviceGuardQuota { limit_bytes: 1 }).is_ok());
    }

    #[test]
    fn canonical_ip_unwraps_ipv4_mapped_addresses() {
        assert_eq!(canonical_ip(IpAddr::V4(Ipv4Addr::new(192, 168, 5, 35))), "192.168.5.35");
        assert_eq!(
            canonical_ip(IpAddr::V6("::ffff:192.168.5.35".parse().unwrap())),
            "192.168.5.35"
        );
        assert_eq!(canonical_ip(IpAddr::V6(Ipv6Addr::LOCALHOST)), "::1");
    }

    #[test]
    fn local_midnight_lands_on_today_start() {
        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 10, 30, 0).single().unwrap().timestamp_millis()
                as f64;
        let midnight = local_midnight_ms(now);
        let at = Local.timestamp_millis_opt(midnight as i64).single().unwrap();
        assert_eq!(at.date_naive(), chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap());
        assert_eq!((at.hour(), at.minute(), at.second()), (0, 0, 0));
    }

    #[test]
    fn nft_script_blocks_mac_and_addresses_but_not_management() {
        let script = render_nft_script(&[(
            Some(MacAddr::from([0xbc, 0x24, 0x11, 0xde, 0x6f, 0x30])),
            Some(Ipv4Addr::new(192, 168, 5, 35)),
            vec![Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 0x35)],
        )]);
        assert!(script.contains("table inet ostium_device_guard"));
        assert!(script.contains("ether saddr @blocked_mac drop"));
        assert!(script.contains("ip saddr @blocked4 drop"));
        assert!(script.contains("ip6 saddr @blocked6 drop"));
        assert!(script.contains("bc:24:11:de:6f:30"));
        assert!(script.contains("192.168.5.35"));
        assert!(script.contains("fd00::35"));
        assert!(!script.contains("ostium_mgmt"));
        assert!(!script.contains("hook input"));
    }

    #[test]
    fn dataplane_apply_keeps_management_access_untouched() {
        let script = render_nft_script(&[]);
        assert_eq!(script.matches("hook ").count(), 1);
        assert!(script.contains("hook forward"));
        assert!(!script.contains("hook input"));
        assert!(!script.contains("hook output"));
        assert!(!script.contains("flush ruleset"));
        assert!(!script.contains("ostium_mgmt"));
        assert!(
            script
                .lines()
                .filter(|line| line.contains(" drop"))
                .all(|line| line.contains(" forward "))
        );

        // 生产代码只替换本模块的独立 nft 表；不调用管理白名单建表、不改管理端口、不整表清空。
        let source = include_str!("device_guard.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains("ostium_mgmt"));
        assert!(!production.contains("hook input"));
        assert!(!production.contains("build_nft_script"));
        assert!(!production.contains("https_port"));
        assert!(!production.contains("listen_port"));
        assert!(!production.contains("flush ruleset"));
        assert!(production.contains("run_nft_script(&format!(\"delete table inet {NFT_TABLE}\"))"));
    }

    #[test]
    fn empty_controls_still_rebuild_empty_table() {
        let script = render_nft_script(&[]);
        assert!(!script.contains("delete table"));
        assert!(script.contains("add table inet ostium_device_guard"));
        assert!(!script.contains("add element"));
        assert!(script.contains("policy accept"));
    }

    #[test]
    fn audit_ring_keeps_only_latest_entries() {
        let mut file = GuardFile {
            version: 1,
            next_audit_id: 1,
            ..GuardFile::default()
        };
        for _ in 0..AUDIT_LIMIT + 5 {
            let id = file.next_audit_id;
            push_audit(
                &mut file,
                DeviceGuardAuditEntry {
                    id,
                    at: 0.0,
                    action: DeviceGuardAuditAction::Pause,
                    entry_id: Uuid::nil(),
                    mac: None,
                    mode: Some(DeviceGuardMode::Pause),
                    until: None,
                    note: None,
                },
            );
            file.next_audit_id += 1;
        }
        assert_eq!(file.audit.len(), AUDIT_LIMIT);
        assert_eq!(file.audit.first().unwrap().id, 6);
    }

    /// AGENTS §11 硬句 R-33667fc2：时间表是「允许窗口」，`[start, end)` 半开；`start > end` 跨午夜；
    /// 空星期、星期越界、分钟越界、start == end 一律 Conflict（→ 409）。
    #[test]
    fn schedule_window_is_half_open_and_rejects_out_of_range_minutes() {
        let day_window = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 8 * 60,
            end_minute: 22 * 60,
        };
        let at = |y, m, d, h, min| {
            Local.with_ymd_and_hms(y, m, d, h, min, 0).single().unwrap().timestamp_millis() as f64
        };
        // 2026-12-19 是周六（days 里 5 就是它）。
        assert!(!schedule_inside(&day_window, at(2026, 12, 19, 7, 59)));
        assert!(schedule_inside(&day_window, at(2026, 12, 19, 8, 0)));
        assert!(schedule_inside(&day_window, at(2026, 12, 19, 21, 59)));
        assert!(!schedule_inside(&day_window, at(2026, 12, 19, 22, 0)));

        // 跨午夜：周六 20:00–06:00，窗口尾巴落在周日清晨；周五不在 days 里。
        let night_window = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 20 * 60,
            end_minute: 6 * 60,
        };
        assert!(!schedule_inside(&night_window, at(2026, 12, 18, 3, 0)));
        assert!(!schedule_inside(&night_window, at(2026, 12, 18, 21, 0)));
        assert!(schedule_inside(&night_window, at(2026, 12, 19, 20, 0)));
        assert!(schedule_inside(&night_window, at(2026, 12, 20, 5, 59)));
        assert!(!schedule_inside(&night_window, at(2026, 12, 20, 6, 0)));
        assert!(!schedule_inside(&night_window, at(2026, 12, 20, 12, 0)));

        let conflict = |s: &DeviceGuardSchedule| {
            matches!(validate_schedule(s), Err(DeviceGuardError::Conflict(_)))
        };
        assert!(conflict(&DeviceGuardSchedule { days: vec![1], start_minute: 60, end_minute: 60 }));
        assert!(conflict(&DeviceGuardSchedule { days: vec![], start_minute: 60, end_minute: 120 }));
        assert!(conflict(&DeviceGuardSchedule {
            days: vec![7],
            start_minute: 60,
            end_minute: 120
        }));
        assert!(conflict(&DeviceGuardSchedule {
            days: vec![1],
            start_minute: 1440,
            end_minute: 120
        }));
        assert!(conflict(&DeviceGuardSchedule {
            days: vec![1],
            start_minute: 60,
            end_minute: 1440
        }));
        assert!(validate_schedule(&day_window).is_ok());
        assert!(validate_schedule(&night_window).is_ok());
    }

    /// AGENTS §11 硬句 R-67b083bd：四模式互斥（同设备只留一条控制）；暂停必须带时长，
    /// 隔离无到期时间；保存与恢复（Resume 删控制）都写审计并立即下发。
    #[test]
    fn four_modes_are_exclusive_pause_duration_isolate_no_expiry_and_resume_clears() {
        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 10, 0, 0).single().unwrap().timestamp_millis()
                as f64;
        let pause = action_spec(
            DeviceGuardAction::Pause,
            Some(GuardPauseDuration::Hour1),
            None,
            None,
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(pause.mode, DeviceGuardMode::Pause);
        assert_eq!(pause.until, Some(now + 3_600_000.0));
        assert!(pause.blocked);
        assert!(action_spec(DeviceGuardAction::Pause, None, None, None, None, false, now).is_err());

        let isolate =
            action_spec(DeviceGuardAction::Isolate, None, None, None, None, false, now).unwrap();
        assert_eq!(isolate.mode, DeviceGuardMode::Isolate);
        assert_eq!(isolate.until, None);
        assert!(isolate.blocked);

        let schedule = action_spec(
            DeviceGuardAction::Schedule,
            None,
            Some(DeviceGuardSchedule {
                days: vec![5],
                start_minute: 18 * 60,
                end_minute: 22 * 60,
            }),
            None,
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(schedule.mode, DeviceGuardMode::Schedule);
        assert!(schedule.blocked);
        assert!(schedule.until.is_some());

        let quota = action_spec(
            DeviceGuardAction::Quota,
            None,
            None,
            Some(DeviceGuardQuota { limit_bytes: 100 }),
            Some(100),
            true,
            now,
        )
        .unwrap();
        assert_eq!(quota.mode, DeviceGuardMode::Quota);
        assert!(quota.blocked);
        assert_eq!(quota.used_bytes, Some(100));
        assert_eq!(quota.until, Some(tomorrow_midnight_ms(now)));

        let make = |mode: DeviceGuardMode| DeviceGuardControl {
            key: "aa:bb:cc:dd:ee:ff".into(),
            entry_id: Uuid::nil(),
            mac: None,
            ipv4: None,
            ipv6: vec![],
            mode,
            until: None,
            blocked: None,
            schedule: None,
            quota: None,
            used_bytes: None,
            note: None,
            created_at: 0.0,
            updated_at: 0.0,
        };
        let mut controls = vec![make(DeviceGuardMode::Pause)];
        upsert_control(&mut controls, make(DeviceGuardMode::Schedule));
        assert_eq!(controls.len(), 1);
        assert_eq!(controls[0].mode, DeviceGuardMode::Schedule);
        let mut other = make(DeviceGuardMode::Quota);
        other.key = "11:22:33:44:55:66".into();
        upsert_control(&mut controls, other);
        assert_eq!(controls.len(), 2);

        let source = include_str!("device_guard.rs");
        let production = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(production.contains("upsert_control(&mut inner.controls, control.clone());"));
        let apply_at = production.find("pub async fn apply_action(").unwrap();
        let apply_tail = &production[apply_at..];
        let resume_at = apply_tail.find("if action == DeviceGuardAction::Resume {").unwrap();
        let spec_at = apply_tail.find("let spec = action_spec(").unwrap();
        let resume_tail = &apply_tail[resume_at..];
        let remove_at = resume_tail.find("inner.controls.remove(position);").unwrap();
        let audit_at = resume_tail.find("action: DeviceGuardAuditAction::Resume,").unwrap();
        let active_at = resume_tail.find("self.apply_active().await?;").unwrap();
        assert!(resume_at < spec_at);
        assert!(remove_at < audit_at && audit_at < active_at);
        let apply_active_at = production.find("async fn apply_active(").unwrap();
        let active_tail = &production[apply_active_at..];
        let delete_at = active_tail.find("delete table inet {NFT_TABLE}").unwrap();
        let render_at = active_tail.find("render_nft_script(&targets)").unwrap();
        let ebpf_at = active_tail.find("set_device_guard_blocked_macs").unwrap();
        assert!(render_at < delete_at && delete_at < ebpf_at);
    }

    /// AGENTS §11 硬句 R-09562323：每日配额按本地自然日累计上下行字节并按 used >= limit 阻断；
    /// 保存时无可用 IP 拒绝，查询失败保留上次状态；until 固定为下一次本地零点，跨日重置。
    #[test]
    fn quota_usage_sums_and_saturates_and_tick_keeps_state_on_query_failure() {
        assert_eq!(quota_total([(10u64, 20u64), (5, 7)]), 42);
        assert_eq!(quota_total([(u64::MAX, 1)]), u64::MAX);
        assert!(quota_blocked(100, 100));
        assert!(quota_blocked(101, 100));
        assert!(!quota_blocked(99, 100));
        assert_eq!(quota_tick_reading(Some(99), 100), Some((99, false)));
        assert_eq!(quota_tick_reading(Some(100), 100), Some((100, true)));
        assert_eq!(quota_tick_reading(None, 100), None);

        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 23, 59, 0).single().unwrap().timestamp_millis()
                as f64;
        let tomorrow = tomorrow_midnight_ms(now);
        let at = Local.timestamp_millis_opt(tomorrow as i64).single().unwrap();
        assert_eq!(at.date_naive(), chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap());
        assert_eq!((at.hour(), at.minute(), at.second()), (0, 0, 0));
        assert!(
            action_spec(
                DeviceGuardAction::Quota,
                None,
                None,
                Some(DeviceGuardQuota { limit_bytes: 100 }),
                Some(10),
                false,
                now,
            )
            .is_err()
        );
        let saved = action_spec(
            DeviceGuardAction::Quota,
            None,
            None,
            Some(DeviceGuardQuota { limit_bytes: 100 }),
            Some(150),
            true,
            now,
        )
        .unwrap();
        assert!(saved.blocked);
        assert_eq!(saved.until, Some(tomorrow));

        let source = include_str!("device_guard.rs");
        let production = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        let apply_at = production.find("pub async fn apply_action(").unwrap();
        let apply_tail = &production[apply_at..];
        assert!(
            apply_tail
                .contains("self.usage_for_ips(&quota_ips).await.map_err(DeviceGuardError::Apply)?")
        );
        let tick_at = production.find("async fn expire_and_apply(").unwrap();
        let tick_tail = &production[tick_at..];
        assert!(tick_tail.contains("quota_tick_reading("));
        assert!(tick_tail.contains("保留上一次状态，不能按 0 放行"));
        assert!(tick_tail.contains("tomorrow_midnight_ms(now)"));
        let usage_at = production.find("async fn usage_for_ips(").unwrap();
        let usage_tail = &production[usage_at..];
        assert!(usage_tail.contains("local_midnight_ms(now)"));
        assert!(usage_tail.contains("quota_total("));
        assert!(usage_tail.contains("total_ingress_bytes"));
        assert!(usage_tail.contains("total_egress_bytes"));
    }

    /// AGENTS §11 硬句 R-5597a80e：30 秒 tick 收敛时间表/配额边界并写翻转审计
    /// （schedule_blocked / schedule_open），保存写 schedule / resume 审计。
    #[test]
    fn schedule_tick_flips_write_open_blocked_audit_and_runs_every_30s() {
        let open = schedule_tick_update(Some(true), true).unwrap();
        assert!(!open.0);
        assert_eq!(open.1, DeviceGuardAuditAction::ScheduleOpen);
        assert!(open.2.contains("恢复放行"));
        let blocked = schedule_tick_update(Some(false), false).unwrap();
        assert!(blocked.0);
        assert_eq!(blocked.1, DeviceGuardAuditAction::ScheduleBlocked);
        assert!(blocked.2.contains("暂停窗口"));
        assert!(schedule_tick_update(Some(true), false).is_none());
        assert!(schedule_tick_update(Some(false), true).is_none());
        assert_eq!(mode_audit_action(DeviceGuardMode::Schedule), DeviceGuardAuditAction::Schedule);
        assert_eq!(mode_audit_action(DeviceGuardMode::Pause), DeviceGuardAuditAction::Pause);
        assert_eq!(mode_audit_action(DeviceGuardMode::Isolate), DeviceGuardAuditAction::Isolate);
        assert_eq!(mode_audit_action(DeviceGuardMode::Quota), DeviceGuardAuditAction::Quota);

        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 10, 0, 0).single().unwrap().timestamp_millis()
                as f64;
        let spec = action_spec(
            DeviceGuardAction::Schedule,
            None,
            Some(DeviceGuardSchedule {
                days: vec![5],
                start_minute: 8 * 60,
                end_minute: 22 * 60,
            }),
            None,
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(mode_audit_action(spec.mode), DeviceGuardAuditAction::Schedule);
        assert!(!spec.blocked);

        let source = include_str!("device_guard.rs");
        let production = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(
            production.contains("let mut tick = tokio::time::interval(Duration::from_secs(30));")
        );
        assert!(production.contains("MissedTickBehavior::Skip"));
        assert!(production.contains("clone.expire_and_apply(\"tick\").await;"));
        let tick_at = production.find("async fn expire_and_apply(").unwrap();
        let tick_tail = &production[tick_at..];
        assert!(tick_tail.contains("schedule_tick_update(control.blocked, inside)"));
        assert!(tick_tail.contains("transitions.push(("));
        let apply_at = production.find("pub async fn apply_action(").unwrap();
        let apply_tail = &production[apply_at..];
        assert!(apply_tail.contains("action: audit_action"));
        assert!(apply_tail.contains("action: DeviceGuardAuditAction::Resume"));
    }

    /// AGENTS §11 硬句 R-5597a80e（下发只取阻断的控制）：暂停过期/未到期、隔离恒阻断、
    /// 时间表看 blocked 或窗口计算、配额未标 blocked 不放行。
    #[test]
    fn blocked_selection_drops_resumed_expired_and_open_controls() {
        let now =
            Local.with_ymd_and_hms(2026, 12, 19, 10, 0, 0).single().unwrap().timestamp_millis()
                as f64;
        let later = now + 60_000.0;
        let night = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 20 * 60,
            end_minute: 6 * 60,
        };
        let day = DeviceGuardSchedule {
            days: vec![5],
            start_minute: 8 * 60,
            end_minute: 22 * 60,
        };
        let control = |mode: DeviceGuardMode| DeviceGuardControl {
            key: "aa:bb:cc:dd:ee:ff".into(),
            entry_id: Uuid::nil(),
            mac: None,
            ipv4: None,
            ipv6: vec![],
            mode,
            until: None,
            blocked: None,
            schedule: None,
            quota: None,
            used_bytes: None,
            note: None,
            created_at: 0.0,
            updated_at: 0.0,
        };

        // 暂停：到期前阻断，到期后放行（不得留在集合里），无到期时间按阻断算。
        let mut pause = control(DeviceGuardMode::Pause);
        pause.until = Some(later);
        assert!(control_is_blocked(&pause, now));
        pause.until = Some(now - 1.0);
        assert!(!control_is_blocked(&pause, now));
        pause.until = Some(now);
        assert!(!control_is_blocked(&pause, now));
        pause.until = None;
        assert!(control_is_blocked(&pause, now));

        // 隔离：恒阻断。
        assert!(control_is_blocked(&control(DeviceGuardMode::Isolate), now));

        // 时间表：有 blocked 标记以标记为准；没有标记时按窗口算（窗口内放行，窗口外阻断）。
        let mut schedule = control(DeviceGuardMode::Schedule);
        schedule.blocked = Some(true);
        assert!(control_is_blocked(&schedule, now));
        schedule.blocked = Some(false);
        assert!(!control_is_blocked(&schedule, now));
        schedule.blocked = None;
        schedule.schedule = Some(day.clone());
        assert!(!control_is_blocked(&schedule, now));
        schedule.schedule = Some(night.clone());
        assert!(control_is_blocked(&schedule, now));
        schedule.schedule = None;
        assert!(!control_is_blocked(&schedule, now));

        // 配额：只有 blocked=true 才下发；未标记或已放行都不进集合。
        let mut quota = control(DeviceGuardMode::Quota);
        assert!(!control_is_blocked(&quota, now));
        quota.blocked = Some(true);
        assert!(control_is_blocked(&quota, now));
        quota.blocked = Some(false);
        assert!(!control_is_blocked(&quota, now));
    }

    #[test]
    fn state_key_prefers_mac_and_falls_back_to_entry_uuid() {
        let entry_id = Uuid::new_v4();
        let mac = MacAddr(0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff);
        assert_eq!(state_key(Some(mac), entry_id), mac.to_string());
        assert_eq!(state_key(None, entry_id), format!("entry:{entry_id}"));
    }

    #[test]
    fn legacy_state_without_blocked_schedule_quota_fields_still_loads() {
        let entry_id = Uuid::new_v4();
        let legacy_control = serde_json::json!({
            "key": "aa:bb:cc:dd:ee:ff",
            "entry_id": entry_id,
            "mac": "aa:bb:cc:dd:ee:ff",
            "ipv4": null,
            "ipv6": [],
            "mode": "pause",
            "until": null,
            "note": null,
            "created_at": 0.0,
            "updated_at": 0.0
        });
        let parsed: DeviceGuardControl = serde_json::from_value(legacy_control).unwrap();
        assert_eq!(parsed.blocked, None);
        assert!(parsed.schedule.is_none());
        assert!(parsed.quota.is_none());
        assert_eq!(parsed.used_bytes, None);

        let file: GuardFile = serde_json::from_str("{}").unwrap();
        assert_eq!(file.version, 1);
        assert!(file.controls.is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn persist_writes_state_atomically_with_private_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("ostium-dg-test-{}", Uuid::new_v4()));
        let path = dir.join(STATE_FILE);
        let file = GuardFile {
            version: 1,
            next_audit_id: 1,
            ..GuardFile::default()
        };
        persist(&path, &file).await.unwrap();

        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!path.with_extension("json.tmp").exists());
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"version\": 1") || raw.contains("\"version\":1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
