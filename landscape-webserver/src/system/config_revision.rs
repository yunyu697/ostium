use axum::{
    body::Body,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use landscape::sys_service::config_service::LandscapeConfigService;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::config::InitConfigError;
use landscape_common::database::error::DbError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path as FsPath, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiQuery, LandscapeApiResp};
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::system::config::{import_init_config_content, parse_and_validate_init_config};

const REVISION_DIR: &str = "config-revisions";
const MAX_REVISIONS: usize = 200;
const MAX_DIFF_LINES: usize = 4000;
const DEFAULT_REASON: &str = "manual";
static REV_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ConfigRevisionMeta {
    pub id: String,
    pub created_at: i64,
    pub reason: String,
    pub version: String,
    pub bytes: u64,
    pub sha256: String,
    pub lines: usize,
    #[serde(default)]
    pub current: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ConfigRevisionList {
    pub revisions: Vec<ConfigRevisionMeta>,
    pub current_id: Option<String>,
    pub max_revisions: usize,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ConfigRevisionDetail {
    pub meta: ConfigRevisionMeta,
    pub content: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ConfigRevisionDiffLine {
    /// `same`, `add` or `remove`.
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ConfigRevisionDiff {
    pub left_id: String,
    pub right_id: String,
    pub added: usize,
    pub removed: usize,
    pub truncated: bool,
    pub lines: Vec<ConfigRevisionDiffLine>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateConfigRevisionRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RestoreConfigRevisionResponse {
    pub staged: bool,
    pub restart_required: bool,
    pub filename: String,
    pub backup_id: String,
    pub version: String,
}

fn needs_baseline(revisions: &[ConfigRevisionMeta]) -> bool {
    revisions.is_empty()
}

fn revision_download_filename(meta: &ConfigRevisionMeta) -> String {
    format!("ostium_init_v{}_{}.toml", meta.version, meta.id)
}

#[utoipa::path(
    get,
    path = "/config/revisions",
    tag = "System Config",
    operation_id = "list_config_revisions",
    responses((status = 200, description = "Success", body = CommonApiResp<ConfigRevisionList>))
)]
async fn list_config_revisions(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
) -> LandscapeApiResult<ConfigRevisionList> {
    let revisions = list_revisions(&state.home_path)?;
    let current = current_revision_hash(&config).await?;

    if needs_baseline(&revisions) {
        // First visit: keep a baseline so users always have a restore point.
        let baseline = create_snapshot(&config, &state.home_path, "baseline").await?;
        let mut revisions = list_revisions(&state.home_path)?;
        if revisions.is_empty() {
            revisions.push(baseline);
        }
        let current_id = revisions.iter().find(|r| r.sha256 == current).map(|r| r.id.clone());
        for revision in revisions.iter_mut() {
            revision.current = current_id.as_deref() == Some(revision.id.as_str());
        }
        return LandscapeApiResp::success(ConfigRevisionList {
            revisions,
            current_id,
            max_revisions: MAX_REVISIONS,
        });
    }

    let current_id = revisions.iter().find(|r| r.sha256 == current).map(|r| r.id.clone());
    let mut revisions = revisions;
    for revision in revisions.iter_mut() {
        revision.current = current_id.as_deref() == Some(revision.id.as_str());
    }
    LandscapeApiResp::success(ConfigRevisionList {
        revisions,
        current_id,
        max_revisions: MAX_REVISIONS,
    })
}

#[utoipa::path(
    post,
    path = "/config/revisions",
    tag = "System Config",
    operation_id = "create_config_revision",
    request_body = CreateConfigRevisionRequest,
    responses(
        (status = 200, description = "Success", body = CommonApiResp<ConfigRevisionMeta>),
        (status = 400, description = "Invalid request")
    )
)]
async fn create_config_revision(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    axum::Json(payload): axum::Json<CreateConfigRevisionRequest>,
) -> LandscapeApiResult<ConfigRevisionMeta> {
    let reason = payload.reason.unwrap_or_else(|| DEFAULT_REASON.to_string());
    let meta = create_snapshot(&config, &state.home_path, &reason).await?;
    LandscapeApiResp::success(meta)
}

#[utoipa::path(
    get,
    path = "/config/revisions/{id}",
    tag = "System Config",
    operation_id = "get_config_revision",
    params(("id" = String, Path, description = "Revision id")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<ConfigRevisionDetail>),
        (status = 404, description = "Revision not found")
    )
)]
async fn get_config_revision(
    State(state): State<LandscapeApp>,
    Path(id): Path<String>,
) -> LandscapeApiResult<ConfigRevisionDetail> {
    let (meta, content) = read_revision(&state.home_path, &id)?;
    LandscapeApiResp::success(ConfigRevisionDetail { meta, content })
}

