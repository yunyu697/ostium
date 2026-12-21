use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::metric::connect::{ConnectHistoryQueryParams, IpHistoryStat};
use landscape_common::net::MacAddr;
use landscape_common::utils::time::get_f64_timestamp;
use landscape_core::lan_device::{
    AddressSourceV4, AddressSourceV6, DhcpLeaseTimes, LanDeviceEntry,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::LandscapeApp;
use crate::api::{ApiPath, ApiQuery};
use crate::error::LandscapeApiError;
use crate::system::device_guard::{
    DeviceGuardAction, DeviceGuardAuditResponse, DeviceGuardControl, DeviceGuardError,
    DeviceGuardQuota, DeviceGuardSchedule, DeviceGuardStateView, GuardPauseDuration,
};
use crate::{api::LandscapeApiResp, error::LandscapeApiResult};

pub fn get_lan_device_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_lan_devices))
        .routes(routes!(get_lan_device_traffic))
        .routes(routes!(get_device_guard))
        .routes(routes!(get_device_guard_audit))
        .routes(routes!(update_device_guard))
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct DeviceGuardActionRequest {
    pub action: DeviceGuardAction,
    /// `pause` 必填；`isolate` / `resume` 忽略。
    #[schema(nullable = false)]
    pub duration: Option<GuardPauseDuration>,
    /// `schedule` 必填：周计划允许窗口；其它动作忽略。
    #[schema(nullable = false)]
    pub schedule: Option<DeviceGuardSchedule>,
    /// `quota` 必填：每日字节配额；其它动作忽略。
    #[schema(nullable = false)]
    pub quota: Option<DeviceGuardQuota>,
    /// 操作备注，最多 80 字，会原样写进审计。
    #[schema(nullable = false)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct DeviceGuardAuditQuery {
    #[schema(nullable = false)]
    pub limit: Option<usize>,
}

/// How the device's IPv4 address came to be observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LanDeviceIpv4Source {
    Static,
    Lease,
    Arp,
}

impl From<AddressSourceV4> for LanDeviceIpv4Source {
    fn from(source: AddressSourceV4) -> Self {
        match source {
            AddressSourceV4::Static => Self::Static,
            AddressSourceV4::Lease => Self::Lease,
            AddressSourceV4::Arp => Self::Arp,
        }
    }
}

/// How one of the device's IPv6 addresses came to be observed. Scope wins
/// over provenance: link-local (fe80::/10) addresses are auto-generated on
/// every interface and the directory files ND-discovered ones under
/// `Slaac`, so they are classified by scope instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LanDeviceIpv6Source {
    Static,
    Dhcpv6,
    Slaac,
    LinkLocal,
}

