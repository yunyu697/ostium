//! 可观测性导出：配置、状态、路由与后台任务装配。
//!
//! 三条通路（SNMP 只读 / 远程 syslog / NetFlow v5）共用一份
//! `LAND_HOME_PATH/observability.json`，默认全关。配置里的凭据只进不可出：
//! GET 只回「是否已配置」，PUT 收到空串表示「保持原值」——这样界面不需要
//! 把 community / v3 口令回填进表单，也就不会把它们写进浏览器缓存或日志。

pub mod flow;
pub mod snmp;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use landscape::metric::MetricService;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::observability::syslog::SyslogRuntimeStatus;
use landscape_common::observability::{
    self, FlowExportConfig, ObservabilityConfig, ProbeOutcome, SnmpAuthProtocol, SnmpConfig,
    SnmpPrivProtocol, SyslogConfig, SyslogLevel, SyslogTransport,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

// ---------------------------------------------------------------- 对外视图

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SnmpView {
    pub enabled: bool,
    pub port: u16,
    pub v2c_enabled: bool,
    /// 只表示「有没有配」，不回传 community 本身。
    pub community_configured: bool,
    pub v3_enabled: bool,
    pub v3_username: String,
    pub v3_engine_id: String,
    pub v3_engine_boots: u32,
    pub v3_auth_protocol: SnmpAuthProtocol,
    pub auth_secret_configured: bool,
    pub v3_priv_protocol: SnmpPrivProtocol,
    pub priv_secret_configured: bool,
    pub allowed_sources: Vec<String>,
    pub sys_contact: String,
    pub sys_location: String,
    pub runtime: snmp::SnmpRuntimeStatus,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SyslogView {
    pub enabled: bool,
    pub target: String,
    pub port: u16,
    pub transport: SyslogTransport,
    pub facility: u8,
    pub min_level: SyslogLevel,
    pub runtime: SyslogRuntimeStatus,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FlowView {
    pub enabled: bool,
    pub collector: String,
    pub port: u16,
    pub interval_secs: u64,
    pub engine_id: u8,
    pub runtime: flow::FlowExportStatus,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ObservabilitySnapshot {
    pub snmp: SnmpView,
    pub syslog: SyslogView,
    pub flow: FlowView,
    pub config_path: String,
    /// 配置文件解析失败时的原因；正常为 null。
    pub config_load_error: Option<String>,
}

fn snapshot(config: &ObservabilityConfig, load_error: &Option<String>) -> ObservabilitySnapshot {
    ObservabilitySnapshot {
        snmp: SnmpView {
            enabled: config.snmp.enabled,
            port: config.snmp.port,
            v2c_enabled: config.snmp.v2c_enabled,
            community_configured: !config.snmp.community.is_empty(),
            v3_enabled: config.snmp.v3_enabled,
            v3_username: config.snmp.v3_username.clone(),
            v3_engine_id: config.snmp.v3_engine_id.clone(),
            v3_engine_boots: config.snmp.v3_engine_boots,
            v3_auth_protocol: config.snmp.v3_auth_protocol,
            auth_secret_configured: !config.snmp.v3_auth_secret.is_empty(),
            v3_priv_protocol: config.snmp.v3_priv_protocol,
            priv_secret_configured: !config.snmp.v3_priv_secret.is_empty(),
            allowed_sources: config.snmp.allowed_sources.clone(),
            sys_contact: config.snmp.sys_contact.clone(),
            sys_location: config.snmp.sys_location.clone(),
            runtime: snmp::runtime_status(&config.snmp),
        },
        syslog: SyslogView {
            enabled: config.syslog.enabled,
            target: config.syslog.target.clone(),
            port: config.syslog.port,
            transport: config.syslog.transport,
            facility: config.syslog.facility,
            min_level: config.syslog.min_level,
            runtime: landscape_common::observability::syslog::status(&config.syslog),
        },
        flow: FlowView {
            enabled: config.flow.enabled,
            collector: config.flow.collector.clone(),
            port: config.flow.port,
            interval_secs: config.flow.interval_secs,
            engine_id: config.flow.engine_id,
            runtime: flow::status(&config.flow),
        },
        config_path: observability::config_path().display().to_string(),
        config_load_error: load_error.clone(),
    }
}

// ---------------------------------------------------------------- 入参

/// PUT 的请求体：与配置同形，但三个口令字段空串表示「保留原值」。
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ObservabilityUpdate {
    pub snmp: SnmpConfig,
    pub syslog: SyslogConfig,
    pub flow: FlowExportConfig,
}

fn merge_secrets(
    mut incoming: ObservabilityConfig,
    current: &ObservabilityConfig,
) -> ObservabilityConfig {
    if incoming.snmp.community.trim().is_empty() {
        incoming.snmp.community = current.snmp.community.clone();
    }
    if incoming.snmp.v3_auth_secret.trim().is_empty() {
        incoming.snmp.v3_auth_secret = current.snmp.v3_auth_secret.clone();
    }
    if incoming.snmp.v3_priv_secret.trim().is_empty() {
        incoming.snmp.v3_priv_secret = current.snmp.v3_priv_secret.clone();
    }
    incoming
}

/// 首次开启 v3 时补 engineID，boots 至少为 1（RFC 3414 要求引擎启动计数从 1 起）。
fn ensure_engine(config: &mut ObservabilityConfig) {
    if !config.snmp.v3_enabled {
        return;
    }
    if config.snmp.v3_engine_id.trim().is_empty() {
        config.snmp.v3_engine_id = snmp::generate_engine_id();
    }
    if config.snmp.v3_engine_boots == 0 {
        config.snmp.v3_engine_boots = 1;
    }
}

// ---------------------------------------------------------------- 路由

#[utoipa::path(
    get,
    path = "/observability",
    tag = "System Config",
    operation_id = "get_observability",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<ObservabilitySnapshot>)))
)]
pub async fn get_observability() -> LandscapeApiResult<ObservabilitySnapshot> {
    let config = observability::current();
    let (_, load_error) = observability::load_from_disk();
    LandscapeApiResp::success(snapshot(&config, &load_error))
}

