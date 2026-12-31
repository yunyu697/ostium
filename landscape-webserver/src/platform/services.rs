//! 通用服务应用外壳：一个 Debian 包 + 一个 systemd unit + 一组端口。
//!
//! 只做 Wave 0 需要的最小闭环：列出、安装、启停、健康、日志、卸载保留数据。
//! 新增服务只在这里加一条 `Preset`，不再复制一套页面或命令。

use std::time::Duration;

use axum::extract::Path;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;

use crate::api::ApiQuery;
use crate::apps::runtime::run_timeout;

type ApiResult = Result<axum::Json<serde_json::Value>, (axum::http::StatusCode, String)>;

fn ok<T: serde::Serialize>(v: T) -> ApiResult {
    Ok(axum::Json(serde_json::to_value(v).unwrap_or(serde_json::Value::Null)))
}

#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub package: &'static str,
    pub unit: &'static str,
    pub ports: &'static [u16],
    pub data_dirs: &'static [&'static str],
    pub config_dirs: &'static [&'static str],
}

pub const PRESETS: &[Preset] = &[Preset {
    id: "mosquitto",
    name: "Mosquitto",
    summary: "轻量 MQTT broker，给 Tasmota / ESP 设备用。",
    package: "mosquitto",
    unit: "mosquitto.service",
    ports: &[1883],
    data_dirs: &["/var/lib/mosquitto"],
    config_dirs: &["/etc/mosquitto"],
}];

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

#[derive(Debug, Serialize)]
pub struct ServiceStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub package: &'static str,
    pub unit: &'static str,
    pub ports: &'static [u16],
    pub data_dirs: &'static [&'static str],
    pub config_dirs: &'static [&'static str],
    pub installed: bool,
    pub running: bool,
    pub enabled: bool,
    pub health: bool,
}

fn dpkg_status_installed(status: &str) -> bool {
    status.lines().any(|line| {
        let line = line.trim();
        line == "install ok installed" || line == "Status: install ok installed"
    })
}

fn service_health(running: bool, ports_open: &[bool]) -> bool {
    running && ports_open.iter().all(|open| *open)
}

async fn package_installed(package: &str) -> bool {
    run_timeout("dpkg-query", &["-W", "-f=${Status}", package], 10)
        .await
        .map(|(code, out, _)| code == 0 && dpkg_status_installed(&out))
        .unwrap_or(false)
}

async fn unit_state(unit: &str) -> (bool, bool) {
    let running = run_timeout("systemctl", &["is-active", unit], 10)
        .await
        .map(|(_, out, _)| out.trim() == "active")
        .unwrap_or(false);
    let enabled = run_timeout("systemctl", &["is-enabled", unit], 10)
        .await
        .map(|(_, out, _)| matches!(out.trim(), "enabled" | "enabled-runtime"))
        .unwrap_or(false);
    (running, enabled)
}

async fn port_open(port: u16) -> bool {
    tokio::time::timeout(Duration::from_millis(800), TcpStream::connect(("127.0.0.1", port)))
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
}

pub async fn status_of(p: &Preset) -> ServiceStatus {
    let installed = package_installed(p.package).await;
    let (running, enabled) = unit_state(p.unit).await;
    let mut port_checks = Vec::with_capacity(p.ports.len());
    if running {
        for port in p.ports {
            port_checks.push(port_open(*port).await);
        }
    }
    let health = service_health(running, &port_checks);
    ServiceStatus {
        id: p.id,
        name: p.name,
        summary: p.summary,
        package: p.package,
        unit: p.unit,
        ports: p.ports,
        data_dirs: p.data_dirs,
        config_dirs: p.config_dirs,
        installed,
        running,
        enabled,
        health,
    }
}

async fn all_status() -> Vec<ServiceStatus> {
    let mut out = Vec::with_capacity(PRESETS.len());
    for p in PRESETS {
        out.push(status_of(p).await);
    }
    out
}

#[utoipa::path(
    get,
    path = "/services",
    tag = "Platform",
    operation_id = "list_platform_services",
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn list_services() -> ApiResult {
    ok(all_status().await)
}

fn err(msg: String) -> (axum::http::StatusCode, String) {
    (axum::http::StatusCode::BAD_REQUEST, msg)
}

fn internal(msg: String) -> (axum::http::StatusCode, String) {
    (axum::http::StatusCode::INTERNAL_SERVER_ERROR, msg)
}