impl LanDeviceIpv6Source {
    fn classify(source: AddressSourceV6, ip: Ipv6Addr) -> Self {
        if ip.is_unicast_link_local() {
            return Self::LinkLocal;
        }
        match source {
            AddressSourceV6::Static => Self::Static,
            AddressSourceV6::Dhcpv6 => Self::Dhcpv6,
            AddressSourceV6::Slaac => Self::Slaac,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LanDeviceIpv4View {
    #[schema(value_type = String)]
    pub ip: Ipv4Addr,
    pub source: LanDeviceIpv4Source,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LanDeviceIpv6View {
    #[schema(value_type = String)]
    pub ip: Ipv6Addr,
    pub source: LanDeviceIpv6Source,
}

/// DHCPv4 lease clock, folded from `Allocated` events.
#[derive(Debug, PartialEq, Serialize, ToSchema)]
pub struct LanDeviceLeaseView {
    #[schema(value_type = String)]
    pub ip: Ipv4Addr,
    /// Epoch milliseconds of the last request/assignment/renewal.
    pub last_request: f64,
    /// Epoch milliseconds when the lease expires.
    pub expires: f64,
}

/// One LAN device as seen by the directory (live-table cut through the
/// snapshot for a mutually consistent listing).
#[derive(Debug, Serialize, ToSchema)]
pub struct LanDeviceView {
    pub entry_id: Uuid,
    #[schema(nullable = false)]
    pub device_id: Option<Uuid>,
    #[schema(nullable = false)]
    pub mac: Option<MacAddr>,
    #[schema(nullable = false)]
    pub display_name: Option<String>,
    #[schema(nullable = false)]
    pub hostname: Option<String>,
    #[schema(nullable = false)]
    pub ipv4: Option<LanDeviceIpv4View>,
    /// Observed addresses, sorted by address for a stable listing.
    pub ipv6_addrs: Vec<LanDeviceIpv6View>,
    #[schema(nullable = false)]
    pub iface_name: Option<String>,
    /// Online heuristic (recent device contact, unexpired DHCPv4 lease, or
    /// a server-tracked DHCPv6 address; a lingering ARP-observed IPv4 is
    /// inventory, not liveness).
    pub online: bool,
    /// Epoch milliseconds of the last device-side observation; 0 = enrolled
    /// but never observed.
    pub last_active: f64,
    /// ARP liveness trail: 24 scan-interval buckets, oldest first.
    pub arp_presence: Vec<bool>,
    #[schema(nullable = false)]
    pub arp_last_seen: Option<f64>,
    #[schema(nullable = false)]
    pub dhcp_lease: Option<LanDeviceLeaseView>,
}

fn lease_view(lease: DhcpLeaseTimes) -> LanDeviceLeaseView {
    LanDeviceLeaseView {
        ip: lease.ip,
        last_request: lease.last_request,
        expires: lease.expires,
    }
}

fn to_view(entry: &LanDeviceEntry, now: f64) -> LanDeviceView {
    let mut ipv6_addrs: Vec<LanDeviceIpv6View> = entry
        .ipv6_addrs
        .iter()
        .map(|(ip, source)| LanDeviceIpv6View {
            ip: *ip,
            source: LanDeviceIpv6Source::classify(*source, *ip),
        })
        .collect();
    ipv6_addrs.sort_by_key(|view| view.ip);

    LanDeviceView {
        entry_id: entry.entry_id,
        device_id: entry.device_id,
        mac: entry.mac,
        display_name: entry.display_name.clone(),
        hostname: entry.hostname.clone(),
        ipv4: entry.ipv4.map(|ip| LanDeviceIpv4View {
            ip,
            // A present address without a source tag only occurs behind a
            // stale index; treat it as the weakest evidence.
            source: LanDeviceIpv4Source::from(entry.ipv4_source.unwrap_or(AddressSourceV4::Arp)),
        }),
        ipv6_addrs,
        iface_name: entry.iface_name.clone(),
        online: entry.is_online(),
        last_active: entry.last_active,
        arp_presence: entry.arp_presence.series(now),
        arp_last_seen: entry.arp_last_seen,
        dhcp_lease: entry.dhcp_lease.map(lease_view),
    }
}

fn sort_key(view: &LanDeviceView) -> (String, String, Uuid) {
    let name = view
        .display_name
        .clone()
        .or_else(|| view.hostname.clone())
        .or_else(|| view.mac.map(|mac| mac.to_string()))
        .unwrap_or_default();
    (view.iface_name.clone().unwrap_or_default(), name, view.entry_id)
}

/// 设备页的流量汇总。单位沿用连接历史：`ingress` 是下载，`egress` 是上传。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct LanDeviceTrafficStat {
    pub ingress_bytes: u64,
    pub egress_bytes: u64,
    pub ingress_packets: u64,
    pub egress_packets: u64,
    pub connect_count: u64,
}

impl LanDeviceTrafficStat {
    fn merge(&mut self, other: &Self) {
        self.ingress_bytes += other.ingress_bytes;
        self.egress_bytes += other.egress_bytes;
        self.ingress_packets += other.ingress_packets;
        self.egress_packets += other.egress_packets;
        self.connect_count += other.connect_count;
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LanDeviceTrafficView {
    pub entry_id: Uuid,
    #[schema(nullable = false)]
    pub mac: Option<MacAddr>,
    #[schema(value_type = Option<String>, nullable = false)]
    pub ipv4: Option<Ipv4Addr>,
    /// 24 小时窗口；没有历史行时为 null，前端必须显示 `—`，不能伪装成 0。
    #[schema(nullable = false)]
    pub traffic_24h: Option<LanDeviceTrafficStat>,
    #[schema(nullable = false)]
    pub traffic_7d: Option<LanDeviceTrafficStat>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LanDeviceTrafficResponse {
    pub generated_at: f64,
    pub window_24h_start: f64,
    pub window_7d_start: f64,
    pub window_end: f64,
    /// 连接历史查询是否可用；`false` 时 `reason` 说明原因，页面按缺失处理。
    pub available: bool,
    #[schema(nullable = false)]
    pub reason: Option<String>,
    pub items: Vec<LanDeviceTrafficView>,
}

fn canonical_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => {
            v6.to_ipv4_mapped().map(|v4| v4.to_string()).unwrap_or_else(|| v6.to_string())
        }
        IpAddr::V4(v4) => v4.to_string(),
    }
}

fn ip_history_map(stats: Vec<IpHistoryStat>) -> HashMap<String, LanDeviceTrafficStat> {
    stats
        .into_iter()
        .map(|stat| {
            (
                canonical_ip(stat.ip),
                LanDeviceTrafficStat {
                    ingress_bytes: stat.total_ingress_bytes,
                    egress_bytes: stat.total_egress_bytes,
                    ingress_packets: stat.total_ingress_pkts,
                    egress_packets: stat.total_egress_pkts,
                    connect_count: u64::from(stat.connect_count),
                },
            )
        })
        .collect()
}

fn merge_entry_traffic(
    ips: &[String],
    stats: &HashMap<String, LanDeviceTrafficStat>,
) -> Option<LanDeviceTrafficStat> {
    let mut merged = LanDeviceTrafficStat::default();
    let mut found = false;
    for ip in ips {
        if let Some(stat) = stats.get(ip) {
            merged.merge(stat);
            found = true;
        }
    }
    found.then_some(merged)
}

fn traffic_views(
    entries: &[LanDeviceEntry],
    entry_ips: &HashMap<Uuid, Vec<String>>,
    stats_24h: Option<&HashMap<String, LanDeviceTrafficStat>>,
    stats_7d: Option<&HashMap<String, LanDeviceTrafficStat>>,
) -> Vec<LanDeviceTrafficView> {
    let mut views: Vec<LanDeviceTrafficView> = entries
        .iter()
        .map(|entry| {
            let ips = entry_ips.get(&entry.entry_id).map(Vec::as_slice).unwrap_or_default();
            LanDeviceTrafficView {
                entry_id: entry.entry_id,
                mac: entry.mac,
                ipv4: entry.ipv4,
                traffic_24h: stats_24h.and_then(|stats| merge_entry_traffic(ips, stats)),
                traffic_7d: stats_7d.and_then(|stats| merge_entry_traffic(ips, stats)),
            }
        })
        .collect();
    views.sort_by_key(|view| view.entry_id);
    views
}

/// 连接历史单次查询最多返回 200 个源地址；设备 IPv6 临时地址可能超过这个上限，
/// 因此按 200 个地址分批查询再合并，避免高地址数设备被截断成缺失。
const TRAFFIC_IP_CHUNK: usize = 200;

async fn query_ip_stats_chunked(
    state: &LandscapeApp,
    start: f64,
    end: f64,
    ips: &[String],
) -> Result<HashMap<String, LanDeviceTrafficStat>, String> {
    let mut stats: HashMap<String, LanDeviceTrafficStat> = HashMap::new();
    for chunk in ips.chunks(TRAFFIC_IP_CHUNK) {
        let params = ConnectHistoryQueryParams {
            start_time: Some(start as u64),
            end_time: Some(end as u64),
            limit: Some(chunk.len()),
            src_ips: Some(chunk.to_vec()),
            ..Default::default()
        };
        let rows = state
            .system
            .metric_service
            .history_src_ip_stats(params)
            .await
            .map_err(|error| error.to_string())?;
        for (ip, stat) in ip_history_map(rows) {
            stats.insert(ip, stat);
        }
    }
    Ok(stats)
}

#[utoipa::path(
    get,
    path = "/lan_devices/traffic",
    tag = "LAN Devices",
    operation_id = "get_lan_device_traffic",
    responses((status = 200, description = "Success", body = CommonApiResp<LanDeviceTrafficResponse>))
)]
async fn get_lan_device_traffic(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<LanDeviceTrafficResponse> {
    let snapshot = state.lan_device_directory.snapshot();
    let now = get_f64_timestamp();
    let start_24h = now - 24.0 * 60.0 * 60.0 * 1000.0;
    let start_7d = start_24h - 6.0 * 24.0 * 60.0 * 60.0 * 1000.0;

    let entries: Vec<LanDeviceEntry> =
        snapshot.entries.values().map(|entry| entry.as_ref().clone()).collect();
    let mut entry_ips: HashMap<Uuid, Vec<String>> = HashMap::new();
    let mut all_ips: HashSet<String> = HashSet::new();
    for entry in &entries {
        let mut ips = Vec::new();
        if let Some(ip) = entry.ipv4 {
            let value = canonical_ip(IpAddr::V4(ip));
            all_ips.insert(value.clone());
            ips.push(value);
        }
        for ip in entry.ipv6_addrs.keys() {
            let value = canonical_ip(IpAddr::V6(*ip));
            all_ips.insert(value.clone());
            ips.push(value);
        }
        entry_ips.insert(entry.entry_id, ips);
    }

    let mut response = LanDeviceTrafficResponse {
        generated_at: now,
        window_24h_start: start_24h,
        window_7d_start: start_7d,
        window_end: now,
        available: true,
        reason: None,
        items: traffic_views(&entries, &entry_ips, None, None),
    };

    if all_ips.is_empty() {
        return LandscapeApiResp::success(response);
    }

    let ips: Vec<String> = all_ips.into_iter().collect();
    let stats_24h = match query_ip_stats_chunked(&state, start_24h, now, &ips).await {
        Ok(stats) => stats,
        Err(error) => {
            response.available = false;
            response.reason = Some(format!("连接历史查询失败：{error}"));
            return LandscapeApiResp::success(response);
        }
    };
    let stats_7d = match query_ip_stats_chunked(&state, start_7d, now, &ips).await {
        Ok(stats) => stats,
        Err(error) => {
            response.available = false;
            response.reason = Some(format!("连接历史查询失败：{error}"));
            return LandscapeApiResp::success(response);
        }
    };

    response.items = traffic_views(&entries, &entry_ips, Some(&stats_24h), Some(&stats_7d));
    LandscapeApiResp::success(response)
}

#[utoipa::path(
    get,
    path = "/lan_devices",
    tag = "LAN Devices",
    operation_id = "get_lan_devices",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<LanDeviceView>>))
)]
async fn get_lan_devices(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<LanDeviceView>> {
    let snapshot = state.lan_device_directory.snapshot();
    let now = get_f64_timestamp();
    let mut views: Vec<LanDeviceView> =
        snapshot.entries.values().map(|entry| to_view(entry, now)).collect();
    views.sort_by_key(sort_key);
    LandscapeApiResp::success(views)
}

impl From<DeviceGuardError> for LandscapeApiError {
    fn from(error: DeviceGuardError) -> Self {
        match error {
            DeviceGuardError::NotFound(message) => Self::DeviceGuardNotFound(message),
            DeviceGuardError::Conflict(message) => Self::DeviceGuardConflict(message),
            DeviceGuardError::Apply(message) => Self::DeviceGuardApply(message),
        }
    }
}

#[utoipa::path(
    get,
    path = "/lan_devices/guard",
    tag = "LAN Devices",
    operation_id = "get_device_guard",
    responses((status = 200, description = "Success", body = CommonApiResp<DeviceGuardStateView>))
)]
async fn get_device_guard(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<DeviceGuardStateView> {
    LandscapeApiResp::success(state.device_guard.state().await)
}

#[utoipa::path(
    get,
    path = "/lan_devices/guard/audit",
    tag = "LAN Devices",
    operation_id = "get_device_guard_audit",
    params(("limit" = Option<usize>, Query, description = "最近 N 条，1-200")),
    responses((status = 200, description = "Success", body = CommonApiResp<DeviceGuardAuditResponse>))
)]
async fn get_device_guard_audit(
    State(state): State<LandscapeApp>,
    ApiQuery(query): ApiQuery<DeviceGuardAuditQuery>,
) -> LandscapeApiResult<DeviceGuardAuditResponse> {
    let limit = query.limit.unwrap_or(50);
    LandscapeApiResp::success(state.device_guard.audit(limit).await)
}