#[utoipa::path(
    get,
    path = "/config/revisions/{id}/download",
    tag = "System Config",
    operation_id = "download_config_revision",
    params(("id" = String, Path, description = "Revision id")),
    responses(
        (status = 200, description = "TOML attachment"),
        (status = 404, description = "Revision not found")
    )
)]
async fn download_config_revision(
    State(state): State<LandscapeApp>,
    Path(id): Path<String>,
) -> Result<Response, LandscapeApiError> {
    let (meta, content) = read_revision(&state.home_path, &id)?;
    let filename = revision_download_filename(&meta);
    let mut resp = Response::new(Body::from(content));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
            .map_err(|error| LandscapeApiError::ConfigRevisionInvalid(error.to_string()))?,
    );
    Ok(resp)
}

#[utoipa::path(
    get,
    path = "/config/revisions/{id}/diff",
    tag = "System Config",
    operation_id = "diff_config_revision",
    params(
        ("id" = String, Path, description = "Left revision id"),
        ("against" = Option<String>, Query, description = "Right revision id, defaults to current config")
    ),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<ConfigRevisionDiff>),
        (status = 404, description = "Revision not found")
    )
)]
async fn diff_config_revision(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    Path(id): Path<String>,
    ApiQuery(query): ApiQuery<DiffQuery>,
) -> LandscapeApiResult<ConfigRevisionDiff> {
    let (left_meta, left) = read_revision(&state.home_path, &id)?;
    let current_hash = current_revision_hash(&config).await?;
    let (right_id, right) = match query.against {
        Some(ref right_id) => {
            let (meta, content) = read_revision(&state.home_path, right_id)?;
            (meta.id, content)
        }
        None => ("current".to_string(), current_revision_content(&config).await?),
    };
    let (lines, added, removed, truncated) = diff_lines(&left, &right);
    let mut left_meta = left_meta;
    left_meta.current = left_meta.sha256 == current_hash;
    LandscapeApiResp::success(ConfigRevisionDiff {
        left_id: left_meta.id,
        right_id,
        added,
        removed,
        truncated,
        lines,
    })
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct DiffQuery {
    against: Option<String>,
}

#[utoipa::path(
    post,
    path = "/config/revisions/{id}/restore",
    tag = "System Config",
    operation_id = "restore_config_revision",
    params(("id" = String, Path, description = "Revision id")),
    responses(
        (status = 200, description = "Staged; restart required", body = CommonApiResp<RestoreConfigRevisionResponse>),
        (status = 400, description = "Revision invalid"),
        (status = 404, description = "Revision not found")
    )
)]
async fn restore_config_revision(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    Path(id): Path<String>,
) -> LandscapeApiResult<RestoreConfigRevisionResponse> {
    let (meta, content) = read_revision(&state.home_path, &id)?;
    // Validate before touching anything: a bad revision must not create junk backups.
    parse_and_validate_init_config(&content)?;
    // A restore must never lose the configuration currently running.
    let backup = create_snapshot(&config, &state.home_path, &format!("pre-restore {id}")).await?;
    let staged = import_init_config_content(&state.home_path, &content, false).await?;
    LandscapeApiResp::success(RestoreConfigRevisionResponse {
        staged: true,
        restart_required: true,
        filename: staged.filename.unwrap_or_else(|| landscape_common::INIT_FILE_NAME.to_string()),
        backup_id: backup.id,
        version: meta.version,
    })
}