#[utoipa::path(
    put,
    path = "/observability",
    tag = "System Config",
    operation_id = "save_observability",
    request_body = ObservabilityUpdate,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<ObservabilitySnapshot>)))
)]
pub async fn save_observability(
    Json(input): Json<ObservabilityUpdate>,
) -> LandscapeApiResult<ObservabilitySnapshot> {
    let current = observability::current();
    let merged = ObservabilityConfig {
        snmp: input.snmp,
        syslog: input.syslog,
        flow: input.flow,
    };
    let mut config = merge_secrets(merged, &current).normalized();
    if config.snmp.v3_enabled && config.snmp.v3_engine_id.is_empty() {
        config.snmp.v3_engine_id = current.snmp.v3_engine_id.clone();
    }
    ensure_engine(&mut config);
    config.validate().map_err(LandscapeApiError::Observability)?;
    observability::save_to_disk(&config).await.map_err(LandscapeApiError::ObservabilityApply)?;
    observability::apply(config.clone());
    LandscapeApiResp::success(snapshot(&config, &None))
}

#[utoipa::path(
    post,
    path = "/observability/reload",
    tag = "System Config",
    operation_id = "reload_observability",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<ObservabilitySnapshot>)))
)]
pub async fn reload_observability(
    State(_app): State<LandscapeApp>,
) -> LandscapeApiResult<ObservabilitySnapshot> {
    let (config, load_error) = observability::load_from_disk();
    observability::apply(config.clone());
    LandscapeApiResp::success(snapshot(&config, &load_error))
}

/// 目标测试的请求体：三段都可缺，缺的那段就沿用当前生效配置。
/// PUT 那条用的是严格的 `ObservabilityUpdate`（缺段即 400），这里刻意宽松——
/// 测试一个 syslog 目标不该被逼着把 snmp / flow 也抄一遍。
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ProbeUpdate {
    snmp: Option<SnmpConfig>,
    syslog: Option<SyslogConfig>,
    flow: Option<FlowExportConfig>,
}