#[utoipa::path(
    post,
    path = "/lan_devices/{entry_id}/guard",
    tag = "LAN Devices",
    operation_id = "update_device_guard",
    params(("entry_id" = Uuid, Path, description = "设备 entry_id")),
    request_body = DeviceGuardActionRequest,
    responses(
        (status = 200, description = "Success；恢复联网返回 null", body = CommonApiResp<Option<DeviceGuardControl>>),
        (status = 404, description = "设备或策略不存在"),
        (status = 409, description = "暂停缺时长、时间表缺计划或计划非法"),
        (status = 500, description = "规则保存后 nft 下发失败")
    )
)]
async fn update_device_guard(
    State(state): State<LandscapeApp>,
    ApiPath(entry_id): ApiPath<Uuid>,
    axum::Json(request): axum::Json<DeviceGuardActionRequest>,
) -> LandscapeApiResult<Option<DeviceGuardControl>> {
    let control = state
        .device_guard
        .apply_action(
            entry_id,
            request.action,
            request.duration,
            request.schedule,
            request.quota,
            request.note,
        )
        .await?;
    LandscapeApiResp::success(control)
}

#[cfg(test)]
mod tests {
    use std::net::Ipv6Addr;

    use landscape_common::event::hub::{
        IPv6AssignEvent, IPv6AssignInfo, IPv6AssignSource, Ipv6AssignAddress,
    };
    use landscape_core::lan_device::{DirectorySeedDevice, LanDeviceDirectory};

