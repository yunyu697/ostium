//! 界面偏好：`/api/v1/prefs/...`
//!
//! 面板是单机单用户，偏好只存一份 JSON，不做多租户。放文件而不是塞进
//! `profile.json`：配置是用户的内容，界面摆法是这台机器的观感，
//! 卸载应用、重装系统时两者的处理不一样。
//!
//! 现在只有概览卡片的摆法一个字段。前端仍保留 localStorage 做首屏缓存，
//! 但以后端这份为准——换浏览器、换机器都能拿到同一份摆法。

use std::path::PathBuf;

use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use landscape_common::args::LAND_HOME_PATH;
use serde_json::{Value, json};

use crate::LandscapeApp;

type ApiResult = Result<Json<Value>, (StatusCode, String)>;

/// 卡片最多这么多个；正常只有五张，留余量是为了以后加卡不用改这里。
const MAX_CARDS: usize = 32;

fn prefs_file() -> PathBuf {
    LAND_HOME_PATH.join("ui_prefs.json")
}

fn read_all() -> Value {
    std::fs::read_to_string(prefs_file())
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .unwrap_or_else(|| json!({}))
}

/// 校验一份卡片列表：只认「短字符串数组」，具体 id 的合法性由前端决定
/// （前端遇到不认识的 id 会直接过滤掉，后端不需要维护一份镜像清单）。
fn normalize_cards(v: &Value) -> Result<Vec<String>, String> {
    let arr = v.as_array().ok_or_else(|| "cards 必须是数组".to_string())?;
    if arr.len() > MAX_CARDS {
        return Err(format!("卡片太多，最多 {MAX_CARDS} 个"));
    }
    let mut out: Vec<String> = vec![];
    for item in arr {
        let id = item.as_str().ok_or_else(|| "卡片的 id 必须是字符串".to_string())?.trim();
        if id.is_empty() || id.len() > 32 {
            return Err("卡片的 id 不能为空、也不能超过 32 个字符".to_string());
        }
        if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    }
    Ok(out)
}

pub fn get_prefs_paths() -> Router<LandscapeApp> {
    Router::new()
        .route("/overview", get(get_overview).put(put_overview))
        .route("/login-bg", get(get_login_bg).put(put_login_bg))
}

// ---- 登录背景 ------------------------------------------------------------

/// 登录页是未鉴权页面，它得先拿到这份配置才能画背景，所以同一个读取逻辑
/// 既挂在鉴权层内（/api/v1/prefs/login-bg），也单独暴露一条公开只读路由
/// （/api/login-bg，见 main.rs）。写入口只有鉴权的那一条。
const LOGIN_BG_MODES: [&str; 6] = ["brand", "network", "constellation", "aurora", "grid", "off"];
const LOGIN_BG_IMAGES: [&str; 4] = ["contour", "aurora", "rings", "wave"];

fn login_bg_default() -> Value {
    json!({
        "mode": "network",
        "image": "contour",
        "color": "#0b1220",
        "density": 1.0,
        "speed": 1.0,
        "lines": 1.0,
        "glow": 1.0,
    })
}

fn num_or(v: &Value, key: &str, def: f64, lo: f64, hi: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).map(|x| x.clamp(lo, hi)).unwrap_or(def)
}

/// 只挡明显越界的值（未知 mode、离谱的数字），具体渲染由前端决定。
/// 这样以后前端加样式不用改后端，旧值也不会让登录页崩。
fn normalize_login_bg(v: &Value) -> Result<Value, String> {
    let obj = v.as_object().ok_or_else(|| "login_bg 必须是对象".to_string())?;
    let mode = obj.get("mode").and_then(|x| x.as_str()).unwrap_or("network");
    if !LOGIN_BG_MODES.contains(&mode) {
        return Err(format!("未知的登录背景样式：{mode}"));
    }
    let image = obj.get("image").and_then(|x| x.as_str()).unwrap_or("contour");
    let image = if LOGIN_BG_IMAGES.contains(&image) { image } else { "contour" };
    let color = obj.get("color").and_then(|x| x.as_str()).unwrap_or("#0b1220");
    let color = if color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        color.to_ascii_lowercase()
    } else {
        "#0b1220".to_string()
    };
    Ok(json!({
        "mode": mode,
        "image": image,
        "color": color,
        "density": num_or(v, "density", 1.0, 0.3, 2.0),
        "speed": num_or(v, "speed", 1.0, 0.0, 2.0),
        "lines": num_or(v, "lines", 1.0, 0.0, 1.6),
        "glow": num_or(v, "glow", 1.0, 0.0, 2.0),
    }))
}

fn read_login_bg() -> Value {
    read_all()
        .get("login_bg")
        .cloned()
        .map(|v| normalize_login_bg(&v).unwrap_or_else(|_| login_bg_default()))
        .unwrap_or_else(login_bg_default)
}

/// 公开路由用：不鉴权，只读。
pub async fn get_login_bg_public() -> Json<Value> {
    Json(json!({ "login_bg": read_login_bg() }))
}

async fn get_login_bg() -> ApiResult {
    Ok(Json(json!({ "login_bg": read_login_bg() })))
}

async fn put_login_bg(Json(body): Json<Value>) -> ApiResult {
    let raw = body.get("login_bg").unwrap_or(&Value::Null);
    let cfg = normalize_login_bg(raw).map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let mut all = read_all();
    if !all.is_object() {
        all = json!({});
    }
    all["login_bg"] = cfg.clone();

    let text = serde_json::to_string_pretty(&all)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("序列化偏好失败：{e}")))?;
    let path = prefs_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, text) {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("写偏好失败：{e}")));
    }
    Ok(Json(json!({ "login_bg": cfg, "saved": true })))
}

/// 读概览卡片的摆法。没存过时 `cards` 为 null，前端据此保留自己的默认值。
async fn get_overview() -> ApiResult {
    let cards = read_all().get("overview_cards").cloned();
    Ok(Json(json!({ "cards": cards })))
}

/// 存概览卡片的摆法。顺序即渲染顺序，前端不发未启用的卡片。
async fn put_overview(Json(body): Json<Value>) -> ApiResult {
    let cards = normalize_cards(body.get("cards").unwrap_or(&Value::Null))
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let mut all = read_all();
    if !all.is_object() {
        all = json!({});
    }
    all["overview_cards"] = json!(cards);

    let text = serde_json::to_string_pretty(&all)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("序列化偏好失败：{e}")))?;
    let path = prefs_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, text) {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("写偏好失败：{e}")));
    }
    Ok(Json(json!({ "cards": cards, "saved": true })))
}
