//! Compose 工作负载最小闭环：项目目录 + YAML + up/down/restart + logs。
//!
//! 不自己解析 Compose：命令交给宿主上的 `docker compose`（或 Debian 的
//! `docker-compose`），写盘前先让它 `config -q` 校验一次。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::Path as AxumPath;
use serde::{Deserialize, Serialize};

use crate::api::{ApiQuery, JsonBody};
use crate::apps::runtime::run_timeout;

use landscape_common::args::LAND_HOME_PATH;

type ApiResult = Result<axum::Json<serde_json::Value>, (axum::http::StatusCode, String)>;

fn ok<T: Serialize>(v: T) -> ApiResult {
    Ok(axum::Json(serde_json::to_value(v).unwrap_or(serde_json::Value::Null)))
}

#[derive(Debug, Clone)]
struct ComposeTool {
    program: &'static str,
    prefix: &'static [&'static str],
}

async fn detect_tool() -> Option<ComposeTool> {
    let v2 = ComposeTool { program: "docker", prefix: &["compose"] };
    if run_timeout(v2.program, &[v2.prefix[0], "version"], 15)
        .await
        .map(|(code, _, _)| code == 0)
        .unwrap_or(false)
    {
        return Some(v2);
    }
    let legacy = ComposeTool { program: "docker-compose", prefix: &[] };
    if run_timeout(legacy.program, &["version"], 15)
        .await
        .map(|(code, _, _)| code == 0)
        .unwrap_or(false)
    {
        return Some(legacy);
    }
    None
}

fn projects_dir() -> PathBuf {
    LAND_HOME_PATH.join("compose")
}

fn project_dir(name: &str) -> PathBuf {
    projects_dir().join(name)
}

fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    let first = bytes[0] as char;
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
}

async fn run_tool(
    tool: &ComposeTool,
    name: &str,
    file: &Path,
    args: &[&str],
) -> Result<(i32, String, String), String> {
    let file_s = file.to_string_lossy().to_string();
    let mut full: Vec<&str> = tool.prefix.to_vec();
    full.push("-p");
    full.push(name);
    full.push("-f");
    full.push(&file_s);
    full.extend_from_slice(args);
    run_timeout(tool.program, &full, 180).await
}

