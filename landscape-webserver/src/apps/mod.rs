//! 应用管理接口：`/api/v1/apps/{kind}/...`
//!
//! 三个应用共用同一套接口形状，区别只在 profile 的结构与编译产物：
//! - mihomo / sing-box：输出 config.yaml / config.json；
//! - Tailscale：输出要执行的命令序列（计划），没有配置文件；
//! - ZeroTier：同样只输出命令序列，网络列表与端口来自 profile。
//!
//! 所有接口都不碰系统网络，只做「保存选择 → 编译 → 回传结果与覆写清单」。

pub mod connection;
pub mod impact;
pub mod insight;
pub mod kernel;
pub mod readouts;
pub mod runtime;
pub mod tun_link;
pub mod wiring;

use std::path::PathBuf;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::extract::{DefaultBodyLimit, Path};
use axum::http::StatusCode;
use landscape_apps::model::MihomoProfile;
use landscape_apps::spec as app_spec;
use landscape_apps::{AppId, TailscaleProfile, ZerotierProfile, presets};
use landscape_common::args::LAND_HOME_PATH;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiPath, ApiQuery};

type ApiResult = Result<Json<serde_json::Value>, (StatusCode, String)>;

/// 上传内核包的体积上限。mihomo 的 gz 约 22MB，给到 64MB 留足余量。
const KERNEL_UPLOAD_LIMIT: usize = 64 * 1024 * 1024;

pub fn get_apps_paths() -> OpenApiRouter<LandscapeApp> {
    // 能力清单自检：端口/网卡/子网撞车本应在编译期拦住，漏到运行期也必须在
    // 日志里喊一声，而不是等 220 上出现「面板说 9095、内核听 9096」再回头查。
    for issue in landscape_apps::manifest::validate() {
        tracing::error!(code = issue.code, app = issue.app_id, "能力清单不自洽：{}", issue.detail);
    }
    // 传内核包是 20MB 级的原始 body，单独放宽这一个路由的限制，别动全局。
    let kernel_upload = OpenApiRouter::new()
        .routes(routes!(app_kernel_upload))
        .layer(DefaultBodyLimit::max(KERNEL_UPLOAD_LIMIT));

    OpenApiRouter::new()
        .routes(routes!(list_apps))
        .routes(routes!(list_app_manifests))
        .routes(routes!(get_app_catalog))
        .routes(routes!(get_app_profile))
        .routes(routes!(save_app_profile))
        .routes(routes!(preview_app_profile))
        .routes(routes!(app_config))
        .routes(routes!(create_import))
        .routes(routes!(import_origin))
        .routes(routes!(app_status))
        .routes(routes!(app_login))
        .routes(routes!(switch_tailnet))
        .routes(routes!(app_install))
        .routes(routes!(app_start))
        .routes(routes!(app_stop))
        .routes(routes!(app_disable))
        .routes(routes!(app_impact))
        .routes(routes!(app_connection))
        .routes(routes!(app_logs))
        .routes(routes!(app_probes))
        .routes(routes!(app_enable))
        .routes(routes!(app_reenable))
        .routes(routes!(app_uninstall))
        .routes(routes!(app_insight))
        .routes(routes!(app_insight_speedtest))
        .routes(routes!(app_rule_sets_refresh))
        .routes(routes!(app_tun_link))
        .routes(routes!(app_kernel))
        .routes(routes!(app_update))
        .routes(routes!(app_update_apply))
        .routes(routes!(app_kernel_upgrade))
        .routes(routes!(app_kernel_version))
        .routes(routes!(app_kernel_upgrade_status))
        .routes(routes!(app_kernel_reconcile))
        .routes(routes!(app_kernel_rollback))
        .merge(readouts::get_apps_readouts_paths())
        .merge(kernel_upload)
}

fn app_dir(kind: &str) -> PathBuf {
    LAND_HOME_PATH.join("apps").join(kind)
}

fn profile_file(kind: &str) -> PathBuf {
    app_dir(kind).join("profile.json")
}

/// 读取落盘的 profile。刷新接口在没有请求体时回落到这里，兼容旧 curl 调用。
fn load_saved_profile(id: AppId) -> Result<MihomoProfile, (StatusCode, String)> {
    let raw = std::fs::read_to_string(profile_file(id.key()))
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("读取 sing-box 配置失败：{e}")))?;
    serde_json::from_str(&raw).map_err(|e| bad_req(e.to_string()))
}

/// 启用标记落在这个文件里。不放进 profile.json：配置是用户的内容，
/// 启用与否是系统状态，卸载和停用对两者的处理方式不一样。
fn state_file(kind: &str) -> PathBuf {
    app_dir(kind).join("state.json")
}

/// 是否启用。没有 state.json 时按「配过就算启用」判断：
/// 老数据有 profile 的照旧出现在侧边栏，从没碰过的应用不要凭空多出一行。
fn is_enabled(kind: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(state_file(kind)) else {
        return profile_file(kind).exists();
    };
    serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| v.get("enabled").and_then(|x| x.as_bool()))
        .unwrap_or(true)
}

/// 写启用标记。返回 false 表示没写下去，调用方据此决定要不要提示。
fn set_enabled(kind: &str, enabled: bool) -> bool {
    let dir = app_dir(kind);
    if std::fs::create_dir_all(&dir).is_err() {
        tracing::warn!("建不了应用目录，启用标记没写下去：{}", dir.display());
        return false;
    }
    let body = serde_json::json!({ "enabled": enabled });
    match std::fs::write(state_file(kind), body.to_string()) {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("启用标记写失败：{e}");
            false
        }
    }
}

/// 读应用 profile 里的 TUN 开关。读不到（没有该应用、没有字段、解析失败）返回 `None`，
/// 不替它猜「没开」——「读不到」和「明确关着」是两回事，只有后者才算设计。
///
/// 这是全仓唯一读 TUN 开关的实现：mihomo、sing-box 的 profile 都有这个字段，
/// 谁再各处读一遍必然走样（26.8.7 就是因为只认 mihomo，把 sing-box 的关闭态当成网卡丢失）。
pub(crate) fn tun_flag(id: AppId) -> Option<bool> {
    let text = std::fs::read_to_string(profile_file(id.key())).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("tun_enabled").and_then(serde_json::Value::as_bool)
}

/// 需要布尔答案的调用点：读不到按「没开」处理，不给 TUN 注册链路。
fn tun_enabled(id: AppId) -> bool {
    tun_flag(id).unwrap_or(false)
}

/// 原件目录：每份导入配置的原样留档，只读，用来回看与重新覆写。
fn origins_dir(kind: &str) -> PathBuf {
    app_dir(kind).join("origins")
}

fn origin_file(kind: &str, id: &str) -> PathBuf {
    origins_dir(kind).join(format!("{}.yaml", safe_id(id)))
}