pub fn get_config_revision_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(list_config_revisions, create_config_revision))
        .routes(routes!(get_config_revision))
        .routes(routes!(download_config_revision))
        .routes(routes!(diff_config_revision))
        .routes(routes!(restore_config_revision))
}

fn revision_dir(home: &FsPath) -> PathBuf {
    home.join(REVISION_DIR)
}

#[cfg(unix)]
fn restrict_mode(path: &FsPath, mode: u32) -> Result<(), LandscapeApiError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(DbError::from)?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict_mode(_path: &FsPath, _mode: u32) -> Result<(), LandscapeApiError> {
    Ok(())
}

fn safe_revision_id(id: &str) -> Result<&str, LandscapeApiError> {
    if id.is_empty() || id.len() > 96 {
        return Err(LandscapeApiError::ConfigRevisionInvalid(
            "revision id is empty or too long".into(),
        ));
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(LandscapeApiError::ConfigRevisionInvalid(
            "revision id may only contain letters, digits, '-' and '_'".into(),
        ));
    }
    Ok(id)
}

fn revision_paths(home: &FsPath, id: &str) -> Result<(PathBuf, PathBuf), LandscapeApiError> {
    let id = safe_revision_id(id)?;
    let dir = revision_dir(home);
    Ok((dir.join(format!("{id}.toml")), dir.join(format!("{id}.json"))))
}

fn new_revision_id() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let millis = now.as_millis();
    let seq = REV_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{millis}-{seq:04}")
}

fn sha256_hex(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn normalize_reason(reason: &str) -> String {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        DEFAULT_REASON.to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn read_meta(home: &FsPath, id: &str) -> Result<ConfigRevisionMeta, LandscapeApiError> {
    let (_, meta_path) = revision_paths(home, id)?;
    let content = fs::read_to_string(&meta_path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => LandscapeApiError::ConfigRevisionNotFound(id.to_string()),
        _ => LandscapeApiError::Database(DbError::from(e)),
    })?;
    let mut meta: ConfigRevisionMeta = serde_json::from_str(&content)
        .map_err(|e| LandscapeApiError::ConfigRevisionInvalid(e.to_string()))?;
    meta.id = id.to_string();
    Ok(meta)
}

pub(crate) fn read_revision(
    home: &FsPath,
    id: &str,
) -> Result<(ConfigRevisionMeta, String), LandscapeApiError> {
    let (content_path, _) = revision_paths(home, id)?;
    let meta = read_meta(home, id)?;
    let content = fs::read_to_string(&content_path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => LandscapeApiError::ConfigRevisionNotFound(id.to_string()),
        _ => LandscapeApiError::Database(DbError::from(e)),
    })?;
    Ok((meta, content))
}

fn list_revisions(home: &FsPath) -> Result<Vec<ConfigRevisionMeta>, LandscapeApiError> {
    let dir = revision_dir(home);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(LandscapeApiError::Database(DbError::from(e))),
    };
    let mut revisions = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        if path.extension().and_then(|v| v.to_str()) != Some("json") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|v| v.to_str()) else {
            continue;
        };
        if safe_revision_id(id).is_err() {
            continue;
        }
        if let Ok(meta) = read_meta(home, id) {
            revisions.push(meta);
        }
    }
    revisions.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    Ok(revisions)
}

async fn current_revision_content(
    config: &LandscapeConfigService,
) -> Result<String, LandscapeApiError> {
    let init = config.export_init_config().await?;
    toml::to_string(&init).map_err(InitConfigError::ExportSerialization).map_err(Into::into)
}