#[derive(Debug, Deserialize)]
pub struct CreateWorkload {
    pub name: String,
    pub content: String,
    /// 面板入口端口；只用于“打开”按钮，不参与 Compose 校验。
    #[serde(default)]
    pub open_port: Option<u16>,
    /// 创建时使用的模板标识；只作展示，不决定 YAML 内容。
    #[serde(default)]
    pub template: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct WorkloadMeta {
    #[serde(default)]
    open_port: Option<u16>,
    #[serde(default)]
    template: Option<String>,
}

fn meta_path(dir: &Path) -> PathBuf {
    dir.join("ostium.json")
}

fn read_meta(dir: &Path) -> WorkloadMeta {
    std::fs::read_to_string(meta_path(dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn valid_template_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id.as_bytes().iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

fn action_args(action: &str) -> Option<&'static [&'static str]> {
    match action {
        "up" => Some(&["up", "-d", "--remove-orphans"]),
        "down" => Some(&["down"]),
        "restart" => Some(&["restart"]),
        _ => None,
    }
}

fn write_meta(dir: &Path, meta: &WorkloadMeta) -> Result<(), String> {
    let path = meta_path(dir);
    if meta.open_port.is_none() && meta.template.is_none() {
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let tmp = dir.join("ostium.json.tmp");
    let raw = serde_json::to_vec_pretty(meta).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, raw).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[utoipa::path(
    get,
    path = "/compose",
    tag = "Platform",
    operation_id = "list_platform_workloads",
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn list_workloads() -> ApiResult {
    let tool = detect_tool().await;
    let mut projects = Vec::new();
    if let Ok(rd) = std::fs::read_dir(projects_dir()) {
        for entry in rd.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !valid_name(&name) {
                continue;
            }
            let file = entry.path().join("compose.yaml");
            if !file.is_file() {
                continue;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let meta = read_meta(&entry.path());
            let mut item = serde_json::json!({
                "name": name,
                "path": entry.path(),
                "updated_at": modified,
                "services": [],
                "running": 0,
                "state": "unknown",
                "error": null,
                "content": std::fs::read_to_string(&file).unwrap_or_default(),
                "open_port": meta.open_port,
                "template": meta.template,
            });
            if let Some(t) = &tool {
                match run_tool(t, &name, &file, &["ps", "--format", "json"]).await {
                    Ok((code, out, err)) => {
                        if code == 0 {
                            if let Some(list) = parse_ps(&out) {
                                let running = list
                                    .iter()
                                    .filter(|s| {
                                        s.get("State")
                                            .and_then(|v| v.as_str())
                                            .map(|v| v.eq_ignore_ascii_case("running"))
                                            .unwrap_or(false)
                                    })
                                    .count();
                                item["services"] = serde_json::json!(list);
                                item["running"] = serde_json::json!(running);
                                item["state"] = serde_json::json!(if running > 0 {
                                    "running"
                                } else {
                                    "stopped"
                                });
                            } else {
                                item["error"] = serde_json::json!(out);
                            }
                        } else {
                            item["error"] = serde_json::json!(err.trim());
                        }
                    }
                    Err(e) => item["error"] = serde_json::json!(e),
                }
            }
            projects.push(item);
        }
    }
    projects.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    ok(serde_json::json!({
        "available": tool.is_some(),
        "tool": tool.as_ref().map(|t| t.program),
        "install_hint": if tool.is_none() {
            Some("apt-get install -y docker-compose")
        } else {
            None
        },
        "projects": projects,
    }))
}

fn parse_ps(out: &str) -> Option<Vec<serde_json::Value>> {
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(arr) = v.as_array() {
            return Some(arr.clone());
        }
        if v.is_object() {
            return Some(vec![v]);
        }
    }
    let mut list = Vec::new();
    for line in trimmed.lines() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
            list.push(v);
        }
    }
    if list.is_empty() { None } else { Some(list) }
}

#[utoipa::path(
    post,
    path = "/compose",
    tag = "Platform",
    operation_id = "create_platform_workload",
    request_body = inline(serde_json::Value),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn create_workload(JsonBody(body): JsonBody<CreateWorkload>) -> ApiResult {
    if !valid_name(&body.name) {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            "项目名只允许字母、数字、下划线和短横线，长度 1–32".to_string(),
        ));
    }
    if body.content.trim().is_empty() || body.content.len() > 200_000 {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            "Compose 文件为空或超过 200 KB".to_string(),
        ));
    }
    if let Some(port) = body.open_port
        && !(1..=65535).contains(&port)
    {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            "面板入口端口必须在 1–65535 之间".to_string(),
        ));
    }
    if let Some(template) = &body.template
        && !valid_template_id(template)
    {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            "模板标识只允许小写字母、数字和短横线，长度 1–32".to_string(),
        ));
    }
    let tool = detect_tool()
        .await
        .ok_or((axum::http::StatusCode::BAD_REQUEST, "未安装 docker compose".to_string()))?;
    let dir = project_dir(&body.name);
    std::fs::create_dir_all(&dir).map_err(|e| internal(e.to_string()))?;
    let target = dir.join("compose.yaml");
    let tmp = dir.join(format!(
        ".compose.yaml.{}.tmp",
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    ));
    std::fs::write(&tmp, &body.content).map_err(|e| internal(e.to_string()))?;
    let (code, _, err) =
        run_tool(&tool, &body.name, &tmp, &["config", "-q"]).await.map_err(internal)?;
    if code != 0 {
        let _ = std::fs::remove_file(&tmp);
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            format!("Compose 校验失败：{}", err.trim()),
        ));
    }
    std::fs::rename(&tmp, &target).map_err(|e| internal(e.to_string()))?;
    write_meta(
        &dir,
        &WorkloadMeta {
            open_port: body.open_port,
            template: body.template.clone(),
        },
    )
    .map_err(internal)?;
    ok(serde_json::json!({
        "name": body.name,
        "path": target,
        "open_port": body.open_port,
        "template": body.template,
    }))
}