/// 配置 id 会来自界面，落成文件名前先收紧到字母数字与短横线。
fn safe_id(id: &str) -> String {
    let cleaned: String =
        id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    if cleaned.is_empty() { "cfg".to_string() } else { cleaned }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 老数据迁移：`schema == 0` 的条目还是原件，补一次覆写并留档原件。
/// 幂等，只在真的改了东西时返回 true。
fn migrate_imports(id: AppId, profile: &mut MihomoProfile) -> bool {
    if id != AppId::Mihomo {
        return false;
    }
    let mut changed = false;
    for c in profile.imports.iter_mut() {
        if c.schema != 0 || c.raw.trim().is_empty() {
            continue;
        }
        let out = landscape_apps::import::normalize_mihomo(&c.raw);
        if c.id.is_empty() {
            c.id = format!("cfg-{}-legacy", now_secs());
        }
        if let Err(e) = std::fs::create_dir_all(origins_dir(id.key())) {
            tracing::warn!("建不了原件目录：{e}");
            continue;
        }
        if let Err(e) = std::fs::write(origin_file(id.key(), &c.id), &c.raw) {
            tracing::warn!("原件没写下去：{e}");
            continue;
        }
        c.raw = out.effective;
        c.schema = out.schema;
        c.overwrite_count = out.overrides.len() as u32;
        changed = true;
    }
    changed
}

fn io_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn bad_req(msg: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, msg.into())
}

/// 内核作业占着应用时，生命周期动作必须先让路。否则 start 会在 quiescing
/// 期间把引用恢复回去，stop/uninstall 会把正在替换的进程停掉，核对阶段就会
/// 看到一半状态。终态 done/failed 不拦，用户仍可正常启停。
fn ensure_lifecycle_allowed(id: AppId) -> Result<(), (StatusCode, String)> {
    let Some((job_kind, stage)) = kernel::maintenance_block(id) else {
        return Ok(());
    };
    let kind = if job_kind.is_empty() { "内核" } else { job_kind.as_str() };
    Err((
        StatusCode::CONFLICT,
        format!("E_APP_MAINTENANCE: {kind} 作业停在 {stage}，请先完成核对或等待作业结束"),
    ))
}

fn resolve(kind: &str) -> Result<AppId, (StatusCode, String)> {
    AppId::from_key(kind).ok_or_else(|| bad_req(format!("未知的应用：{kind}")))
}

/// 卡片上的七条应用，不只是 `AppId` 闭集那四条。
///
/// `/apps/manage` 的 7 张卡里有 3 张（AdGuard Home / Mosquitto / Docker）在 platform
/// 域维护，`resolve()` 会把它们一律 400 ——界面 catch 成「读不到 / —」，于是这 3 张
/// 卡永远给不出接线与影响面。读不到不是「没有」：这里只做存在性判定，
/// 具体读数由各自的事实源给（`connection` 看 `ss`，`impact` 看静态 NAT 与 FLOW）。
pub(crate) fn resolve_any(kind: &str) -> Result<(), (StatusCode, String)> {
    if AppId::from_key(kind).is_some() || matches!(kind, "adguard" | "mosquitto" | "docker") {
        Ok(())
    } else {
        Err(bad_req(format!("未知的应用：{kind}")))
    }
}

/// 「这个应用是不是代理形态」不再按 id 写死：清单的 `provides_egress` 就是判据。
/// 过去这里是 `matches!(id, Mihomo | SingBox)`，和清单各存一份，接第四个应用时
/// 一定会漏改其中一处。
fn is_proxy_app(id: AppId) -> bool {
    landscape_apps::manifest::manifest(id).provides_egress
}

/// 三个应用的总览：状态由 profile 是否存在 + 是否具备最小条件推导。
#[utoipa::path(
    get,
    path = "/",
    tag = "Apps",
    operation_id = "list_apps",
    responses((status = 200, description = "Success"))
)]
async fn list_apps() -> ApiResult {
    let mut items = vec![];
    for id in [AppId::Mihomo, AppId::SingBox, AppId::Tailscale, AppId::Zerotier] {
        let s = app_spec::spec(id);
        let path = profile_file(id.key());
        let configured = path.exists();
        let ready = if configured {
            let raw = std::fs::read_to_string(&path).unwrap_or_default();
            match id {
                AppId::Tailscale => serde_json::from_str::<TailscaleProfile>(&raw)
                    .map(|p| p.auth_key.as_ref().map(|k| !k.trim().is_empty()).unwrap_or(false))
                    .unwrap_or(false),
                AppId::Zerotier => {
                    let p = serde_json::from_str::<ZerotierProfile>(&raw).unwrap_or_default();
                    landscape_apps::zerotier_plan(&p).ready
                }
                _ => serde_json::from_str::<MihomoProfile>(&raw)
                    .map(|p| p.is_ready())
                    .unwrap_or(false),
            }
        } else {
            false
        };
        let st = runtime::status(id).await;
        items.push(serde_json::json!({
            "kind": id.key(),
            "name": s.name,
            "summary": s.summary,
            "configured": configured,
            "ready": ready,
            "enabled": is_enabled(id.key()),
            "installed": st["installed"],
            "running": st["active"],
            "listening": st["listening"],
            "version": st["version"],
            "resource": st["resource"],
            "minimal": s.minimal,
            "probes": s.probes,
        }));
    }
    // 帧 f-t2 的「应用」组是 mihomo / AdGuard Home / Mosquitto / Tailscale / Docker：
    // AdGuard 与 Mosquitto 在 platform 域安装维护，不在 `AppId` 闭集里，只在上面四条
    // 里转一圈的话，左栏、`/apps/manage`、搜索候选都会少这两行，拦截率与订阅数也就
    // 没有落点。这里按同一份列表合并，读数仍各走各的 stats 接口。
    items.push(crate::platform::adguard::apps_entry().await);
    items.push(crate::platform::mosquitto::apps_entry().await);
    // Docker 是帧 f-t2 应用组的第五行，同样不在 `AppId` 闭集里；容器数由 `/docker/containers`
    // 给，这里只补状态，避免同一件事两处各算一遍。
    items.push(crate::docker::apps_entry().await);
    Ok(Json(serde_json::json!({ "apps": items })))
}

/// 能力清单（Phase 6）：每个闭集应用承诺的资源与自检结果。
///
/// `ok=false` 表示清单本身撞车（端口/网卡/子网重复），属于编译期该拦住、
/// 运行期必须能看见的缺陷。这里只读，不做修饰——宁可面板上红，也不让
/// “端口被抄错”变成 220 上一个只有日志才看得见的现象。
#[utoipa::path(
    get,
    path = "/manifests",
    tag = "Apps",
    operation_id = "list_app_manifests",
    responses((status = 200, description = "Success"))
)]
async fn list_app_manifests() -> ApiResult {
    let items: Vec<serde_json::Value> = landscape_apps::manifest::all()
        .iter()
        .filter_map(|m| serde_json::to_value(m).ok())
        .collect();
    let issues = landscape_apps::manifest::validate();
    Ok(Json(serde_json::json!({
        "ok": issues.is_empty(),
        "issues": issues,
        "items": items,
    })))
}