    use super::*;

    fn mac(n: u8) -> MacAddr {
        MacAddr::from([0, 0, 0, 0, 0, n])
    }

    fn ipv6(s: &str) -> Ipv6Addr {
        s.parse().unwrap()
    }

    #[test]
    fn view_maps_entry_fields() {
        let directory = LanDeviceDirectory::new_seeded_for_test(vec![DirectorySeedDevice {
            mac: mac(9),
            hostname: Some("nas.lan".to_string()),
            ipv4: Some("10.0.0.9".parse().unwrap()),
            ipv6: Some(ipv6("fd00::9")),
        }]);
        // A SLAAC observation whose interface id matches the enrolled suffix
        // upgrades to `static`; a foreign address stays `slaac`; a
        // link-local address is classified by scope regardless of source.
        directory.apply_ipv6_event_for_test(IPv6AssignEvent::Allocated(IPv6AssignInfo {
            iface_name: "lan0".to_string(),
            mac: mac(9),
            ips: vec![
                Ipv6AssignAddress {
                    ip: ipv6("fd00::9"),
                    source: IPv6AssignSource::Slaac,
                },
                Ipv6AssignAddress {
                    ip: ipv6("fd00::1234"),
                    source: IPv6AssignSource::Slaac,
                },
                Ipv6AssignAddress {
                    ip: ipv6("fe80::1234"),
                    source: IPv6AssignSource::Slaac,
                },
            ],
            device_id: None,
        }));

        let entry = directory.entry_by_mac(&mac(9)).expect("seeded entry");
        let view = to_view(&entry, entry.last_active);

        assert_eq!(view.mac, Some(mac(9)));
        assert_eq!(view.display_name.as_deref(), Some("seed"));
        assert_eq!(view.hostname.as_deref(), Some("nas.lan"));
        assert_eq!(view.ipv4.as_ref().map(|v| v.source), Some(LanDeviceIpv4Source::Static));
        assert_eq!(view.ipv4.as_ref().map(|v| v.ip.to_string()), Some("10.0.0.9".to_string()));

        let ips: Vec<String> = view.ipv6_addrs.iter().map(|v| v.ip.to_string()).collect();
        assert_eq!(
            ips,
            vec!["fd00::9".to_string(), "fd00::1234".to_string(), "fe80::1234".to_string()],
            "sorted by address"
        );
        assert_eq!(view.ipv6_addrs[0].source, LanDeviceIpv6Source::Static);
        assert_eq!(view.ipv6_addrs[1].source, LanDeviceIpv6Source::Slaac);
        assert_eq!(view.ipv6_addrs[2].source, LanDeviceIpv6Source::LinkLocal);

        assert_eq!(view.iface_name.as_deref(), Some("lan0"));
        assert!(view.online, "fresh observation (now == last_active) reads online");
        assert_eq!(view.arp_presence.len(), 24);
        assert!(view.arp_presence.iter().all(|seen| !seen), "no ARP observation yet");
        assert_eq!(view.arp_last_seen, None);
        assert_eq!(view.dhcp_lease, None);
    }