#[utoipa::path(
    post,
    path = "/services/{id}/install",
    tag = "Platform",
    operation_id = "install_platform_service",
    params(("id" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn install_service(Path(id): Path<String>) -> ApiResult {
    let p = preset(&id).ok_or_else(|| err(format!("未知服务应用：{id}")))?;
    if package_installed(p.package).await {
        return ok(status_of(p).await);
    }
    if p.id == "mosquitto" {
        super::mosquitto::ensure_default_config().map_err(internal)?;
    }
    let script = format!("DEBIAN_FRONTEND=noninteractive apt-get install -y {}", p.package);
    let (code, _, stderr) = run_timeout("sh", &["-c", &script], 300).await.map_err(internal)?;
    if code != 0 {
        return Err(internal(format!("安装 {} 失败：{}", p.name, stderr.trim())));
    }
    let (code, _, stderr) =
        run_timeout("systemctl", &["enable", "--now", p.unit], 60).await.map_err(internal)?;
    if code != 0 {
        return Err(internal(format!("启用 {} 失败：{}", p.unit, stderr.trim())));
    }
    ok(status_of(p).await)
}

#[utoipa::path(
    post,
    path = "/services/{id}/start",
    tag = "Platform",
    operation_id = "start_platform_service",
    params(("id" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn start_service(Path(id): Path<String>) -> ApiResult {
    let p = preset(&id).ok_or_else(|| err(format!("未知服务应用：{id}")))?;
    if p.id == "mosquitto" {
        super::mosquitto::ensure_default_config().map_err(internal)?;
    }
    run_timeout("systemctl", &["start", p.unit], 60).await.map_err(internal)?;
    ok(status_of(p).await)
}

#[utoipa::path(
    post,
    path = "/services/{id}/stop",
    tag = "Platform",
    operation_id = "stop_platform_service",
    params(("id" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn stop_service(Path(id): Path<String>) -> ApiResult {
    let p = preset(&id).ok_or_else(|| err(format!("未知服务应用：{id}")))?;
    run_timeout("systemctl", &["stop", p.unit], 60).await.map_err(internal)?;
    ok(status_of(p).await)
}

#[utoipa::path(
    post,
    path = "/services/{id}/uninstall",
    tag = "Platform",
    operation_id = "uninstall_platform_service",
    params(("id" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn uninstall_service(Path(id): Path<String>) -> ApiResult {
    let p = preset(&id).ok_or_else(|| err(format!("未知服务应用：{id}")))?;
    let _ = run_timeout("systemctl", &["disable", "--now", p.unit], 60).await;
    let script = format!("DEBIAN_FRONTEND=noninteractive apt-get remove -y {}", p.package);
    let (code, _, stderr) = run_timeout("sh", &["-c", &script], 300).await.map_err(internal)?;
    if code != 0 {
        return Err(internal(format!("卸载 {} 失败：{}", p.name, stderr.trim())));
    }
    ok(serde_json::json!({
        "status": status_of(p).await,
        "kept": p.data_dirs,
    }))
}

#[derive(Debug, Deserialize)]
pub struct LogQuery {
    tail: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/services/{id}/logs",
    tag = "Platform",
    operation_id = "platform_service_logs",
    params(("id" = String, Path), ("tail" = Option<u32>, Query)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn service_logs(Path(id): Path<String>, ApiQuery(q): ApiQuery<LogQuery>) -> ApiResult {
    let p = preset(&id).ok_or_else(|| err(format!("未知服务应用：{id}")))?;
    let tail = q.tail.unwrap_or(120).clamp(1, 500).to_string();
    let (_, out, err) =
        run_timeout("journalctl", &["-u", p.unit, "-n", &tail, "--no-pager", "-o", "cat"], 30)
            .await
            .map_err(internal)?;
    ok(serde_json::json!({
        "unit": p.unit,
        "tail": tail,
        "lines": out,
        "error": err,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_unique_ids_and_units() {
        let mut ids = std::collections::HashSet::new();
        for p in PRESETS {
            assert!(ids.insert(p.id), "duplicate id {}", p.id);
            assert!(p.unit.ends_with(".service"));
        }
    }

    #[test]
    fn unknown_service_is_none() {
        assert!(preset("nginx").is_none());
        assert_eq!(preset("mosquitto").unwrap().ports, &[1883]);
    }

    #[test]
    fn health_requires_active_unit_and_open_ports() {
        assert!(!service_health(false, &[true, true]));
        assert!(!service_health(true, &[true, false]));
        assert!(service_health(true, &[true, true]));
    }

    #[test]
    fn installed_requires_dpkg_install_ok() {
        assert!(dpkg_status_installed("install ok installed"));
        assert!(dpkg_status_installed("Status: install ok installed\n"));
        assert!(!dpkg_status_installed("Status: deinstall ok config-files"));
        assert!(!dpkg_status_installed(""));
    }
}