/// 单个应用的规格与可选内容：场景、规则集、修复项都在这里下发。
#[utoipa::path(
    get,
    path = "/{kind}/catalog",
    tag = "Apps",
    operation_id = "get_app_catalog",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn get_app_catalog(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    let s = app_spec::spec(id);
    let (rule_sets, fixes) = if is_proxy_app(id) {
        let rs: Vec<_> = presets::rule_sets()
            .into_iter()
            .map(|d| {
                serde_json::json!({
                    "id": d.id,
                    "name": d.name_zh,
                    "note": d.note_zh,
                    "default_target": d.default_target,
                })
            })
            .collect();
        let fx: Vec<_> = presets::fixes()
            .into_iter()
            .map(|f| serde_json::json!({"id": f.id, "name": f.name_zh, "symptom": f.symptom_zh}))
            .collect();
        (rs, fx)
    } else {
        (vec![], vec![])
    };
    Ok(Json(serde_json::json!({
        "kind": id.key(),
        "spec": s,
        "rule_sets": rule_sets,
        "fixes": fixes,
        "config_path": match landscape_apps::manifest::manifest(id).config_file {
            Some(f) => serde_json::json!(app_dir(kind.as_str()).join(f)),
            None => serde_json::Value::Null,
        },
    })))
}

#[utoipa::path(
    get,
    path = "/{kind}/profile",
    tag = "Apps",
    operation_id = "get_app_profile",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn get_app_profile(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    let raw = std::fs::read_to_string(profile_file(id.key())).ok();
    let (profile, ready) = match id {
        AppId::Tailscale => match raw.as_deref().map(serde_json::from_str::<TailscaleProfile>) {
            Some(Ok(p)) => {
                let ready = p.auth_key.as_ref().map(|k| !k.trim().is_empty()).unwrap_or(false);
                (serde_json::to_value(p).map_err(io_err)?, ready)
            }
            _ => (serde_json::to_value(TailscaleProfile::default()).map_err(io_err)?, false),
        },
        AppId::Zerotier => match raw.as_deref().map(serde_json::from_str::<ZerotierProfile>) {
            Some(Ok(p)) => {
                let ready = landscape_apps::zerotier_plan(&p).ready;
                (serde_json::to_value(p).map_err(io_err)?, ready)
            }
            _ => (serde_json::to_value(ZerotierProfile::default()).map_err(io_err)?, false),
        },
        _ => match raw.as_deref().map(serde_json::from_str::<MihomoProfile>) {
            Some(Ok(mut p)) => {
                // 老库里的条目还是原件，这里补一次覆写并留档，再决定 ready
                if migrate_imports(id, &mut p)
                    && let Ok(text) = serde_json::to_string_pretty(&p)
                    && let Err(e) = std::fs::write(profile_file(id.key()), text)
                {
                    tracing::warn!("迁移后回写 profile 失败：{e}");
                }
                let ready = p.is_ready();
                (serde_json::to_value(p).map_err(io_err)?, ready)
            }
            _ => (serde_json::to_value(MihomoProfile::default()).map_err(io_err)?, false),
        },
    };
    // 规则集缓存只对 sing-box 有意义；这里按当前 profile 引用的集合做一次 stat，
    // 让抽屉打开时就能显示「几份、多久前」，而不是等用户点保存才发现缺文件。
    let rule_sets_cache = if id == AppId::SingBox {
        serde_json::from_value::<MihomoProfile>(profile.clone()).ok().map(|p| {
            let out = landscape_apps::compile_singbox(&p);
            serde_json::json!(singbox_rule_set_cache(&app_dir(id.key()), &out.rule_sets))
        })
    } else {
        None
    };
    let mut resp = serde_json::json!({ "kind": id.key(), "profile": profile, "ready": ready });
    if let Some(cache) = rule_sets_cache {
        resp["rule_sets_cache"] = cache;
    }
    Ok(Json(resp))
}

fn compile_proxy(id: AppId, profile: &MihomoProfile) -> serde_json::Value {
    match id {
        AppId::Mihomo => {
            let out = landscape_apps::compile_mihomo(profile);
            serde_json::json!({
                "ready": out.ready,
                "layers": out.layers,
                "overrides": out.overrides,
                "warnings": out.warnings,
                "total_rules": out.rules.len(),
                "proxy_count": out.proxy_count,
            })
        }
        _ => {
            let out = landscape_apps::compile_singbox(profile);
            serde_json::json!({
                "ready": out.ready,
                "layers": out.layers,
                "overrides": [],
                "warnings": out.warnings,
                "total_rules": out.rules.len(),
                "proxy_count": out.proxy_count,
            })
        }
    }
}

/// 配置区校验：表单要求的能力必须在清单里声明过。
///
/// 保存与预览走同一个判据，否则会出现「预览通过、保存被拒」或者反过来的两套结论。
/// 返回 422 并带上机器码，界面才能定位到具体那栏，而不是只看到一句「保存失败」。
fn check_profile_capabilities(id: AppId, p: &MihomoProfile) -> Result<(), (StatusCode, String)> {
    let wants_rules = !p.rule_sets.is_empty() || !p.fixes.is_empty();
    let issues = landscape_apps::manifest::profile_conflicts(
        landscape_apps::manifest::manifest(id),
        p.tun_enabled,
        wants_rules,
    );
    match issues.into_iter().next() {
        Some(i) => Err((StatusCode::UNPROCESSABLE_ENTITY, format!("{}: {}", i.code, i.detail))),
        None => Ok(()),
    }
}

