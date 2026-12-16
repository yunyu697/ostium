//! 应用数据备份 / 恢复：只覆盖已有内置应用的 `apps/<kind>` 目录。
//!
//! 备份文件由服务端生成，恢复前先校验 tar 条目，不做文件上传；恢复时停服务、
//! 目录换名、解包、再按原状态启回，失败则回滚旧目录。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Path as AxumPath, State};
use axum::http::{Response, StatusCode, header};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use tokio_util::io::ReaderStream;

use crate::LandscapeApp;
use crate::api::JsonBody;
use crate::apps::runtime::{app_dir, run_timeout, spec};
use landscape_apps::AppId;
use landscape_common::args::LAND_HOME_PATH;

type ApiResult = Result<axum::Json<serde_json::Value>, (StatusCode, String)>;

fn ok<T: Serialize>(v: T) -> ApiResult {
    Ok(axum::Json(serde_json::to_value(v).unwrap_or(serde_json::Value::Null)))
}

pub const TARGETS: &[AppId] = &[AppId::Mihomo, AppId::SingBox, AppId::Tailscale, AppId::Zerotier];

fn backup_root() -> PathBuf {
    LAND_HOME_PATH.join("platform").join("backups")
}

fn target_backup_dir(id: AppId) -> PathBuf {
    backup_root().join(id.key())
}

fn ts() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn valid_backup_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && name.ends_with(".tar.gz")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !name.contains("..")
}

fn unit_of(id: AppId) -> String {
    spec(id).service.to_string()
}

async fn unit_active(unit: &str) -> bool {
    run_timeout("systemctl", &["is-active", unit], 10)
        .await
        .map(|(_, out, _)| out.trim() == "active")
        .unwrap_or(false)
}

fn internal(e: String) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e)
}

fn bad(e: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, e.into())
}

async fn dir_size(path: &Path) -> u64 {
    let s = path.to_string_lossy().to_string();
    run_timeout("du", &["-sb", &s], 30)
        .await
        .ok()
        .and_then(|(code, out, _)| {
            if code == 0 {
                out.split_whitespace().next().and_then(|v| v.parse::<u64>().ok())
            } else {
                None
            }
        })
        .unwrap_or(0)
}

#[utoipa::path(
    get,
    path = "/backups",
    tag = "Platform",
    operation_id = "list_platform_backups",
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn list_backups() -> ApiResult {
    let mut targets = Vec::new();
    for id in TARGETS {
        let dir = app_dir(*id);
        let bdir = target_backup_dir(*id);
        let mut files = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&bdir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.ends_with(".tar.gz.json") {
                    continue;
                }
                if let Ok(text) = std::fs::read_to_string(entry.path())
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
                {
                    files.push(v);
                }
            }
        }
        files.sort_by(|a, b| b["created_at"].as_u64().cmp(&a["created_at"].as_u64()));
        targets.push(serde_json::json!({
            "id": id.key(),
            "name": landscape_apps::spec::spec(*id).name,
            "unit": unit_of(*id),
            "data_path": dir,
            "data_bytes": dir_size(&dir).await,
            "backups": files,
            "latest": files.first(),
        }));
    }
    ok(serde_json::json!({ "targets": targets }))
}