/// 空 body（含只有空白的 body）返回 `Ok(None)`，表示「用当前生效配置」；
/// 非空则按 JSON 解析，解析失败给可读错误而不是让 axum 抛裸 400。
fn parse_probe_body(body: &[u8]) -> Result<Option<ProbeUpdate>, String> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    serde_json::from_slice(body).map(Some).map_err(|err| format!("请求体不是合法 JSON：{err}"))
}

/// 目标测试的统一入口：带上「编辑中但还没保存」的配置就先试它，没带就试
/// 已生效的配置。返回体永远是 200 + 三档结论，因为「连不上」是测试结果，
/// 不是请求失败——用 5xx 表达会让前端只能弹一个红框，丢掉可读原因。
///
/// 空 body 必须按「没带配置」处理：`Option<Json<_>>` 在带了
/// `Content-Type: application/json` 却空 body 时会直接 400，拒掉最自然的
/// `curl -X POST -H 'Content-Type: application/json' …`，与上面的契约相反。
/// 所以这里取原始字节自己判空，只有「非空且不是合法 JSON」才 400。
async fn run_probe(kind: &'static str, body: Bytes) -> LandscapeApiResult<ProbeOutcome> {
    let current = observability::current();
    let candidate = match parse_probe_body(&body).map_err(LandscapeApiError::Observability)? {
        Some(input) => {
            let mut candidate = (*current).clone();
            if let Some(snmp) = input.snmp {
                candidate.snmp = snmp;
            }
            if let Some(syslog) = input.syslog {
                candidate.syslog = syslog;
            }
            if let Some(flow) = input.flow {
                candidate.flow = flow;
            }
            merge_secrets(candidate, &current).normalized()
        }
        None => (*current).clone(),
    };
    let outcome = match kind {
        "snmp" => snmp::probe(&candidate.snmp).await,
        "syslog" => landscape_common::observability::syslog::probe(&candidate.syslog).await,
        _ => flow::probe(&candidate.flow).await,
    };
    LandscapeApiResp::success(outcome)
}

#[utoipa::path(
    post,
    path = "/observability/test/snmp",
    tag = "System Config",
    operation_id = "test_observability_snmp",
    request_body = inline(ProbeUpdate),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<ProbeOutcome>)))
)]
pub async fn test_snmp(body: Bytes) -> LandscapeApiResult<ProbeOutcome> {
    run_probe("snmp", body).await
}

#[utoipa::path(
    post,
    path = "/observability/test/syslog",
    tag = "System Config",
    operation_id = "test_observability_syslog",
    request_body = inline(ProbeUpdate),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<ProbeOutcome>)))
)]
pub async fn test_syslog(body: Bytes) -> LandscapeApiResult<ProbeOutcome> {
    run_probe("syslog", body).await
}

#[utoipa::path(
    post,
    path = "/observability/test/flow",
    tag = "System Config",
    operation_id = "test_observability_flow",
    request_body = inline(ProbeUpdate),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<ProbeOutcome>)))
)]
pub async fn test_flow(body: Bytes) -> LandscapeApiResult<ProbeOutcome> {
    run_probe("flow", body).await
}

pub fn get_observability_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_observability))
        .routes(routes!(save_observability))
        .routes(routes!(reload_observability))
        .routes(routes!(test_snmp))
        .routes(routes!(test_syslog))
        .routes(routes!(test_flow))
}

// ---------------------------------------------------------------- 后台任务