/// 只编译不落盘，界面用来做实时预览。
#[utoipa::path(
    post,
    path = "/{kind}/preview",
    tag = "Apps",
    operation_id = "preview_app_profile",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn preview_app_profile(
    Path(kind): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult {
    let id = resolve(&kind)?;
    match id {
        AppId::Tailscale => {
            let p: TailscaleProfile =
                serde_json::from_value(body).map_err(|e| bad_req(e.to_string()))?;
            let plan = landscape_apps::tailscale_plan(&p);
            Ok(Json(serde_json::to_value(plan).map_err(io_err)?))
        }
        AppId::Zerotier => {
            let p: ZerotierProfile =
                serde_json::from_value(body).map_err(|e| bad_req(e.to_string()))?;
            let plan = landscape_apps::zerotier_plan(&p);
            Ok(Json(serde_json::to_value(plan).map_err(io_err)?))
        }
        _ => {
            let p: MihomoProfile =
                serde_json::from_value(body).map_err(|e| bad_req(e.to_string()))?;
            check_profile_capabilities(id, &p)?;
            Ok(Json(compile_proxy(id, &p)))
        }
    }
}

/// 保存选择并生成产物。返回编译结果与产物路径。
#[utoipa::path(
    put,
    path = "/{kind}/profile",
    tag = "Apps",
    operation_id = "save_app_profile",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn save_app_profile(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult {
    let id = resolve(&kind)?;
    // 控制端口变了必须重启守护进程：CLI 按 profile 里的新端口连，
    // 但老进程还在听老端口，就地 sync 只会得到一堆「连不上」。
    let old_zt_port = if id == AppId::Zerotier {
        std::fs::read_to_string(profile_file(id.key()))
            .ok()
            .and_then(|s| serde_json::from_str::<ZerotierProfile>(&s).ok())
            .map(|p| p.port())
    } else {
        None
    };
    // 改端口时先验冲突：不验就整只重启，用户只会看到服务起不来；
    // 端口没变时不验，否则会把自己正占着的端口当成冲突。
    if id == AppId::Zerotier
        && let Some(port) = body.get("primary_port").and_then(|v| v.as_u64())
    {
        let port = port as u16;
        let old_port = old_zt_port.unwrap_or_else(|| ZerotierProfile::default().port());
        if (1024..=65535).contains(&port) && port != old_port {
            runtime::zt_port_free(port).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        }
    }
    let mut out = apply_profile(id, body).await?;
    if matches!(id, AppId::Tailscale | AppId::Zerotier) {
        crate::system::management_access::refresh(&state.home_path, state.web_https_port()).await;
    }
    // 保存设置就该生效：运行中的 ZeroTier 立即按新网络列表对账，
    // 不让用户再猜「是不是要重启一次」。端口变了则整只重启。
    if id == AppId::Zerotier && runtime::status(id).await["active"].as_bool().unwrap_or(false) {
        let new_port = out["primary_port"].as_u64().map(|p| p as u16);
        let old_port = old_zt_port.unwrap_or_else(|| ZerotierProfile::default().port());
        let port_changed = new_port.is_some_and(|p| p != old_port);
        if port_changed {
            out["restart"] = match runtime::start(id).await {
                Ok(v) => serde_json::json!({ "ok": true, "status": v }),
                Err(e) => serde_json::json!({ "ok": false, "error": e }),
            };
        } else {
            out["sync"] = match runtime::zerotier_sync().await {
                Ok(v) => v,
                Err(e) => serde_json::json!({ "joined": [], "left": [], "warnings": [e] }),
            };
        }
    }
    Ok(Json(out))
}

/// 读回当前生效的配置文件全文：界面用来「保存当前运行配置」和下载。
#[utoipa::path(
    get,
    path = "/{kind}/config",
    tag = "Apps",
    operation_id = "get_app_config",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_config(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    let (file, format) = match id {
        AppId::Tailscale | AppId::Zerotier => {
            return Ok(Json(serde_json::json!({ "path": null, "content": "", "exists": false })));
        }
        AppId::Mihomo => ("config.yaml", "yaml"),
        _ => ("config.json", "json"),
    };
    let path = app_dir(id.key()).join(file);
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    Ok(Json(serde_json::json!({
        "path": path,
        "content": content,
        "exists": !content.is_empty(),
        "format": format,
    })))
}

/// 新建一份导入配置：原件落盘留档，同时把覆写跑一次，回传可以直接用的覆写件。
/// 之后切换 / 保存都直接用覆写件，不再每次重算。
#[utoipa::path(
    post,
    path = "/{kind}/imports",
    tag = "Apps",
    operation_id = "create_app_import",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn create_import(Path(kind): Path<String>, Json(body): Json<serde_json::Value>) -> ApiResult {
    let id = resolve(&kind)?;
    let raw = body.get("content").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if raw.trim().is_empty() {
        return Err(bad_req("配置内容为空"));
    }
    let name = body
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "导入的配置".to_string());
    let source = body.get("source").and_then(|v| v.as_str()).unwrap_or("upload").to_string();
    // 运行态导出的 config.yaml 本身就是成品，不再走一遍覆写
    let should_normalize =
        body.get("normalize").and_then(|v| v.as_bool()).unwrap_or(true) && id == AppId::Mihomo;

    let cfg_id = format!("cfg-{}-{:04x}", now_secs(), (raw.len() as u64 * 2654435761) % 0xffff);

    if std::fs::create_dir_all(origins_dir(id.key())).is_err() {
        return Err(io_err("建原件目录失败".to_string()));
    }
    std::fs::write(origin_file(id.key(), &cfg_id), &raw).map_err(io_err)?;

    let (effective, overrides, warnings, schema) = if should_normalize {
        let out = landscape_apps::import::normalize_mihomo(&raw);
        (
            out.effective,
            serde_json::to_value(out.overrides).map_err(io_err)?,
            serde_json::to_value(out.warnings).map_err(io_err)?,
            out.schema,
        )
    } else {
        (
            raw.clone(),
            serde_json::json!([]),
            serde_json::json!([]),
            landscape_apps::import::IMPORT_SCHEMA,
        )
    };

    Ok(Json(serde_json::json!({
        "id": cfg_id,
        "source_name": name,
        "source": source,
        "imported_at": now_secs(),
        "schema": schema,
        "origin_path": origin_file(id.key(), &cfg_id),
        "effective": effective,
        "overrides": overrides,
        "warnings": warnings,
    })))
}

/// 读回某份配置的原件：界面上看 diff、下载都走这里。
#[utoipa::path(
    get,
    path = "/{kind}/imports/{cfg_id}/origin",
    tag = "Apps",
    operation_id = "get_app_import_origin",
    params(("kind" = String, Path, description = "应用标识"), ("cfg_id" = String, Path, description = "配置标识")),
    responses((status = 200, description = "Success"))
)]
async fn import_origin(ApiPath((kind, cfg_id)): ApiPath<(String, String)>) -> ApiResult {
    let id = resolve(&kind)?;
    let path = origin_file(id.key(), &cfg_id);
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    Ok(Json(serde_json::json!({
        "id": cfg_id,
        "path": path,
        "content": content,
        "exists": !content.is_empty(),
    })))
}

/// 保存 profile 并生成产物，供保存与「一键启用」共用。
/// 配置从库里删掉后，把不再被引用的原件一并删掉；只留仍在用的那些。
/// 不可逆，所以先把删掉的文件名打一条日志，方便事后追。
fn sweep_origins(id: AppId, p: &MihomoProfile) -> Vec<std::path::PathBuf> {
    let keep: std::collections::HashSet<String> =
        p.imports.iter().map(|c| format!("{}.yaml", safe_id(&c.id))).collect();
    let dir = origins_dir(id.key());
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut removed = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if keep.contains(&name) {
            continue;
        }
        if std::fs::remove_file(entry.path()).is_ok() {
            removed.push(entry.path());
        }
    }
    if !removed.is_empty() {
        tracing::info!(?removed, "清理不再引用的原件");
    }
    removed
}