#[utoipa::path(
    post,
    path = "/backups/{id}",
    tag = "Platform",
    operation_id = "create_platform_backup",
    params(("id" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn create_backup(AxumPath(id): AxumPath<String>) -> ApiResult {
    let app_id = TARGETS
        .iter()
        .find(|x| x.key() == id)
        .copied()
        .ok_or_else(|| bad(format!("未知备份目标：{id}")))?;
    let src = app_dir(app_id);
    if !src.is_dir() {
        return Err(bad(format!("应用目录不存在：{}", src.display())));
    }
    let bdir = target_backup_dir(app_id);
    std::fs::create_dir_all(&bdir).map_err(|e| internal(e.to_string()))?;
    let name = format!("{}-{}.tar.gz", app_id.key(), ts());
    let file = bdir.join(&name);
    let script = format!("tar -czf '{}' -C '{}' .", file.to_string_lossy(), src.to_string_lossy());
    let (code, _, stderr) = run_timeout("sh", &["-c", &script], 300).await.map_err(internal)?;
    if code != 0 {
        let _ = std::fs::remove_file(&file);
        return Err(internal(format!("打包失败：{}", stderr.trim())));
    }
    let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    let (sha_code, sha_out, _) =
        run_timeout("sha256sum", &[&file.to_string_lossy()], 60).await.map_err(internal)?;
    let sha = if sha_code == 0 {
        sha_out.split_whitespace().next().unwrap_or("").to_string()
    } else {
        String::new()
    };
    let meta = serde_json::json!({
        "file": name,
        "target": app_id.key(),
        "bytes": size,
        "sha256": sha,
        "created_at": ts(),
    });
    std::fs::write(
        bdir.join(format!("{name}.json")),
        serde_json::to_vec_pretty(&meta).map_err(|e| internal(e.to_string()))?,
    )
    .map_err(|e| internal(e.to_string()))?;
    ok(meta)
}

#[derive(Debug, Deserialize)]
pub struct RestoreBody {
    pub file: String,
}

#[utoipa::path(
    post,
    path = "/backups/{id}/restore",
    tag = "Platform",
    operation_id = "restore_platform_backup",
    params(("id" = String, Path)),
    request_body = inline(serde_json::Value),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn restore_backup(
    State(_state): State<LandscapeApp>,
    AxumPath(id): AxumPath<String>,
    JsonBody(body): JsonBody<RestoreBody>,
) -> ApiResult {
    let app_id = TARGETS
        .iter()
        .find(|x| x.key() == id)
        .copied()
        .ok_or_else(|| bad(format!("未知备份目标：{id}")))?;
    if !valid_backup_name(&body.file) {
        return Err(bad("备份文件名非法"));
    }
    let bdir = target_backup_dir(app_id);
    let file = bdir.join(&body.file);
    if !file.is_file() {
        return Err((StatusCode::NOT_FOUND, "备份文件不存在".to_string()));
    }
    let tar_path = file.to_string_lossy().to_string();
    let (code, out, err) = run_timeout("tar", &["-tzf", &tar_path], 120).await.map_err(internal)?;
    if code != 0 {
        return Err(bad(format!("备份文件不可读：{}", err.trim())));
    }
    if out.lines().any(|line| {
        let p = Path::new(line.trim());
        p.is_absolute() || p.components().any(|c| matches!(c, std::path::Component::ParentDir))
    }) {
        return Err(bad("备份文件包含越界路径"));
    }

    let unit = unit_of(app_id);
    let was_active = unit_active(&unit).await;
    if was_active {
        let (code, _, err) =
            run_timeout("systemctl", &["stop", &unit], 60).await.map_err(internal)?;
        if code != 0 {
            return Err(internal(format!("停止 {unit} 失败：{}", err.trim())));
        }
    }

    let dir = app_dir(app_id);
    let stamp = ts();
    let old = dir.with_file_name(format!("{}.pre-restore-{}", app_id.key(), stamp));
    let tmp = dir.with_file_name(format!("{}.restore-{}", app_id.key(), stamp));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| internal(e.to_string()))?;
    let (code, _, err) =
        run_timeout("tar", &["-xzf", &tar_path, "-C", &tmp.to_string_lossy()], 300)
            .await
            .map_err(internal)?;
    if code != 0 {
        let _ = std::fs::remove_dir_all(&tmp);
        if was_active {
            let _ = run_timeout("systemctl", &["start", &unit], 60).await;
        }
        return Err(internal(format!("解包失败：{}", err.trim())));
    }
    if dir.exists() {
        std::fs::rename(&dir, &old).map_err(|e| internal(e.to_string()))?;
    }
    std::fs::rename(&tmp, &dir).map_err(|e| {
        if old.exists() {
            let _ = std::fs::rename(&old, &dir);
        }
        internal(format!("替换应用目录失败：{e}"))
    })?;

    if was_active {
        let (code, _, err) =
            run_timeout("systemctl", &["start", &unit], 60).await.map_err(internal)?;
        if code != 0 {
            if old.exists() {
                let _ = std::fs::rename(&dir, &tmp);
                let _ = std::fs::rename(&old, &dir);
                let _ = run_timeout("systemctl", &["start", &unit], 60).await;
            }
            return Err(internal(format!("恢复后启动 {unit} 失败：{}", err.trim())));
        }
    }
    ok(serde_json::json!({
        "target": app_id.key(),
        "file": body.file,
        "restarted": was_active,
        "previous_dir": old,
    }))
}

#[utoipa::path(
    get,
    path = "/backups/{id}/{file}",
    tag = "Platform",
    operation_id = "download_platform_backup",
    params(("id" = String, Path), ("file" = String, Path)),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
)]
pub async fn download_backup(
    AxumPath((id, name)): AxumPath<(String, String)>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let app_id = TARGETS
        .iter()
        .find(|x| x.key() == id)
        .copied()
        .ok_or_else(|| bad(format!("未知备份目标：{id}")))?;
    if !valid_backup_name(&name) {
        return Err(bad("备份文件名非法"));
    }
    let path = target_backup_dir(app_id).join(&name);
    if !path.is_file() {
        return Err((StatusCode::NOT_FOUND, "备份文件不存在".to_string()));
    }
    let f =
        tokio::fs::File::open(&path).await.map_err(|e| internal(format!("打开备份失败：{e}")))?;
    let stream = ReaderStream::new(f);
    let mut resp = Response::new(Body::from_stream(stream));
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, header::HeaderValue::from_static("application/gzip"));
    let disposition = format!("attachment; filename=\"{name}\"");
    if let Ok(v) = header::HeaderValue::from_str(&disposition) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names_reject_traversal() {
        assert!(valid_backup_name("mihomo-123.tar.gz"));
        assert!(!valid_backup_name("../mihomo.tar.gz"));
        assert!(!valid_backup_name("mihomo.tar.gz/evil"));
        assert!(!valid_backup_name("mihomo.zip"));
    }
}
