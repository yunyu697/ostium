use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{Json, Router, extract::State, routing::get};
use landscape_common::VERSION;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// 部署校验用的版本指纹。
///
/// 挂在 `/api/version`，不需要 token：目的是让部署脚本一条请求就能确认
/// 「跑起来的二进制」和「web_root 里那份前端」是不是刚推上去的那一版，
/// 不必再人工比对文件大小、mtime 和 sha256sum。
#[derive(Clone)]
struct VersionCtx {
    web_root: PathBuf,
    started_at: u64,
}

#[derive(Serialize)]
pub struct VersionInfo {
    /// 二进制版本号（`Cargo.toml` 的 `version`）
    version: &'static str,
    /// 编译时的 git 短 sha，构建脚本没注入就是 `unknown`
    git: &'static str,
    /// 静态页自报的提交号（部署时写进 `<web_root>/web-git.txt`）。
    ///
    /// 为什么还要这一列：页面批次走 web-only 通道，二进制不重编，`git` 停在上一版，
    /// 静态页却前进了一版。只报 `git` 会让「界面到底换了没换」说不清。
    web_git: Option<String>,
    /// `web_root/index.html` 的 sha256；文件缺失时为 `null`
    web_index_sha256: Option<String>,
    /// 进程启动时刻（unix 秒），用来区分「刚重启」和「还在跑旧进程」
    started_at: u64,
}

pub fn get_version_paths(web_root: PathBuf) -> Router {
    Router::new()
        .route("/version", get(get_version))
        .with_state(Arc::new(VersionCtx { web_root, started_at: unix_now() }))
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn index_sha256(path: &Path) -> Option<String> {
    let bytes = tokio::fs::read(path).await.ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    // sha2 0.11 的 digest 是 hybrid-array，没有 LowerHex，手工转十六进制。
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    Some(hex)
}

async fn get_version(State(ctx): State<Arc<VersionCtx>>) -> Json<VersionInfo> {
    Json(VersionInfo {
        version: VERSION,
        git: option_env!("LANDSCAPE_GIT_SHA").unwrap_or("unknown"),
        web_git: web_git(&ctx.web_root.join("web-git.txt")).await,
        web_index_sha256: index_sha256(&ctx.web_root.join("index.html")).await,
        started_at: ctx.started_at,
    })
}

/// 读静态页写下的提交号；文件不存在、读不出或内容为空都按 `None` 处理（老部署没有这个文件）。
async fn web_git(path: &Path) -> Option<String> {
    let bytes = tokio::fs::read(path).await.ok()?;
    parse_web_git(&bytes)
}

/// 纯解析：去掉首尾空白，空串视为没有。抽出来是为了能单测「文件在但内容为空」这条
/// ——只按 `Option` 的 `Some("")` 处理，界面会出现一个空的前端版本号。
fn parse_web_git(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

#[cfg(test)]
mod tests {
    use super::parse_web_git;

    #[test]
    fn web_git_reads_trimmed_value() {
        assert_eq!(parse_web_git(b"47a3e2959\n").as_deref(), Some("47a3e2959"));
    }

    #[test]
    fn web_git_empty_or_blank_is_none() {
        assert_eq!(parse_web_git(b""), None);
        assert_eq!(parse_web_git(b"   \n\t"), None);
    }
}