fn file_updated_at(path: &std::path::Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 当前配置引用到的规则集在磁盘上的状态。
///
/// 这里只做 `stat`，不编译、不联网；界面据此显示「几份、多久前」，
/// 缺文件时也能在点保存/刷新之前看出来。
fn singbox_rule_set_cache(
    dir: &std::path::Path,
    sets: &[(String, String)],
) -> Vec<serde_json::Value> {
    let rs_dir = dir.join("rule-sets");
    sets.iter()
        .map(|(tag, _)| {
            let path = rs_dir.join(format!("{tag}.srs"));
            match std::fs::metadata(&path) {
                Ok(m) if m.len() > 0 => serde_json::json!({
                    "tag": tag,
                    "exists": true,
                    "bytes": m.len(),
                    "updated_at": file_updated_at(&path),
                }),
                _ => serde_json::json!({
                    "tag": tag,
                    "exists": false,
                    "bytes": 0,
                    "updated_at": 0,
                }),
            }
        })
        .collect()
}

/// 把 sing-box 本次用到的远程规则集预下载到应用目录。
///
/// 内核的远程 rule-set 首下发生在路由生效之前，默认还走「默认出站」（也就是代理），
/// 节点没通就变成自举死锁；1.14 会把这轮下载失败直接当 FATAL。放到保存时由后端
/// 走直连下载，编译产物只引用本地文件，启动路径就与网络解耦了。
async fn ensure_singbox_rule_sets(
    dir: &std::path::Path,
    sets: &[(String, String)],
    force: bool,
) -> Result<Vec<(String, u64, u64)>, String> {
    if sets.is_empty() {
        return Ok(vec![]);
    }
    let rs_dir = dir.join("rule-sets");
    std::fs::create_dir_all(&rs_dir).map_err(|e| format!("创建规则集目录失败：{e}"))?;
    let mut updated = vec![];
    for (tag, url) in sets {
        let dest = rs_dir.join(format!("{tag}.srs"));
        if !force && std::fs::metadata(&dest).map(|m| m.len() > 0).unwrap_or(false) {
            continue;
        }
        let tmp = rs_dir.join(format!("{tag}.srs.tmp"));
        let tmp_s = tmp.to_string_lossy().to_string();
        let (code, _, err) = runtime::run_timeout(
            "curl",
            &["-4", "-L", "--fail", "--max-time", "90", "-sS", "-o", &tmp_s, url],
            100,
        )
        .await?;
        if code != 0 {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "下载 {tag} 失败（{url}）：{}。请检查本机到该地址的直连网络",
                err.trim()
            ));
        }
        std::fs::rename(&tmp, &dest).map_err(|e| format!("保存规则集 {tag} 失败：{e}"))?;
        let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        updated.push((tag.clone(), bytes, file_updated_at(&dest)));
    }
    Ok(updated)
}

async fn apply_profile(
    id: AppId,
    body: serde_json::Value,
) -> Result<serde_json::Value, (StatusCode, String)> {
    let dir = app_dir(id.key());
    std::fs::create_dir_all(&dir).map_err(io_err)?;

    match id {
        AppId::Tailscale => {
            let p: TailscaleProfile =
                serde_json::from_value(body).map_err(|e| bad_req(e.to_string()))?;
            std::fs::write(
                profile_file(id.key()),
                serde_json::to_string_pretty(&p).map_err(io_err)?,
            )
            .map_err(io_err)?;
            let plan = landscape_apps::tailscale_plan(&p);
            let mut v = serde_json::to_value(&plan).map_err(io_err)?;
            v["profile_path"] = serde_json::json!(profile_file(id.key()));
            Ok(v)
        }
        AppId::Zerotier => {
            let p: ZerotierProfile =
                serde_json::from_value(body).map_err(|e| bad_req(e.to_string()))?;
            std::fs::write(
                profile_file(id.key()),
                serde_json::to_string_pretty(&p).map_err(io_err)?,
            )
            .map_err(io_err)?;
            let plan = landscape_apps::zerotier_plan(&p);
            let mut v = serde_json::to_value(&plan).map_err(io_err)?;
            v["profile_path"] = serde_json::json!(profile_file(id.key()));
            Ok(v)
        }
        _ => {
            let mut p: MihomoProfile =
                serde_json::from_value(body).map_err(|e| bad_req(e.to_string()))?;
            check_profile_capabilities(id, &p)?;
            if matches!(id, AppId::Mihomo | AppId::SingBox) && p.controller_secret.trim().is_empty()
            {
                // 这个字段不进表单，界面保存时不会带回来。照空值生成新的，会在每次保存后
                // 换掉密钥，内核一重启面板的第一条请求就是 401。先继承旧值，真的没有才生成。
                let inherited = std::fs::read_to_string(profile_file(id.key()))
                    .ok()
                    .and_then(|t| serde_json::from_str::<MihomoProfile>(&t).ok())
                    .map(|old| old.controller_secret)
                    .filter(|s| !s.trim().is_empty());
                p.controller_secret =
                    inherited.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
            }
            std::fs::write(
                profile_file(id.key()),
                serde_json::to_string_pretty(&p).map_err(io_err)?,
            )
            .map_err(io_err)?;
            sweep_origins(id, &p);

            let (content, file) = if id == AppId::Mihomo {
                (landscape_apps::compile_mihomo(&p).yaml, "config.yaml")
            } else {
                let out = landscape_apps::compile_singbox(&p);
                // 首次保存只补缺；手动刷新入口用 `force` 走同一条下载链路。
                ensure_singbox_rule_sets(&dir, &out.rule_sets, false).await.map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("规则集下载失败，配置未保存：{e}，或先取消这条规则集再保存。"),
                    )
                })?;
                (out.json, "config.json")
            };
            let out_path = dir.join(file);
            let previous = std::fs::read_to_string(&out_path).ok();
            std::fs::write(&out_path, &content).map_err(io_err)?;
            // 写完立刻让内核自己读一遍。不认就把上一份写回去，
            // 绝不把「起不来」的配置留在生产路径上等重启才炸（DP-07 / GW-13）。
            if let Some(bad) = runtime::validate_config(id, &out_path).await {
                match previous {
                    Some(old) => std::fs::write(&out_path, old).map_err(io_err)?,
                    None => {
                        let _ = std::fs::remove_file(&out_path);
                    }
                }
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("新配置没通过内核校验，已保留上一份可运行的：{bad}"),
                ));
            }

            let mut v = compile_proxy(id, &p);
            v["config_path"] = serde_json::json!(out_path);
            v["profile_path"] = serde_json::json!(profile_file(id.key()));
            Ok(v)
        }
    }
}

// ---------------------------------------------------------------- 运行态

/// 装没装、跑没跑、端口在不在听。
#[utoipa::path(
    get,
    path = "/{kind}/status",
    tag = "Apps",
    operation_id = "get_app_status",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_status(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    Ok(Json(runtime::status(id).await))
}

/// Tailscale 登录：有授权 key 就直接 up，没有就生成浏览器授权链接。
#[utoipa::path(
    post,
    path = "/{kind}/login",
    tag = "Apps",
    operation_id = "login_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_login(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    if id != AppId::Tailscale {
        return Err(bad_req("只有 Tailscale 需要登录"));
    }
    Ok(Json(runtime::tailscale_login().await.map_err(io_err)?))
}

#[derive(serde::Deserialize)]
struct SwitchTailnetBody {
    id: String,
}

/// 切换已登录的 tailnet；id 来自 `switch --list`，不接受任意账户名。
#[utoipa::path(
    post,
    path = "/{kind}/switch",
    tag = "Apps",
    operation_id = "switch_app_tailnet",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn switch_tailnet(
    Path(kind): Path<String>,
    Json(body): Json<SwitchTailnetBody>,
) -> ApiResult {
    let id = resolve(&kind)?;
    if id != AppId::Tailscale {
        return Err(bad_req("只有 Tailscale 支持切换 tailnet"));
    }
    match runtime::tailscale_switch(&body.id).await {
        Ok(v) => Ok(Json(v)),
        Err(e) if e.to_string().contains("No profile named") => {
            Err(bad_req("目标 tailnet 不在已登录列表里，请先在设置里用该 tailnet 的授权 Key 登录"))
        }
        Err(e) => Err(io_err(e)),
    }
}