/// 在 bootstrap 里调用一次：起远程 syslog 转发器、SNMP agent、NetFlow 导出器。
pub fn spawn_tasks(metric_service: MetricService) {
    landscape_common::observability::syslog::spawn_forwarder();
    // v3 引擎启动计数：每次进程启动 +1，供对端识别「引擎重启过」。
    tokio::spawn(async {
        let mut config = (*observability::current()).clone();
        if config.snmp.v3_enabled {
            config.snmp.v3_engine_boots = config.snmp.v3_engine_boots.saturating_add(1);
            if let Err(error) = observability::save_to_disk(&config).await {
                tracing::warn!(%error, "观测配置写回 engineBoots 失败");
            } else {
                observability::apply(config);
            }
        }
    });
    tokio::spawn(snmp::run_agent());
    tokio::spawn(flow::run_exporter(metric_service));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_probe_body_means_use_current_config() {
        assert!(parse_probe_body(b"").unwrap().is_none());
        assert!(parse_probe_body(b"  \r\n\t").unwrap().is_none());
    }

    #[test]
    fn probe_body_is_parsed_when_present() {
        let parsed = parse_probe_body(br#"{"syslog":{"target":"10.0.0.9","port":514}}"#)
            .unwrap()
            .expect("非空 body 应被解析");
        let syslog = parsed.syslog.expect("只给 syslog 也要能解析");
        assert_eq!(syslog.target, "10.0.0.9");
        assert_eq!(syslog.port, 514);
        assert!(parsed.snmp.is_none() && parsed.flow.is_none(), "没给的分区必须留空，交给当前配置");
    }

    #[test]
    fn broken_probe_body_is_readable_error() {
        let err = parse_probe_body(b"{oops").unwrap_err();
        assert!(err.contains("请求体不是合法 JSON"), "错误要可读：{err}");
    }

    fn base() -> ObservabilityConfig {
        let mut config = ObservabilityConfig::default();
        config.snmp.enabled = true;
        config.snmp.v2c_enabled = true;
        config.snmp.community = "router-community".into();
        config.snmp.allowed_sources = vec!["10.0.0.0/24".into()];
        config.snmp.v3_enabled = true;
        config.snmp.v3_username = "monitor".into();
        config.snmp.v3_auth_protocol = SnmpAuthProtocol::Sha256;
        config.snmp.v3_auth_secret = "authsecret".into();
        config
    }

    #[test]
    fn empty_secret_keeps_previous_value() {
        let current = base();
        let mut incoming = current.clone();
        incoming.snmp.community = "   ".into();
        incoming.snmp.v3_auth_secret = String::new();
        let merged = merge_secrets(incoming, &current);
        assert_eq!(merged.snmp.community, "router-community");
        assert_eq!(merged.snmp.v3_auth_secret, "authsecret");
    }

    #[test]
    fn non_empty_secret_overrides() {
        let current = base();
        let mut incoming = current.clone();
        incoming.snmp.community = "new-community".into();
        let merged = merge_secrets(incoming, &current);
        assert_eq!(merged.snmp.community, "new-community");
    }

    #[test]
    fn engine_id_generated_once_when_v3_enabled() {
        let mut config = base();
        assert!(config.snmp.v3_engine_id.is_empty());
        ensure_engine(&mut config);
        let generated = config.snmp.v3_engine_id.clone();
        assert_eq!(generated.len(), 20);
        assert_eq!(config.snmp.v3_engine_boots, 1);
        ensure_engine(&mut config);
        assert_eq!(config.snmp.v3_engine_id, generated, "已生成的 engineID 不能变");
    }

    #[test]
    fn engine_boots_not_set_when_v3_disabled() {
        let mut config = ObservabilityConfig::default();
        ensure_engine(&mut config);
        assert!(config.snmp.v3_engine_id.is_empty());
        assert_eq!(config.snmp.v3_engine_boots, 0);
    }

    #[test]
    fn snapshot_never_leaks_secrets() {
        let config = base();
        let view = snapshot(&config, &None);
        assert!(view.snmp.community_configured);
        assert!(view.snmp.auth_secret_configured);
        assert!(!view.snmp.priv_secret_configured);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("router-community"), "社区名不能出现在响应里");
        assert!(!json.contains("authsecret"), "认证口令不能出现在响应里");
    }
}