#[utoipa::path(
    post,
    path = "/compose/{name}/{action}",
    tag = "Platform",
    operation_id = "run_platform_workload_action",
    params(("name" = String, Path), ("action" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn workload_action(AxumPath((name, action)): AxumPath<(String, String)>) -> ApiResult {
    if !valid_name(&name) {
        return Err((axum::http::StatusCode::BAD_REQUEST, "项目名非法".to_string()));
    }
    let file = project_dir(&name).join("compose.yaml");
    if !file.is_file() {
        return Err((axum::http::StatusCode::NOT_FOUND, "项目不存在".to_string()));
    }
    let tool = detect_tool()
        .await
        .ok_or((axum::http::StatusCode::BAD_REQUEST, "未安装 docker compose".to_string()))?;
    let args = action_args(&action)
        .ok_or_else(|| (axum::http::StatusCode::BAD_REQUEST, format!("未知动作：{action}")))?;
    let (code, out, err) = run_tool(&tool, &name, &file, args).await.map_err(internal)?;
    if code != 0 {
        return Err((
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            format!("{} 失败：{}", action, if err.trim().is_empty() { &out } else { &err }),
        ));
    }
    ok(serde_json::json!({
        "name": name,
        "action": action,
        "output": out,
    }))
}

#[utoipa::path(
    delete,
    path = "/compose/{name}",
    tag = "Platform",
    operation_id = "delete_platform_workload",
    params(("name" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn delete_workload(AxumPath(name): AxumPath<String>) -> ApiResult {
    if !valid_name(&name) {
        return Err((axum::http::StatusCode::BAD_REQUEST, "项目名非法".to_string()));
    }
    let dir = project_dir(&name);
    if !dir.is_dir() {
        return Err((axum::http::StatusCode::NOT_FOUND, "项目不存在".to_string()));
    }
    let file = dir.join("compose.yaml");
    if let Some(tool) = detect_tool().await {
        // 尽力停掉容器，失败也继续删目录；目录删除是不可逆操作。
        let _ = run_tool(&tool, &name, &file, action_args("down").unwrap()).await;
    }
    std::fs::remove_dir_all(&dir).map_err(|e| internal(e.to_string()))?;
    ok(serde_json::json!({
        "name": name,
        "deleted": true,
    }))
}

#[derive(Debug, Deserialize)]
pub struct WorkloadLogQuery {
    tail: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/compose/{name}/logs",
    tag = "Platform",
    operation_id = "platform_workload_logs",
    params(("name" = String, Path), ("tail" = Option<u32>, Query)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn workload_logs(
    AxumPath(name): AxumPath<String>,
    ApiQuery(q): ApiQuery<WorkloadLogQuery>,
) -> ApiResult {
    if !valid_name(&name) {
        return Err((axum::http::StatusCode::BAD_REQUEST, "项目名非法".to_string()));
    }
    let file = project_dir(&name).join("compose.yaml");
    if !file.is_file() {
        return Err((axum::http::StatusCode::NOT_FOUND, "项目不存在".to_string()));
    }
    let tool = detect_tool()
        .await
        .ok_or((axum::http::StatusCode::BAD_REQUEST, "未安装 docker compose".to_string()))?;
    let tail = q.tail.unwrap_or(120).clamp(1, 500).to_string();
    let (code, out, err) = run_tool(&tool, &name, &file, &["logs", "--no-color", "--tail", &tail])
        .await
        .map_err(internal)?;
    if code != 0 {
        return Err(internal(format!("读取日志失败：{}", err.trim())));
    }
    ok(serde_json::json!({
        "name": name,
        "lines": out,
    }))
}

fn internal(e: String) -> (axum::http::StatusCode, String) {
    (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_names_are_strict() {
        assert!(valid_name("home-stack"));
        assert!(valid_name("stack_2"));
        assert!(!valid_name("../etc"));
        assert!(!valid_name(""));
        assert!(!valid_name("has space"));
        assert!(!valid_name("x".repeat(33).as_str()));
    }

    #[test]
    fn parse_ps_accepts_array_and_ndjson() {
        let arr = r#"[{"Name":"a","State":"running"}]"#;
        assert_eq!(parse_ps(arr).unwrap().len(), 1);
        let nd = "{\"Name\":\"a\",\"State\":\"running\"}\n{\"Name\":\"b\",\"State\":\"exited\"}";
        assert_eq!(parse_ps(nd).unwrap().len(), 2);
        assert!(parse_ps("  ").unwrap().is_empty());
    }

    #[test]
    fn template_ids_are_lowercase_slugs() {
        assert!(valid_template_id("homeassistant"));
        assert!(valid_template_id("zigbee2mqtt"));
        assert!(!valid_template_id(""));
        assert!(!valid_template_id("HomeAssistant"));
        assert!(!valid_template_id("../netdata"));
        assert!(!valid_template_id("x".repeat(33).as_str()));
    }

    #[test]
    fn compose_projects_live_under_home_compose() {
        let root = projects_dir();
        assert!(root.ends_with("compose"));
        assert_eq!(project_dir("home-stack"), root.join("home-stack"));
        let src = include_str!("compose.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let create = production.find("pub async fn create_workload").unwrap();
        let body = &production[create..production.find("pub async fn workload_action").unwrap()];
        let check = body.find("if !valid_name(&body.name)").unwrap();
        let mkdir = body.find("std::fs::create_dir_all(&dir)").unwrap();
        let write = body.find("std::fs::write(&tmp, &body.content)").unwrap();
        let config = body.find("run_tool(&tool, &body.name, &tmp, &[\"config\", \"-q\"])").unwrap();
        let rename = body.find("std::fs::rename(&tmp, &target)").unwrap();
        assert!(check < mkdir && mkdir < write && write < config && config < rename);
    }

    #[test]
    fn workload_action_maps_up_down_restart_commands() {
        assert_eq!(action_args("up"), Some(&["up", "-d", "--remove-orphans"][..]));
        assert_eq!(action_args("down"), Some(&["down"][..]));
        assert_eq!(action_args("restart"), Some(&["restart"][..]));
        assert!(action_args("delete").is_none());
        let src = include_str!("compose.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let delete = production.find("pub async fn delete_workload").unwrap();
        let body = &production[delete..production.find("pub struct WorkloadLogQuery").unwrap()];
        assert!(body.contains("action_args(\"down\").unwrap()"));
        assert!(body.contains("remove_dir_all(&dir)"));
    }

    #[test]
    fn workload_meta_round_trips_and_empty_meta_is_none() {
        let dir = std::env::temp_dir().join(format!("ostium-compose-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let meta = WorkloadMeta {
            open_port: Some(8123),
            template: Some("homeassistant".to_string()),
        };
        write_meta(&dir, &meta).unwrap();
        let back = read_meta(&dir);
        assert_eq!(back.open_port, Some(8123));
        assert_eq!(back.template.as_deref(), Some("homeassistant"));
        write_meta(&dir, &WorkloadMeta::default()).unwrap();
        assert!(!meta_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