/// 查询串里的布尔：`?force=1` 和 `?force=true` 都得认。
/// axum 的 bool 反序列化遇到 `1` 直接 400，前端和 curl 偏偏最常写 `1`。
fn de_bool_lenient<'de, D>(d: D) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize as _;
    let raw = Option::<String>::deserialize(d)?;
    Ok(raw.map(|s| {
        let t = s.trim().to_ascii_lowercase();
        t == "1" || t == "true" || t == "yes" || t == "on"
    }))
}

/// 下载并安装应用本体（幂等：已装且能跑就跳过）。
#[derive(serde::Deserialize, Default)]
struct InstallQuery {
    /// 不管现有文件好坏都重下一次，用于修复怀疑损坏的内核
    #[serde(default, deserialize_with = "de_bool_lenient")]
    force: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/{kind}/install",
    tag = "Apps",
    operation_id = "install_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_install(Path(kind): Path<String>, ApiQuery(q): ApiQuery<InstallQuery>) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    let v = runtime::ensure_binary(id, q.force.unwrap_or(false)).await.map_err(io_err)?;
    Ok(Json(v))
}

/// 启动（幂等）。配置有错时会把日志尾巴一起返回。
#[utoipa::path(
    post,
    path = "/{kind}/start",
    tag = "Apps",
    operation_id = "start_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_start(State(state): State<LandscapeApp>, Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    let mut report = runtime::start(id).await.map_err(io_err)?;
    // TUN 网卡是 mihomo 自己建的，起来之后才知道它在不在。登记成受管链路
    // 之后，流量规则才能把它选成出口；登记失败不影响应用本身，但要如实说。
    if id == AppId::Mihomo && tun_enabled(id) {
        report["tun_link"] = match tun_link::register(&state).await {
            Ok(ifindex) => serde_json::json!({ "registered": true, "ifindex": ifindex }),
            Err(reason) => serde_json::json!({ "registered": false, "reason": reason }),
        };
    }
    // Phase 1 只更新影子接线/默认 scope 的观测状态；不发布 SystemFlow，也不改流量。
    wiring::on_app_started(id).await;
    // 端口真的起来了才回放停用时置灰的引用：进程没起来就恢复，等于把流量
    // 重新导进一个没人听的端口。启动失败时快照原样留着，下次启动再试。
    if report["listening"].as_bool().unwrap_or(false) || !is_proxy_app(id) {
        let restored = impact::restore(&state, id).await;
        if restored["restored"].as_u64().unwrap_or(0) > 0
            || restored["skipped"].as_u64().unwrap_or(0) > 0
        {
            report["impact_restore"] = restored;
        }
    } else if impact::pending(id.key()) > 0 {
        report["impact_pending"] = serde_json::json!(impact::pending(id.key()));
    }
    // 停机时 scope 的指针被摘空（这是对的：不能让 API 假装应用还在）。用户手动
    // 启动后要把它挂回去，否则应用在跑、LAN 依旧全部直连，界面上却看不出问题。
    // 引用恢复在前、scope 回挂在后：回挂会重新发布 SystemFlow，规则要是指着死端口
    // 就会把新发布的出口一起带坏。
    if report["listening"].as_bool().unwrap_or(false) {
        let reattach = wiring::reattach_after_start(&state, id).await;
        if reattach["reattached"].as_u64().unwrap_or(0) > 0
            || !reattach["failed"].as_array().map(|a| a.is_empty()).unwrap_or(true)
        {
            report["scope_reattach"] = reattach;
        }
    }
    Ok(Json(report))
}

#[utoipa::path(
    post,
    path = "/{kind}/stop",
    tag = "Apps",
    operation_id = "stop_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_stop(State(state): State<LandscapeApp>, Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    // 和 disable 一样：先撤引用再停进程。停用路径早就有这一步，stop 却漏了，
    // 结果「停一下再启」会把指着它的 FLOW/静态 NAT 留在死端口上，而快照根本没写，
    // 启动后也无从 restore。
    let impact = impact::quiesce(&state, id).await;
    let mut report = runtime::stop(id).await.map_err(io_err)?;
    // 进程停了，TUN 网卡跟着没了。登记留着就是一条指向空气的出口，
    // 规则还会往里导流量。
    if id == AppId::Mihomo {
        tun_link::unregister(&state).await;
    } else if id == AppId::SingBox {
        tun_link::unregister_singbox(&state).await;
    }
    // Phase 1 只把观测行改成 detached / manual_hold；影子 SystemFlow 不发布。
    wiring::on_app_stopped(id).await;
    report["impact"] = impact;
    Ok(Json(report))
}

/// 取消开机自启并停止。停之前先把指着它的数据面配置记快照并置灰。
#[utoipa::path(
    post,
    path = "/{kind}/disable",
    tag = "Apps",
    operation_id = "disable_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_disable(State(state): State<LandscapeApp>, Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    // 顺序有意：先撤引用再停进程。反过来的话，规则还指着端口、端口已经空了。
    let impact = impact::quiesce(&state, id).await;
    let mut report = runtime::disable(id).await.map_err(io_err)?;
    if id == AppId::Mihomo {
        tun_link::unregister(&state).await;
    } else if id == AppId::SingBox {
        tun_link::unregister_singbox(&state).await;
    }
    wiring::on_app_stopped(id).await;
    report["impact"] = impact;
    // 停用后配置全留，只把「在不在系统里」这个标记翻过去。写失败不影响停用本身，
    // 但要在返回里说清楚，否则界面会以为已经停用了。
    report["state_written"] = serde_json::json!(set_enabled(id.key(), false));
    Ok(Json(report))
}

/// 停用前先看会动到哪些设置（只读，不改任何东西）。
#[utoipa::path(
    get,
    path = "/{kind}/impact",
    tag = "Apps",
    operation_id = "get_app_impact",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_impact(State(state): State<LandscapeApp>, Path(kind): Path<String>) -> ApiResult {
    resolve_any(&kind)?;
    Ok(Json(impact::preview_kind(&state, &kind).await))
}

/// 接线概览的两侧事实：入口（真实监听）与出口（接线网卡）。只读。
#[utoipa::path(
    get,
    path = "/{kind}/connection",
    tag = "Apps",
    operation_id = "get_app_connection",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_connection(Path(kind): Path<String>) -> ApiResult {
    connection::handler(kind).await
}

/// 最近日志，默认 100 行。
#[utoipa::path(
    get,
    path = "/{kind}/logs",
    tag = "Apps",
    operation_id = "get_app_logs",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_logs(
    Path(kind): Path<String>,
    ApiQuery(q): ApiQuery<std::collections::HashMap<String, String>>,
) -> ApiResult {
    let id = resolve(&kind)?;
    let lines = q.get("lines").and_then(|v| v.parse::<usize>().ok()).unwrap_or(100).min(2000);
    let text = runtime::logs(id, lines).await;
    Ok(Json(serde_json::json!({ "lines": text })))
}

/// 只跑探测，不动服务。
#[utoipa::path(
    post,
    path = "/{kind}/probes",
    tag = "Apps",
    operation_id = "run_app_probes",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_probes(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    let list = runtime::probes(id).await;
    Ok(Json(serde_json::json!({ "probes": list })))
}