async fn current_revision_hash(
    config: &LandscapeConfigService,
) -> Result<String, LandscapeApiError> {
    Ok(sha256_hex(&current_revision_content(config).await?))
}
pub(crate) async fn create_snapshot(
    config: &LandscapeConfigService,
    home: &FsPath,
    reason: &str,
) -> Result<ConfigRevisionMeta, LandscapeApiError> {
    let init = config.export_init_config().await?;
    let version = init.version.clone();
    let content = toml::to_string(&init).map_err(InitConfigError::ExportSerialization)?;
    let meta = write_revision(home, &content, &version, reason)?;
    prune_revisions(home, MAX_REVISIONS)?;
    Ok(meta)
}

fn write_revision(
    home: &FsPath,
    content: &str,
    version: &str,
    reason: &str,
) -> Result<ConfigRevisionMeta, LandscapeApiError> {
    let dir = revision_dir(home);
    fs::create_dir_all(&dir).map_err(DbError::from)?;
    restrict_mode(&dir, 0o700)?;
    let id = new_revision_id();
    let (content_path, meta_path) = revision_paths(home, &id)?;
    let created_at =
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    let meta = ConfigRevisionMeta {
        id: id.clone(),
        created_at,
        reason: normalize_reason(reason),
        version: version.to_string(),
        bytes: content.len() as u64,
        sha256: sha256_hex(content),
        lines: content.lines().count(),
        current: false,
    };

    let mut temp = NamedTempFile::new_in(&dir).map_err(DbError::from)?;
    temp.write_all(content.as_bytes()).map_err(DbError::from)?;
    temp.as_file().sync_all().map_err(DbError::from)?;
    temp.persist(&content_path).map_err(|e| DbError::from(e.error))?;
    restrict_mode(&content_path, 0o600)?;

    let meta_json = serde_json::to_string_pretty(&meta).map_err(LandscapeApiError::JsonError)?;
    let mut temp = NamedTempFile::new_in(&dir).map_err(DbError::from)?;
    temp.write_all(meta_json.as_bytes()).map_err(DbError::from)?;
    temp.as_file().sync_all().map_err(DbError::from)?;
    temp.persist(&meta_path).map_err(|e| DbError::from(e.error))?;
    restrict_mode(&meta_path, 0o600)?;

    Ok(meta)
}

fn prune_revisions(home: &FsPath, max: usize) -> Result<(), LandscapeApiError> {
    let revisions = list_revisions(home)?;
    if revisions.len() <= max {
        return Ok(());
    }
    for meta in revisions.into_iter().skip(max) {
        let (content_path, meta_path) = revision_paths(home, &meta.id)?;
        let _ = fs::remove_file(content_path);
        let _ = fs::remove_file(meta_path);
    }
    Ok(())
}

fn diff_lines(left: &str, right: &str) -> (Vec<ConfigRevisionDiffLine>, usize, usize, bool) {
    let left_lines: Vec<&str> = left.lines().collect();
    let right_lines: Vec<&str> = right.lines().collect();
    if left_lines.len() > MAX_DIFF_LINES || right_lines.len() > MAX_DIFF_LINES {
        let mut lines = Vec::with_capacity(left_lines.len() + right_lines.len());
        for line in &left_lines {
            lines.push(ConfigRevisionDiffLine { kind: "remove".into(), text: line.to_string() });
        }
        for line in &right_lines {
            lines.push(ConfigRevisionDiffLine { kind: "add".into(), text: line.to_string() });
        }
        return (lines, right_lines.len(), left_lines.len(), true);
    }

    let n = left_lines.len();
    let m = right_lines.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if left_lines[i] == right_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut lines = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if left_lines[i] == right_lines[j] {
            lines.push(ConfigRevisionDiffLine { kind: "same".into(), text: left_lines[i].into() });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            lines
                .push(ConfigRevisionDiffLine { kind: "remove".into(), text: left_lines[i].into() });
            removed += 1;
            i += 1;
        } else {
            lines.push(ConfigRevisionDiffLine { kind: "add".into(), text: right_lines[j].into() });
            added += 1;
            j += 1;
        }
    }
    while i < n {
        lines.push(ConfigRevisionDiffLine { kind: "remove".into(), text: left_lines[i].into() });
        removed += 1;
        i += 1;
    }
    while j < m {
        lines.push(ConfigRevisionDiffLine { kind: "add".into(), text: right_lines[j].into() });
        added += 1;
        j += 1;
    }
    (lines, added, removed, false)
}