    #[test]
    fn traffic_merges_current_addresses_and_keeps_missing_as_none() {
        let mut stats = HashMap::new();
        stats.insert(
            "10.0.0.9".to_string(),
            LanDeviceTrafficStat {
                ingress_bytes: 100,
                egress_bytes: 10,
                ingress_packets: 5,
                egress_packets: 2,
                connect_count: 3,
            },
        );
        stats.insert(
            "fd00::9".to_string(),
            LanDeviceTrafficStat {
                ingress_bytes: 200,
                egress_bytes: 20,
                ingress_packets: 7,
                egress_packets: 4,
                connect_count: 2,
            },
        );

        let merged = merge_entry_traffic(&["10.0.0.9".to_string(), "fd00::9".to_string()], &stats)
            .expect("both current addresses have history");
        assert_eq!(merged.ingress_bytes, 300);
        assert_eq!(merged.egress_bytes, 30);
        assert_eq!(merged.ingress_packets, 12);
        assert_eq!(merged.egress_packets, 6);
        assert_eq!(merged.connect_count, 5);

        assert!(
            merge_entry_traffic(&["10.0.0.10".to_string()], &stats).is_none(),
            "missing history must stay null, not become zero"
        );
        assert_eq!(canonical_ip("::ffff:10.0.0.9".parse().unwrap()), "10.0.0.9");
    }

    #[test]
    fn device_routes_include_traffic_endpoint() {
        let (_, api) = get_lan_device_paths().split_for_parts();
        assert!(
            api.paths.paths.contains_key("/lan_devices/traffic"),
            "traffic route missing from OpenAPI: {:?}",
            api.paths.paths.keys().collect::<Vec<_>>()
        );

        let full = crate::openapi::build_full_openapi_spec();
        let paths: Vec<&String> =
            full.paths.paths.keys().filter(|path| path.contains("lan_devices")).collect();
        assert!(
            paths.iter().any(|path| path.contains("/traffic")),
            "traffic route missing from full OpenAPI: {paths:?}"
        );
    }
}