/// 应用自带的出口网卡（目前只有 mihomo TUN）。
///
/// `available` 要求网卡真的在、并且 TUN 开关是开的：界面拿它决定要不要
/// 在流量规则的出口候选里多出一行，避免给一个选了就不通的选项。
#[utoipa::path(
    get,
    path = "/{kind}/tun-link",
    tag = "Apps",
    operation_id = "get_app_tun_link",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_tun_link(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    let available = id == AppId::Mihomo
        && tun_enabled(id)
        && landscape::get_iface_by_name(tun_link::MIHOMO_TUN_IFACE).await.is_some();
    Ok(Json(serde_json::json!({
        "available": available,
        "id": tun_link::MIHOMO_TUN_LINK_ID.to_string(),
        "iface": tun_link::MIHOMO_TUN_IFACE,
    })))
}

/// 启用：保存配置 → 编译 → 装上并登记，**不启动**。
///
/// 启动是应用自己页面顶部的事。启用只回答「它进没进系统」，
/// 所以这里既不 restart 也不写开机自启。
#[utoipa::path(
    post,
    path = "/{kind}/enable",
    tag = "Apps",
    operation_id = "enable_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_enable(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    let compiled = apply_profile(id, body).await?;
    if matches!(id, AppId::Tailscale | AppId::Zerotier) {
        crate::system::management_access::refresh(&state.home_path, state.web_https_port()).await;
    }
    // 本来就在跑的应用，保存完必须按新配置重来一遍，否则改了等于没改。
    // 没在跑就只登记不启动，启动仍然是应用页自己的按钮。
    let was_running = runtime::status(id).await["active"].as_bool().unwrap_or(false);
    let mut report = if was_running {
        runtime::start(id).await.map_err(io_err)?
    } else {
        runtime::activate(id).await.map_err(io_err)?
    };
    report["compile"] = compiled;
    report["restarted"] = serde_json::json!(was_running);
    report["state_written"] = serde_json::json!(set_enabled(id.key(), true));
    // 正在跑的应用不该有待恢复的快照；真有一条（比如上次停用在别的入口留下的），
    // 借这次「已经在跑」把引用放回去。
    if was_running && impact::pending(id.key()) > 0 {
        report["impact_restore"] = impact::restore(&state, id).await;
    }
    Ok(Json(report))
}

/// 重新启用：配置一份都不动，只把它装回来并登记，同样不启动。
#[utoipa::path(
    post,
    path = "/{kind}/reenable",
    tag = "Apps",
    operation_id = "reenable_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_reenable(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    if !profile_file(id.key()).exists() {
        return Err(bad_req("这个应用还没有配置，先用启用填一份"));
    }
    let mut report = runtime::activate(id).await.map_err(io_err)?;
    report["state_written"] = serde_json::json!(set_enabled(id.key(), true));
    // 重新启用按定稿不自动运行，所以置灰的引用也不回放：进程没起来就恢复，
    // 规则会把流量导进一个空端口。等用户手动启动成功，start 里再放回去。
    let pending = impact::pending(id.key());
    if pending > 0 {
        report["impact_pending"] = serde_json::json!(pending);
    }
    Ok(Json(report))
}

/// 卸载：停掉、删除应用与它的全部数据、摘掉单元。不可恢复，界面必须二次确认。
#[utoipa::path(
    delete,
    path = "/{kind}",
    tag = "Apps",
    operation_id = "uninstall_app",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_uninstall(State(state): State<LandscapeApp>, Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    // 卸载会把应用连配置一起删掉，引用必须先撤、并且不能指望「下次启动再恢复」：
    // 这里写的快照随后会被 drop_snapshot 清掉，只留一条审计用的 impact 计数。
    let impact = impact::quiesce(&state, id).await;
    let mut report = runtime::uninstall(id).await.map_err(io_err)?;
    if id == AppId::Mihomo {
        tun_link::unregister(&state).await;
    } else if id == AppId::SingBox {
        tun_link::unregister_singbox(&state).await;
    }
    // 应用本体和配置都没了，留着这条「还有 N 条待恢复」的记录只会误导下一次判断。
    impact::drop_snapshot(id.key());
    wiring::on_app_uninstalled(id).await;
    report["impact"] = impact;
    Ok(Json(report))
}

/// 运行态快照：出口节点、节点延迟、规则命中、活跃连接。
///
/// 进程没起来不算错误：返回 `active: false` 与一句原因，界面据此决定是否可用。
#[utoipa::path(
    get,
    path = "/{kind}/insight",
    tag = "Apps",
    operation_id = "get_app_insight",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_insight(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    Ok(Json(insight::snapshot(id).await))
}

/// 让内核把所有节点重测一遍延迟（控制器自己测，本接口只收结果）。
#[utoipa::path(
    post,
    path = "/{kind}/insight/speedtest",
    tag = "Apps",
    operation_id = "run_app_speedtest",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_insight_speedtest(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    Ok(Json(insight::speedtest(id).await))
}

/// 手动刷新 sing-box 的本地规则集缓存。
///
/// 保存时只在缓存缺失时下载，用户无法主动更新一份已经存在的规则集；这个入口
/// 复用同一条直连下载链路，强制重下当前配置引用到的全部 `rule-sets`。
#[utoipa::path(
    post,
    path = "/{kind}/rule-sets/refresh",
    tag = "Apps",
    operation_id = "refresh_app_rule_sets",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_rule_sets_refresh(Path(kind): Path<String>, body: Bytes) -> ApiResult {
    let id = resolve(&kind)?;
    if id != AppId::SingBox {
        return Err((StatusCode::BAD_REQUEST, "只有 sing-box 使用本地规则集缓存".to_string()));
    }
    // 刷新必须以界面当前勾选为准：只读已保存的 profile 时，用户新勾了一条
    // 但还没保存，点刷新会悄悄下旧集合。没有 body 的 curl 调用仍回落到落盘配置。
    let profile: MihomoProfile = if body.iter().all(|b| b.is_ascii_whitespace()) {
        load_saved_profile(id)?
    } else {
        let v: serde_json::Value =
            serde_json::from_slice(&body).map_err(|e| bad_req(e.to_string()))?;
        if v.is_null() {
            load_saved_profile(id)?
        } else {
            serde_json::from_value(v).map_err(|e| bad_req(e.to_string()))?
        }
    };
    let out = landscape_apps::compile_singbox(&profile);
    let items = ensure_singbox_rule_sets(&app_dir(id.key()), &out.rule_sets, true)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("规则集下载失败，缓存未更新：{e}。")))?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "count": items.len(),
        "items": items
            .iter()
            .map(|(tag, bytes, updated_at)| serde_json::json!({
                "tag": tag,
                "bytes": bytes,
                "updated_at": updated_at,
            }))
            .collect::<Vec<_>>(),
    })))
}

// ---------------------------------------------------------------- 内核版本

#[derive(serde::Deserialize)]
struct KernelQuery {
    /// 用户主动点「检查更新」时带上，绕过 10 分钟缓存重查上游
    refresh: Option<bool>,
}