#[cfg(test)]
mod tests {
    use super::super::config::import_init_config_content;
    use super::{
        ConfigRevisionMeta, diff_lines, list_revisions, needs_baseline, read_revision,
        revision_download_filename, safe_revision_id, write_revision,
    };
    use landscape_common::{
        INIT_FILE_NAME, INIT_LOCK_FILE_NAME, LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME, VERSION,
    };

    const SOURCE: &str = include_str!("config_revision.rs");

    fn function_body(name: &str) -> &'static str {
        let marker = format!("async fn {name}(");
        let start = SOURCE.find(&marker).expect("handler must exist");
        let rest = &SOURCE[start..];
        let open = rest.find('{').expect("handler body must open");
        let mut depth = 0usize;
        for (offset, ch) in rest[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &rest[..open + offset + 1];
                    }
                }
                _ => {}
            }
        }
        panic!("handler body must close");
    }

    fn assert_order(haystack: &str, needles: &[&str]) {
        let mut cursor = 0usize;
        for needle in needles {
            let found = haystack[cursor..]
                .find(needle)
                .unwrap_or_else(|| panic!("missing ordered step: {needle}"));
            cursor += found + needle.len();
        }
    }

    fn sample_meta() -> ConfigRevisionMeta {
        ConfigRevisionMeta {
            id: "rev-1".into(),
            created_at: 0,
            reason: "manual".into(),
            version: "26.12.0".into(),
            bytes: 0,
            sha256: "a".repeat(64),
            lines: 1,
            current: false,
        }
    }

    #[test]
    fn revision_ids_reject_path_traversal() {
        assert!(safe_revision_id("../escape").is_err());
        assert!(safe_revision_id("rev/123").is_err());
        assert!(safe_revision_id("").is_err());
        assert!(safe_revision_id("20261218-001").is_ok());
    }

    /// AGENTS §11 硬句 R-8fa1c832：首访空列表才建 baseline，已有修订不重复创建。
    #[test]
    fn config_revision_baseline_is_created_only_when_list_is_empty() {
        assert!(needs_baseline(&[]));
        assert!(!needs_baseline(&[sample_meta()]));
        let body = function_body("list_config_revisions");
        let guard = body.find("if needs_baseline(&revisions) {").expect("baseline guard");
        let snapshot = body.find("create_snapshot").expect("baseline snapshot");
        assert!(snapshot > guard);
        assert_eq!(body.matches("create_snapshot").count(), 1);
    }

    /// AGENTS §11 硬句 R-8fa1c832：下载只读已有修订，不创建或改写任何文件。
    #[test]
    fn config_revision_download_is_read_only_attachment() {
        assert_eq!(revision_download_filename(&sample_meta()), "ostium_init_v26.12.0_rev-1.toml");
        let body = function_body("download_config_revision");
        assert!(body.contains("read_revision(&state.home_path, &id)?"));
        assert!(body.contains("revision_download_filename(&meta)"));
        assert!(body.contains("header::CONTENT_DISPOSITION"));
        assert!(body.contains("attachment; filename"));
        for forbidden in [
            "create_snapshot",
            "write_revision",
            "fs::",
            "remove_file",
            "import_init_config_content",
            "write_private",
        ] {
            assert!(!body.contains(forbidden), "download must stay read-only: {forbidden}");
        }

        let home = tempfile::tempdir().unwrap();
        let meta = write_revision(home.path(), "version = \"x\"\n", "x", "manual").unwrap();
        let before = list_revisions(home.path()).unwrap();
        let (_, content) = read_revision(home.path(), &meta.id).unwrap();
        assert_eq!(content, "version = \"x\"\n");
        let after = list_revisions(home.path()).unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(after.len(), before.len());
        assert_eq!(after[0].id, before[0].id);
        assert_eq!(after[0].sha256, before[0].sha256);
    }

    /// AGENTS §11 硬句 R-67cbaf06：恢复必须先校验，再拍 pre-restore 快照，最后写文件并清锁。
    #[test]
    fn config_revision_restore_orders_validate_backup_write() {
        let body = function_body("restore_config_revision");
        assert_order(
            body,
            &[
                "read_revision(&state.home_path, &id)?",
                "parse_and_validate_init_config(&content)?",
                "create_snapshot(&config, &state.home_path, &format!(\"pre-restore {id}\"))",
                "import_init_config_content(&state.home_path, &content, false).await?",
            ],
        );
    }

    #[test]
    fn diff_marks_add_and_remove_lines() {
        let (lines, added, removed, truncated) = diff_lines("a\nb\n", "a\nc\n");
        assert!(!truncated);
        assert_eq!((added, removed), (1, 1));
        assert!(lines.iter().any(|l| l.kind == "add" && l.text == "c"));
        assert!(lines.iter().any(|l| l.kind == "remove" && l.text == "b"));
    }

    #[test]
    fn snapshot_round_trips_with_metadata() {
        let home = tempfile::tempdir().unwrap();
        let meta = write_revision(home.path(), "version = \"test\"\n", "test", "manual").unwrap();
        assert_eq!(meta.sha256.len(), 64);
        assert!(meta.lines >= 1);
        let (read_meta, content) = read_revision(home.path(), &meta.id).unwrap();
        assert_eq!(read_meta.sha256, meta.sha256);
        assert_eq!(content, "version = \"test\"\n");
        let list = list_revisions(home.path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, meta.id);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(home.path().join("config-revisions"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(dir_mode & 0o777, 0o700);
            let file_mode = std::fs::metadata(
                home.path().join("config-revisions").join(format!("{}.toml", meta.id)),
            )
            .unwrap()
            .permissions()
            .mode();
            assert_eq!(file_mode & 0o777, 0o600);
        }
    }

    #[tokio::test]
    async fn restore_snapshot_is_staged_and_leaves_backup() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(INIT_FILE_NAME), "original").unwrap();
        std::fs::write(home.path().join(INIT_LOCK_FILE_NAME), "lock").unwrap();
        std::fs::write(home.path().join(LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME), "legacy lock")
            .unwrap();
        let source =
            write_revision(home.path(), &format!("version = \"{VERSION}\"\n"), VERSION, "source")
                .unwrap();

        let (meta, content) = read_revision(home.path(), &source.id).unwrap();
        assert_eq!(meta.id, source.id);
        import_init_config_content(home.path(), &content, false).await.unwrap();
        assert!(!home.path().join(INIT_LOCK_FILE_NAME).exists());
        assert!(!home.path().join(LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME).exists());
        let persisted = std::fs::read_to_string(home.path().join(INIT_FILE_NAME)).unwrap();
        assert!(persisted.contains(&format!("version = \"{VERSION}\"")));
    }

    #[test]
    fn list_ignores_corrupt_metadata() {
        let home = tempfile::tempdir().unwrap();
        let meta = write_revision(home.path(), "version = \"x\"\n", "x", "manual").unwrap();
        std::fs::write(home.path().join("config-revisions").join(format!("{}.json", meta.id)), "{")
            .unwrap();
        let list = list_revisions(home.path()).unwrap();
        assert!(list.is_empty());
    }
}