/// 内核版本：本机装的是什么、上游稳定版/预览版各是什么、有没有更新。
#[utoipa::path(
    get,
    path = "/{kind}/kernel",
    tag = "Apps",
    operation_id = "get_app_kernel",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel(Path(kind): Path<String>, ApiQuery(q): ApiQuery<KernelQuery>) -> ApiResult {
    let id = resolve(&kind)?;
    Ok(Json(kernel::info(id, q.refresh.unwrap_or(false)).await))
}

/// 检查应用更新：只比较本机版本与官方最新版，不触发下载。
#[utoipa::path(
    get,
    path = "/{kind}/update",
    tag = "Apps",
    operation_id = "check_app_update",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_update(Path(kind): Path<String>, ApiQuery(q): ApiQuery<UpdateQuery>) -> ApiResult {
    let id = resolve(&kind)?;
    // 自动检查只读缓存；手动点「检查更新」默认强制回源。
    Ok(Json(runtime::check_update(id, q.refresh.unwrap_or(true)).await))
}

#[derive(serde::Deserialize, Default)]
struct UpdateQuery {
    refresh: Option<bool>,
}

/// 组网应用更新（Tailscale / ZeroTier）：停服、替换二进制、恢复原启停状态。
/// 代理应用不走这里，仍由内核升级作业负责镜像测速、出口复验与回滚。
#[utoipa::path(
    post,
    path = "/{kind}/update/apply",
    tag = "Apps",
    operation_id = "apply_app_update",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_update_apply(
    Path(kind): Path<String>,
    ApiQuery(q): ApiQuery<UpdateApplyQuery>,
) -> ApiResult {
    let id = resolve(&kind)?;
    ensure_lifecycle_allowed(id)?;
    runtime::apply_update(id, q.version.as_deref()).await.map(Json).map_err(bad_req)
}

#[derive(serde::Deserialize, Default)]
struct UpdateApplyQuery {
    /// 留空装官方最新版；填版本号装官方目录里对应的那一份。
    version: Option<String>,
}

#[derive(serde::Deserialize, Default)]
struct KernelUpgradeBody {
    /// stable（默认）/ preview
    channel: Option<String>,
    /// 同版本也重装一遍，用于修复怀疑损坏的内核
    force: Option<bool>,
}

/// 开始升级内核。下载与替换在后台跑，这里立刻返回作业快照，界面轮询进度。
#[utoipa::path(
    post,
    path = "/{kind}/kernel/upgrade",
    tag = "Apps",
    operation_id = "start_app_kernel_upgrade",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel_upgrade(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
    body: Option<Json<KernelUpgradeBody>>,
) -> ApiResult {
    let id = resolve(&kind)?;
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let ch =
        kernel::Channel::parse(body.channel.as_deref().unwrap_or("stable")).map_err(bad_req)?;
    kernel::start_upgrade(id, ch, body.force.unwrap_or(false), state).map(Json).map_err(bad_req)
}

/// 安装用户指定的内核版本（GitHub tag）。允许降级和同版本重装。
#[utoipa::path(
    post,
    path = "/{kind}/kernel/version",
    tag = "Apps",
    operation_id = "start_app_kernel_version",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel_version(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
    Json(body): Json<KernelVersionBody>,
) -> ApiResult {
    let id = resolve(&kind)?;
    kernel::start_version(id, &body.version, state).map(Json).map_err(bad_req)
}

#[derive(serde::Deserialize)]
struct KernelVersionBody {
    /// `1.2.3` 或 `v1.2.3`，都按 GitHub tag 解析
    version: String,
}

/// 升级作业的当前状态（阶段、进度、选中的镜像、结果、断流时长）。
#[utoipa::path(
    get,
    path = "/{kind}/kernel/upgrade",
    tag = "Apps",
    operation_id = "get_app_kernel_upgrade",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel_upgrade_status(Path(kind): Path<String>) -> ApiResult {
    let id = resolve(&kind)?;
    Ok(Json(kernel::job_snapshot(id)))
}

/// 面板重启后核对中断的内核作业：只读实际状态并落终态，不隐式重装/回滚。
#[utoipa::path(
    post,
    path = "/{kind}/kernel/upgrade/reconcile",
    tag = "Apps",
    operation_id = "reconcile_app_kernel_job",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel_reconcile(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
) -> ApiResult {
    let id = resolve(&kind)?;
    kernel::reconcile(id, state).await.map(Json).map_err(bad_req)
}

/// 回滚到上一份内核备份。和升级走同一套「备份 → 替换 → 出口闸门」，
/// 所以回滚本身失败时还能再回滚回去。
#[utoipa::path(
    post,
    path = "/{kind}/kernel/rollback",
    tag = "Apps",
    operation_id = "rollback_app_kernel",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel_rollback(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
) -> ApiResult {
    let id = resolve(&kind)?;
    kernel::start_rollback(id, state).map(Json).map_err(bad_req)
}

#[derive(serde::Deserialize, Default)]
struct KernelUploadQuery {
    /// 原始文件名，用来判断是 .gz 还是 .tar.gz
    filename: Option<String>,
    /// 可选：客户端算好的 sha256，带上就逐字节核对
    sha256: Option<String>,
    /// 同版本也装一遍
    #[serde(default, deserialize_with = "de_bool_lenient")]
    force: Option<bool>,
}

/// 离线安装：把本地内核包直接传上来（外网全挂时的最后一条路）。
/// body 是文件原始字节，不是 multipart。
#[utoipa::path(
    post,
    path = "/{kind}/kernel/upload",
    tag = "Apps",
    operation_id = "upload_app_kernel",
    params(("kind" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"))
)]
async fn app_kernel_upload(
    State(state): State<LandscapeApp>,
    Path(kind): Path<String>,
    ApiQuery(q): ApiQuery<KernelUploadQuery>,
    body: Bytes,
) -> ApiResult {
    let id = resolve(&kind)?;
    let sha = q.sha256.filter(|s| s.len() == 64);
    kernel::start_upload(
        id,
        body.to_vec(),
        q.filename.unwrap_or_default(),
        sha,
        q.force.unwrap_or(false),
        state,
    )
    .map(Json)
    .map_err(bad_req)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/apps/manage` 上的七张卡都要能回答「接线」与「影响面」。
    /// 之前只认 `AppId` 闭集，三个平台应用被 400，卡片永远写「读不到」。
    #[test]
    fn every_manage_card_is_a_known_kind() {
        for kind in
            ["mihomo", "sing-box", "tailscale", "zerotier", "adguard", "mosquitto", "docker"]
        {
            assert!(resolve_any(kind).is_ok(), "{kind} 应当被认作已知应用");
        }
        assert!(resolve_any("nginx").is_err());
        assert!(resolve_any("").is_err());
    }

    /// 平台应用仍然不是核心应用：要 `AppId` 的那些路径（启停、配置、内核）
    /// 不能因为本批放开了两个只读口子就跟着放行。
    #[test]
    fn platform_kind_is_not_a_core_app() {
        assert!(resolve("adguard").is_err());
        assert!(resolve("docker").is_err());
        assert!(resolve("mihomo").is_ok());
    }
}
