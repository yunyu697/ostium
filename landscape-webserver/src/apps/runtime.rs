//! 应用的进程托管：下载二进制、写 systemd 单元、启停、回读状态、跑探测。
//!
//! 判断标准只有一条：**用户点一下「启用」之后，链路真的能用**。
//! 所以这里把「安装 → 起服务 → 探测 → 报告」串成一次动作，
//! 失败就当场说清楚卡在哪一步，而不是让用户去翻 journal。

use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use landscape_apps::AppId;
use landscape_apps::runtime::{self as rt, RuntimeSpec};
use landscape_common::args::LAND_HOME_PATH;
use serde_json::json;
use tokio::process::Command;
use tokio::sync::Mutex;

pub fn spec(id: AppId) -> RuntimeSpec {
    rt::spec(id)
}

pub fn app_dir(id: AppId) -> PathBuf {
    LAND_HOME_PATH.join("apps").join(id.key())
}

pub(crate) fn bin_dir(id: AppId) -> PathBuf {
    app_dir(id).join("bin")
}

pub(crate) fn bin_path(id: AppId) -> PathBuf {
    bin_dir(id).join(spec(id).binary)
}

fn unit_path(id: AppId) -> PathBuf {
    PathBuf::from("/etc/systemd/system").join(spec(id).service)
}

/// 让内核自己读一遍新写出来的配置，返回第一个错误（None = 通过）。
///
/// 这一步只回答「内核认不认这份文件」，不回答「这台机器能不能起」——
/// 所以它不能替代启动自检，但能在写盘当场就把坏配置拦下来，
/// 不至于先写坏、再重启、再靠人回滚（DP-07）。
/// 二进制还没装时不校验：允许用户先把配置配好，之后才启用。
pub async fn validate_config(id: AppId, config: &std::path::Path) -> Option<String> {
    let bin = bin_path(id);
    if !bin.is_file() {
        return None;
    }
    let cfg = config.to_string_lossy().to_string();
    let dir = app_dir(id).to_string_lossy().to_string();
    let bin_s = bin.to_string_lossy().to_string();
    let args: Vec<&str> = match id {
        AppId::Mihomo => vec!["-t", "-f", &cfg, "-d", &dir],
        AppId::SingBox => vec!["check", "-c", &cfg, "-D", &dir],
        _ => return None,
    };
    let (code, out, err) = match run_timeout(&bin_s, &args, 20).await {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    if code == 0 {
        return None;
    }
    // 内核的诊断都在 stdout / stderr 里，取最后几行就够定位，别整段塞给界面
    let raw = if err.trim().is_empty() { out } else { err };
    let tail: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let keep = tail.len().saturating_sub(4);
    Some(tail[keep..].join(" / "))
}

// ---------------------------------------------------------------- 命令执行

pub(crate) async fn run_timeout(
    program: &str,
    args: &[&str],
    secs: u64,
) -> Result<(i32, String, String), String> {
    let fut = Command::new(program).args(args).output();
    let out = tokio::time::timeout(Duration::from_secs(secs), fut)
        .await
        .map_err(|_| format!("{program} 执行超时（{secs}s）"))?
        .map_err(|e| format!("{program} 无法执行：{e}"))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

async fn run(program: &str, args: &[&str]) -> Result<(i32, String, String), String> {
    run_timeout(program, args, 60).await
}

/// 走 shell 的分支只用于解压这类固定字符串，路径全部由服务端拼，不拼用户输入。
pub(crate) async fn sh(script: &str) -> Result<(i32, String, String), String> {
    let fut = Command::new("sh").arg("-c").arg(script).output();
    let out = tokio::time::timeout(Duration::from_secs(180), fut)
        .await
        .map_err(|_| "解压超时".to_string())?
        .map_err(|e| format!("shell 无法执行：{e}"))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

// ---------------------------------------------------------------- 安装

/// 已装就跳过；没装就走各自的正规来路装一份。
///
/// GitHub 那两个交给 `kernel`：它会自动测速挑镜像、装完校验，
/// 因为这台机器上 GitHub 直连经常不通（实测有整分钟拿不到一个字节的时候）。
///
/// 两条不同于「文件存在」的判据：
/// - 文件在但跑不起来（被截断、架构不对）→ 当没装，重装一次。幂等不等于放着坏的不修。
/// - `force` → 不管现有文件好坏都重下一次，用于用户怀疑内核被改坏。
pub async fn ensure_binary(id: AppId, force: bool) -> Result<serde_json::Value, String> {
    let bin = bin_path(id);
    if !force
        && bin.is_file()
        && let Some(v) = binary_version(id).await
    {
        return Ok(json!({
            "installed": true,
            "skipped": true,
            "binary": bin,
            "version": v,
        }));
    }
    match id {
        AppId::Tailscale => install_tailscale(id, None).await,
        AppId::Zerotier => install_zerotier(id, None).await,
        _ => super::kernel::install_latest(id, force).await,
    }
}

/// 安装官方目录里指定的版本；版本不匹配就报错，不静默退回最新版。
pub async fn install_version(id: AppId, version: &str) -> Result<serde_json::Value, String> {
    match id {
        AppId::Tailscale => install_tailscale(id, Some(version)).await,
        AppId::Zerotier => install_zerotier(id, Some(version)).await,
        _ => Err("代理应用请走内核版本作业".into()),
    }
}

/// Tailscale 不走 GitHub，单独一条：从官方稳定版目录页里挑目标版本。
async fn install_tailscale(id: AppId, version: Option<&str>) -> Result<serde_json::Value, String> {
    let s = spec(id);
    let bin = bin_path(id);
    std::fs::create_dir_all(bin_dir(id)).map_err(|e| format!("创建目录失败：{e}"))?;
    let tmp = std::env::temp_dir().join(format!("landscape-app-{}", id.key()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("创建临时目录失败：{e}"))?;

    let arch = std::env::consts::ARCH;
    let html = curl_text("https://pkgs.tailscale.com/stable/", 30).await?;
    let list = rt::list_tailscale_tarballs(&html, arch);
    let (ver, url) = match version {
        Some(want) => list
            .into_iter()
            .find(|(v, _)| v == want)
            .ok_or_else(|| format!("Tailscale 官方目录里没有 {want}"))?,
        None => list
            .into_iter()
            .next()
            .ok_or_else(|| "Tailscale 下载页里没找到可用的 linux 包".to_string())?,
    };
    let pkg_file = tmp.join(format!("tailscale_{ver}.tgz"));

    let dest = pkg_file.to_string_lossy().to_string();
    let (code, _, err) =
        run_timeout("curl", &["-L", "--fail", "-s", "-S", "-o", &dest, &url], 300).await?;
    if code != 0 {
        return Err(format!("下载失败（curl {code}）：{}", err.trim()));
    }

    let bin_s = bin.to_string_lossy().to_string();
    let mut script = format!(
        "tar -xzf '{dest}' -C '{tmp}' && cp \"$(find '{tmp}' -type f -name '{binary}' -print -quit)\" '{bin_s}' && chmod +x '{bin_s}'",
        tmp = tmp.to_string_lossy(),
        binary = s.binary
    );
    if let Some(e) = s.extra_binary {
        let e_path = bin_dir(id).join(e).to_string_lossy().to_string();
        script.push_str(&format!(
            " && cp \"$(find '{}' -type f -name '{e}' -print -quit)\" '{e_path}' && chmod +x '{e_path}'",
            tmp.to_string_lossy()
        ));
    }
    let (code, _, err) = sh(&script).await?;
    if code != 0 || !bin.exists() {
        return Err(format!("解包失败：{}", err.trim()));
    }
    let _ = std::fs::remove_dir_all(&tmp);

    Ok(json!({
        "installed": true,
        "skipped": false,
        "binary": bin,
        "source": url,
        "version": binary_version(id).await,
    }))
}

/// ZeroTier 不走 GitHub：官方只发 Debian 包。解包取 `zerotier-one` 本体，
/// 再补一个 `zerotier-cli -> zerotier-one` 的符号链接（官方包也是这么装的）。
async fn install_zerotier(id: AppId, version: Option<&str>) -> Result<serde_json::Value, String> {
    let s = spec(id);
    let bin = bin_path(id);
    std::fs::create_dir_all(bin_dir(id)).map_err(|e| format!("创建目录失败：{e}"))?;
    let tmp = std::env::temp_dir().join(format!("landscape-app-{}", id.key()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("创建临时目录失败：{e}"))?;

    let arch = std::env::consts::ARCH;
    let html =
        curl_text("https://download.zerotier.com/debian/bookworm/pool/main/z/zerotier-one/", 30)
            .await?;
    let list = rt::list_zerotier_debs(&html, arch);
    let (ver, url) = match version {
        Some(want) => list
            .into_iter()
            .find(|(v, _)| v == want)
            .ok_or_else(|| format!("ZeroTier 官方包目录里没有 {want}"))?,
        None => list.into_iter().next().ok_or_else(|| {
            format!("ZeroTier 官方包目录里没找到 {arch} 的包（可能该架构还没发新版）")
        })?,
    };
    let deb = tmp.join(format!("zerotier-one_{ver}.deb"));

    let dest = deb.to_string_lossy().to_string();
    let (code, _, err) =
        run_timeout("curl", &["-L", "--fail", "-s", "-S", "-o", &dest, &url], 300).await?;
    if code != 0 {
        return Err(format!("下载失败（curl {code}）：{}", err.trim()));
    }

    let root = tmp.join("root");
    let bin_s = bin.to_string_lossy().to_string();
    let bin_dir_s = bin_dir(id).to_string_lossy().to_string();
    let script = format!(
        "set -e; rm -rf '{root}'; mkdir -p '{root}'; \
         dpkg-deb -x '{deb}' '{root}' 2>/dev/null || (cd '{root}' && ar x '{deb}' && tar -xf data.tar.*); \
         found=\"\" \
         && found=\"$(find '{root}' -type f -name '{binary}' -print -quit)\" \
         && cp \"$found\" '{bin_s}' \
         && chmod +x '{bin_s}' \
         && ln -sf '{binary}' '{bin_dir}/{cli}'",
        root = root.to_string_lossy(),
        deb = deb.to_string_lossy(),
        binary = s.binary,
        bin_s = bin_s,
        bin_dir = bin_dir_s,
        cli = s.extra_binary.unwrap_or("zerotier-cli"),
    );
    let (code, _, err) = sh(&script).await?;
    if code != 0 || !bin.exists() {
        return Err(format!(
            "解包失败：{}（ZeroTier 官方包依赖 libstdc++6 与 openssl，缺库时也会起不来）",
            err.trim()
        ));
    }
    let _ = std::fs::remove_dir_all(&tmp);

    Ok(json!({
        "installed": true,
        "skipped": false,
        "binary": bin,
        "source": url,
        "version": binary_version(id).await,
    }))
}

pub(crate) async fn curl_text(url: &str, secs: u64) -> Result<String, String> {
    let (code, out, err) =
        run_timeout("curl", &["-L", "-s", "-S", "-m", &secs.to_string(), url], secs + 5).await?;
    if code != 0 {
        return Err(format!("请求 {url} 失败（curl {code}）：{}", err.trim()));
    }
    Ok(out)
}

pub(crate) async fn binary_version(id: AppId) -> Option<String> {
    let bin = bin_path(id).to_string_lossy().to_string();
    let args: &[&str] = match id {
        AppId::Mihomo => &["-v"],
        AppId::SingBox => &["version"],
        AppId::Tailscale => &["--version"],
        AppId::Zerotier => &["-v"],
    };
    let (code, out, err) = run(&bin, args).await.ok()?;
    if code != 0 {
        return None;
    }
    rt::parse_version_line(&out).or_else(|| rt::parse_version_line(&err))
}

/// 应用更新检查：代理应用读 `kernel` 的版本缓存，Tailscale / ZeroTier 读官方包目录。
/// `refresh=false` 只读缓存，页面自动检查用它；手动点「检查更新」才传 `refresh=true`。
pub async fn check_update(id: AppId, refresh: bool) -> serde_json::Value {
    let installed = binary_version(id).await;
    if matches!(id, AppId::Tailscale | AppId::Zerotier) {
        return check_mesh_update(id, installed, refresh).await;
    }

    let info = super::kernel::info(id, refresh).await;
    let stable = info.get("stable");
    let pending = stable.and_then(|s| s.get("pending")).and_then(|v| v.as_bool()).unwrap_or(false);
    let latest = stable.and_then(|s| s.get("version")).and_then(|v| v.as_str()).map(str::to_string);
    let reason = stable
        .and_then(|s| s.get("error"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| info.get("reason").and_then(|v| v.as_str()).map(str::to_string));
    let update_available = match (&installed, &latest) {
        (Some(cur), Some(new)) => newer_version(new, cur),
        _ => false,
    };
    let mut versions: Vec<String> = Vec::new();
    for key in ["stable", "preview"] {
        if let Some(v) = info.get(key).and_then(|s| s.get("version")).and_then(|v| v.as_str())
            && !versions.iter().any(|x| x == v)
        {
            versions.push(v.to_string());
        }
    }
    json!({
        "supported": info.get("supported").and_then(|v| v.as_bool()).unwrap_or(false),
        "reason": reason,
        "installed": installed,
        "latest": latest,
        "update_available": update_available,
        "source": spec(id).github_repo.map(readable_update_source),
        "versions": versions,
        "pending": pending,
        "checked_at": now_secs(),
        "cached": !refresh,
    })
}

/// 更新源统一成用户能读懂的文案。后端继续用真实 URI 抓包，
/// 面板只负责告诉用户「这个版本是从哪里查到的」。
fn readable_update_source(source: &str) -> String {
    if source.contains("pkgs.tailscale.com") {
        return "Tailscale 官方软件源（pkgs.tailscale.com）".to_string();
    }
    if source.contains("download.zerotier.com") {
        return "ZeroTier 官方软件源（download.zerotier.com）".to_string();
    }
    if let Some(asset) = source.strip_prefix("github/") {
        return format!("GitHub 官方 Release（{asset}）");
    }
    if !source.starts_with("http") {
        return format!("GitHub Release（{source}）");
    }
    source.to_string()
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn update_cache_path(id: AppId) -> PathBuf {
    app_dir(id).join("update-check.json")
}

/// 盘上的更新检查结果。超过 6 小时视为过期，但仍是可回退的旧值。
fn read_update_cache(id: AppId) -> Option<serde_json::Value> {
    let raw = std::fs::read_to_string(update_cache_path(id)).ok()?;
    serde_json::from_str::<serde_json::Value>(&raw).ok()
}

fn write_update_cache(id: AppId, value: &serde_json::Value) {
    let path = update_cache_path(id);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, value.to_string()) {
        tracing::warn!(app = id.key(), "写更新检查缓存失败: {e}");
    }
}

/// 组网应用的更新检查。官方目录页只能看到版本号，没有通道、备份和上传，
/// 所以面板只保留「当前 / 最新 / 更新源 / 更新」四项。
async fn check_mesh_update(
    id: AppId,
    installed: Option<String>,
    refresh: bool,
) -> serde_json::Value {
    let cached = read_update_cache(id).filter(|c| c.get("installed").is_some());
    if !refresh && let Some(c) = &cached {
        let age =
            now_secs().saturating_sub(c.get("checked_at").and_then(|v| v.as_u64()).unwrap_or(0));
        if age < 6 * 3600 {
            let mut out = c.clone();
            out["cached"] = json!(true);
            out["cache_age_secs"] = json!(age);
            return out;
        }
    }

    let (latest, source, versions) = match id {
        AppId::Tailscale => {
            const URL: &str = "https://pkgs.tailscale.com/stable/";
            match curl_text(URL, 30).await {
                Ok(html) => {
                    let list = rt::list_tailscale_tarballs(&html, std::env::consts::ARCH);
                    let versions: Vec<String> = list.iter().map(|(v, _)| v.clone()).collect();
                    let latest = versions.first().cloned();
                    (latest, Some(URL), versions)
                }
                Err(e) => {
                    return cached.unwrap_or_else(|| {
                        json!({
                            "supported": false,
                            "reason": e,
                            "installed": installed,
                            "latest": null,
                            "update_available": false,
                            "source": readable_update_source(URL),
                            "versions": [],
                        })
                    });
                }
            }
        }
        AppId::Zerotier => {
            const URL: &str =
                "https://download.zerotier.com/debian/bookworm/pool/main/z/zerotier-one/";
            match curl_text(URL, 30).await {
                Ok(html) => {
                    let list = rt::list_zerotier_debs(&html, std::env::consts::ARCH);
                    let versions: Vec<String> = list.iter().map(|(v, _)| v.clone()).collect();
                    let latest = versions.first().cloned();
                    (latest, Some(URL), versions)
                }
                Err(e) => {
                    return cached.unwrap_or_else(|| {
                        json!({
                            "supported": false,
                            "reason": e,
                            "installed": installed,
                            "latest": null,
                            "update_available": false,
                            "source": readable_update_source(URL),
                            "versions": [],
                        })
                    });
                }
            }
        }
        _ => unreachable!(),
    };
    let update_available = match (&installed, &latest) {
        (Some(cur), Some(new)) => newer_version(new, cur),
        _ => false,
    };
    let out = json!({
        "supported": latest.is_some(),
        "installed": installed,
        "latest": latest,
        "update_available": update_available,
        "source": source.map(readable_update_source),
        "versions": versions,
        "pending": false,
        "checked_at": now_secs(),
        "cached": false,
    });
    if out.get("supported").and_then(|v| v.as_bool()).unwrap_or(false) {
        write_update_cache(id, &out);
    }
    out
}

/// 组网应用更新：停服务 → 下载并替换二进制 → 恢复原启停状态。
/// 代理应用的升级仍走 `kernel` 的后台作业（带镜像测速、出口复验与回滚），
/// 这里刻意不复制那一套，避免出现第二条升级链路。
pub async fn apply_update(id: AppId, version: Option<&str>) -> Result<serde_json::Value, String> {
    if !matches!(id, AppId::Tailscale | AppId::Zerotier) {
        return Err("代理应用请走内核升级作业".into());
    }
    static LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
    let _guard = LOCK.lock().await;

    let bin = bin_path(id);
    if !bin.is_file() {
        return Err("应用尚未安装，先在应用页安装".into());
    }
    let from = binary_version(id).await;
    let was_active = status(id).await.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
    let started = SystemTime::now();
    let backup = bin.with_file_name(format!("{}.bak-update-{}", spec(id).binary, now_secs()));
    std::fs::copy(&bin, &backup).map_err(|e| format!("备份当前二进制失败：{e}"))?;

    if was_active {
        stop(id).await?;
        // 给 systemd 一点时间真正收尸，否则覆盖运行中的可执行文件会 ETXTBSY。
        tokio::time::sleep(Duration::from_millis(600)).await;
    }

    let result = match match version {
        Some(v) => install_version(id, v).await,
        None => ensure_binary(id, true).await,
    } {
        Ok(_) => {
            let to = binary_version(id).await;
            let (restarted, restart_error) = if was_active {
                match start(id).await {
                    Ok(_) => (true, None),
                    Err(e) => (false, Some(e)),
                }
            } else {
                (false, None)
            };
            let downtime = started.elapsed().map(|d| d.as_millis() as u64).unwrap_or(0);
            Ok(json!({
                "ok": true,
                "from": from,
                "to": to,
                "downtime_ms": downtime,
                "restarted": restarted,
                "restart_error": restart_error,
                "binary": bin,
            }))
        }
        Err(e) => {
            let restore = std::fs::copy(&backup, &bin)
                .map(|_| ())
                .map_err(|err| format!("恢复旧二进制失败：{err}"));
            let restart = if was_active {
                start(id).await.map(|_| ()).map_err(|err| format!("恢复启动失败：{err}"))
            } else {
                Ok(())
            };
            let mut msg = e;
            if let Err(err) = restore {
                msg = format!("{msg}；{err}");
            }
            if let Err(err) = restart {
                msg = format!("{msg}；{err}");
            }
            Err(msg)
        }
    };

    match result {
        Ok(v) => {
            let _ = std::fs::remove_file(&backup);
            // 更新成功后清掉旧检查缓存，下一次自动检查按新版本重算。
            let _ = std::fs::remove_file(update_cache_path(id));
            Ok(v)
        }
        Err(e) => {
            write_update_cache(
                id,
                &json!({
                    "supported": false,
                    "reason": e,
                    "installed": binary_version(id).await,
                    "latest": null,
                    "update_available": false,
                    "checked_at": now_secs(),
                }),
            );
            Err(e)
        }
    }
}

/// 版本比较只认开头的数字段，`v1.2.3` / `1.2.3-rc1` / `1.2.3 ...` 都能对齐。
fn version_numbers(s: &str) -> Vec<u64> {
    let core: String = s
        .trim()
        .trim_start_matches('v')
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    core.split('.').filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect()
}

fn newer_version(latest: &str, installed: &str) -> bool {
    let a = version_numbers(latest);
    let b = version_numbers(installed);
    if a.is_empty() || b.is_empty() {
        return latest.trim() != installed.trim();
    }
    a > b
}

// ---------------------------------------------------------------- Tailscale 运行态

fn ts_cli() -> PathBuf {
    bin_dir(AppId::Tailscale).join("tailscale")
}

fn ts_socket() -> PathBuf {
    app_dir(AppId::Tailscale).join("tailscaled.sock")
}

/// 直接问刚起的 tailscaled，而不是读系统里那份可能不属于 Ostium 的状态。
async fn ts_json(args: &[&str]) -> Option<serde_json::Value> {
    let cli = ts_cli();
    if !cli.is_file() {
        return None;
    }
    let cli_s = cli.to_string_lossy().to_string();
    let socket_arg = format!("--socket={}", ts_socket().display());
    let mut argv: Vec<&str> = vec![socket_arg.as_str()];
    argv.extend(args.iter().copied());
    let (code, out, _) = run_timeout(&cli_s, &argv, 15).await.ok()?;
    if code != 0 {
        return None;
    }
    serde_json::from_str(out.trim()).ok()
}

fn ts_strings(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn ts_text(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn ts_bool(v: &serde_json::Value, key: &str) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(false)
}

/// 把 `tailscale status --json` 与 `debug prefs` 收敛成界面能直接用的形状。
fn ts_view(raw: &serde_json::Value, prefs: &serde_json::Value) -> serde_json::Value {
    let empty = serde_json::Value::Null;
    let this = raw.get("Self").unwrap_or(&empty);
    let user = raw
        .get("User")
        .and_then(|v| v.as_object())
        .and_then(|m| m.values().next())
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    // Tailscale 没有独立的「出口节点宣告」pref：宣告出口就是宣告 0.0.0.0/0 与 ::/0。
    // 界面上这两条不该混进「宣告子网」，否则用户会以为路由器在代理整个 IPv4 网段。
    let routes = ts_strings(prefs.get("AdvertiseRoutes").unwrap_or(&empty));
    let advertise_exit = routes.iter().any(|r| r == "0.0.0.0/0" || r == "::/0");
    let subnets: Vec<String> = routes
        .iter()
        .filter(|r| r.as_str() != "0.0.0.0/0" && r.as_str() != "::/0")
        .cloned()
        .collect();

    let mut peers: Vec<serde_json::Value> = raw
        .get("Peer")
        .and_then(|v| v.as_object())
        .map(|m| {
            m.values()
                .map(|p| {
                    json!({
                        "id": ts_text(p, "ID"),
                        "hostname": ts_text(p, "HostName"),
                        "dns_name": ts_text(p, "DNSName"),
                        "os": ts_text(p, "OS"),
                        "ips": ts_strings(p.get("TailscaleIPs").unwrap_or(&empty)),
                        "online": ts_bool(p, "Online"),
                        "exit_node": ts_bool(p, "ExitNode"),
                        "exit_node_option": ts_bool(p, "ExitNodeOption"),
                        "relay": ts_text(p, "Relay"),
                        "cur_addr": ts_text(p, "CurAddr"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // 在线的排前面；同组按主机名，刷新时顺序不乱跳。
    peers.sort_by(|a, b| {
        let ao = b["online"].as_bool().unwrap_or(false);
        let bo = a["online"].as_bool().unwrap_or(false);
        ao.cmp(&bo).then_with(|| {
            a["hostname"].as_str().unwrap_or("").cmp(b["hostname"].as_str().unwrap_or(""))
        })
    });

    let peer_count = peers.len();
    let online_peers = peers.iter().filter(|p| p["online"] == true).count();
    let exit_id = ts_text(prefs, "ExitNodeID");
    let exit_name = if exit_id.is_empty() {
        String::new()
    } else {
        peers
            .iter()
            .find(|p| p["id"].as_str() == Some(exit_id.as_str()))
            .map(|p| p["hostname"].as_str().unwrap_or("").to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| exit_id.clone())
    };

    json!({
        "available": true,
        "backend_state": ts_text(raw, "BackendState"),
        "auth_url": ts_text(raw, "AuthURL"),
        "device": {
            "hostname": ts_text(this, "HostName"),
            "dns_name": ts_text(this, "DNSName"),
            "os": ts_text(this, "OS"),
            "ips": ts_strings(this.get("TailscaleIPs").unwrap_or(&empty)),
            "relay": ts_text(this, "Relay"),
            "online": ts_bool(this, "Online"),
        },
        "account": {
            "login_name": ts_text(&user, "LoginName"),
            "display_name": ts_text(&user, "DisplayName"),
        },
        "peers": peers,
        "peer_count": peer_count,
        "online_peers": online_peers,
        "exit_node": exit_name,
        "prefs": {
            "route_all": ts_bool(prefs, "RouteAll"),
            "exit_node_id": exit_id,
            "advertise_routes": subnets,
            "advertise_exit_node": advertise_exit,
            "accept_routes": ts_bool(prefs, "RouteAll"),
            "accept_dns": ts_bool(prefs, "CorpDNS"),
            "ssh": ts_bool(prefs, "RunSSH"),
        },
    })
}

pub async fn tailscale_snapshot() -> serde_json::Value {
    // 未安装/读不到时也返回同一张形状：界面只按字段读，不需要每种状态再分一次空值。
    let blank = |state: &str, err: &str| {
        json!({
            "available": false,
            "backend_state": state,
            "auth_url": "",
            "error": err,
            "device": { "hostname": "", "dns_name": "", "os": "", "ips": [], "relay": "", "online": false },
            "account": { "login_name": "", "display_name": "" },
            "peers": [],
            "peer_count": 0,
            "online_peers": 0,
            "exit_node": "",
            "tailnets": [],
            "active_tailnet": null,
            "prefs": {
                "route_all": false,
                "exit_node_id": "",
                "advertise_routes": [],
                "advertise_exit_node": false,
                "accept_routes": false,
                "accept_dns": false,
                "ssh": false,
            },
        })
    };
    if !ts_cli().is_file() {
        return blank("NotInstalled", "Tailscale 还没安装");
    }
    let Some(raw) = ts_json(&["status", "--json"]).await else {
        return blank("Unreachable", "读不到 tailscaled 状态；它可能没启动，或 socket 不可用。");
    };
    let prefs = ts_json(&["debug", "prefs"]).await.unwrap_or(serde_json::Value::Null);
    let tailnets = ts_json(&["switch", "--list", "--json"]).await;
    let mut view = ts_view(&raw, &prefs);
    view["tailnets"] = json!(tailnets_view(tailnets.as_ref()));
    view["active_tailnet"] = active_tailnet(tailnets.as_ref());
    view
}

fn tailnets_view(tailnets: Option<&serde_json::Value>) -> Vec<serde_json::Value> {
    tailnets
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .map(|t| {
            json!({
                "id": ts_text(&t, "id"),
                "nickname": ts_text(&t, "nickname"),
                "tailnet": ts_text(&t, "tailnet"),
                "account": ts_text(&t, "account"),
                "selected": ts_bool(&t, "selected"),
            })
        })
        .collect()
}

fn active_tailnet(tailnets: Option<&serde_json::Value>) -> serde_json::Value {
    tailnets
        .and_then(|v| v.as_array())
        .and_then(|a| a.iter().find(|t| ts_bool(t, "selected")))
        .map(|t| json!(ts_text(t, "id")))
        .unwrap_or(serde_json::Value::Null)
}

// ---------------------------------------------------------------- ZeroTier 运行态

fn zt_cli() -> PathBuf {
    bin_dir(AppId::Zerotier).join("zerotier-cli")
}

fn zt_profile() -> landscape_apps::ZerotierProfile {
    std::fs::read_to_string(app_dir(AppId::Zerotier).join("profile.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

async fn zt_run(args: &[&str], secs: u64) -> Result<(i32, String, String), String> {
    let cli = zt_cli();
    if !cli.is_file() {
        return Err("ZeroTier 还没安装".into());
    }
    let home = format!("-D{}", app_dir(AppId::Zerotier).display());
    let mut argv: Vec<&str> = vec![home.as_str()];
    argv.extend(args.iter().copied());
    run_timeout(&cli.to_string_lossy(), &argv, secs).await
}

async fn zt_json(args: &[&str]) -> Option<serde_json::Value> {
    let (code, out, _) = zt_run(args, 15).await.ok()?;
    if code != 0 {
        return None;
    }
    serde_json::from_str(out.trim()).ok()
}

fn zt_text(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// 缺字段返回 null，不能拿 0 冒充「MTU 0」或「延迟 0 ms」。
fn zt_opt_u64(v: &serde_json::Value, key: &str) -> Option<u64> {
    v.get(key).and_then(|x| x.as_u64())
}

fn zerotier_network_row(n: &serde_json::Value) -> serde_json::Value {
    let assigned: Vec<String> = n
        .get("assignedAddresses")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    json!({
        "nwid": zt_text(n, "nwid"),
        "name": zt_text(n, "name"),
        "status": zt_text(n, "status"),
        "type": zt_text(n, "type"),
        "assigned": assigned,
        "mac": zt_text(n, "mac"),
        "device": zt_text(n, "portDeviceName"),
        "mtu": zt_opt_u64(n, "mtu"),
        "dhcp": n.get("dhcp").and_then(|x| x.as_bool()).unwrap_or(false),
    })
}

pub async fn zerotier_snapshot() -> serde_json::Value {
    let profile = zt_profile();
    // 未安装/读不到时也返回同一张形状：界面只按字段读，不需要每种状态再分一次空值。
    let blank = |state: &str, err: &str| {
        json!({
            "available": false,
            "backend_state": state,
            "error": err,
            "node_id": "",
            "online": false,
            "version": "",
            "primary_port": profile.port(),
            "tcp_fallback": false,
            "networks": [],
            "network_count": 0,
            "authorized_count": 0,
            "peers": [],
            "peer_count": 0,
            "direct_peers": 0,
        })
    };
    if !zt_cli().is_file() {
        return blank("NotInstalled", "ZeroTier 还没安装");
    }
    let Some(info) = zt_json(&["-j", "info"]).await else {
        return blank(
            "Unreachable",
            "读不到 zerotier-one 状态；它可能没启动，或控制端口/工作目录不可用。",
        );
    };

    let networks: Vec<serde_json::Value> = zt_json(&["-j", "listnetworks"])
        .await
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .map(|n| zerotier_network_row(&n))
        .collect();

    let peers: Vec<serde_json::Value> = zt_json(&["-j", "listpeers"])
        .await
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .take(200)
        .map(|p| {
            let paths = p.get("paths").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let best = paths
                .iter()
                .find(|x| x.get("preferred").and_then(|b| b.as_bool()).unwrap_or(false))
                .or_else(|| paths.first());
            let path = best.map(|x| zt_text(x, "address")).unwrap_or_default();
            let direct = best
                .map(|x| {
                    matches!(
                        zt_text(x, "type").to_ascii_lowercase().as_str(),
                        "direct" | "lan" | "p2p"
                    )
                })
                .unwrap_or(false);
            json!({
                "address": zt_text(&p, "address"),
                "role": zt_text(&p, "role"),
                "version": zt_text(&p, "version"),
                "latency": zt_opt_u64(&p, "latency"),
                "direct": direct,
                "tunneled": p.get("tunneled").and_then(|x| x.as_bool()).unwrap_or(false),
                "path": path,
            })
        })
        .collect();

    let online = info.get("online").and_then(|x| x.as_bool()).unwrap_or(false);
    let authorized_count = networks.iter().filter(|n| zt_text(n, "status") == "OK").count();
    json!({
        "available": true,
        "backend_state": if online { "Online" } else { "Offline" },
        "error": "",
        "node_id": zt_text(&info, "address"),
        "online": online,
        "version": zt_text(&info, "version"),
        "primary_port": profile.port(),
        "tcp_fallback": info.get("tcpFallbackActive").and_then(|x| x.as_bool()).unwrap_or(false),
        "network_count": networks.len(),
        "authorized_count": authorized_count,
        "peer_count": peers.len(),
        "direct_peers": peers.iter().filter(|p| p["direct"].as_bool().unwrap_or(false)).count(),
        "networks": networks,
        "peers": peers,
    })
}

/// 等控制面能读；刚 restart 的一两秒里 CLI 会连不上。
async fn wait_zerotier_ready(secs: u64) -> bool {
    for _ in 0..(secs * 2) {
        if zt_json(&["-j", "info"]).await.is_some() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    false
}

/// 按 profile 对账网络：清单外退出、清单内加入，并把四个开关显式写一遍。
///
/// 不只看 `join` 的返回码：私有网络加入后 `status` 仍是
/// `REQUESTING_CONFIGURATION`，真正可用要等 ZeroTier Central 授权。
pub async fn zerotier_sync() -> Result<serde_json::Value, String> {
    if !wait_zerotier_ready(20).await {
        return Err("守护进程没准备好：读不到 zerotier-cli info，先看日志/端口占用。".into());
    }
    let profile = zt_profile();
    let (desired, mut warnings) = profile.normalized_networks();
    let current: Vec<String> = zt_json(&["-j", "listnetworks"])
        .await
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|n| zt_text(n, "nwid"))
        .filter(|s| !s.is_empty())
        .collect();

    let mut joined = vec![];
    let mut left = vec![];
    let (to_join, to_leave) = landscape_apps::zerotier::sync_diff(&desired, &current);
    for nwid in &to_leave {
        match zt_run(&["leave", nwid], 20).await {
            Ok((0, _, _)) => left.push(nwid.clone()),
            Ok((code, out, err)) => warnings.push(format!(
                "退出网络 {nwid} 失败（{code}）：{}",
                if err.trim().is_empty() { out.trim() } else { err.trim() }
            )),
            Err(e) => warnings.push(format!("退出网络 {nwid} 失败：{e}")),
        }
    }
    for nwid in &to_join {
        match zt_run(&["join", nwid], 30).await {
            Ok((0, _, _)) => joined.push(nwid.clone()),
            Ok((code, out, err)) => warnings.push(format!(
                "加入网络 {nwid} 失败（{code}）：{}",
                if err.trim().is_empty() { out.trim() } else { err.trim() }
            )),
            Err(e) => warnings.push(format!("加入网络 {nwid} 失败：{e}")),
        }
    }

    // 新加入的网络要等它落到 listnetworks 才认 set；先留一个很短的窗口。
    if !joined.is_empty() {
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    for nwid in &desired {
        for (key, on) in [
            ("allowManaged", true),
            ("allowGlobal", profile.allow_global),
            ("allowDefault", profile.allow_default_route),
            ("allowDNS", profile.allow_dns),
        ] {
            let value = format!("{key}={}", u8::from(on));
            if let Ok((code, out, err)) = zt_run(&["set", nwid, &value], 15).await
                && code != 0
            {
                warnings.push(format!(
                    "设置 {nwid} {key} 失败（{code}）：{}",
                    if err.trim().is_empty() { out.trim() } else { err.trim() }
                ));
            }
        }
    }

    let snapshot = zerotier_snapshot().await;
    for n in snapshot["networks"].as_array().into_iter().flatten() {
        if zt_text(n, "status") != "OK" {
            warnings.push(format!(
                "网络 {} 当前状态是 {}；私有网络需要在 ZeroTier Central 授权节点 {}。",
                zt_text(n, "nwid"),
                zt_text(n, "status"),
                snapshot["node_id"].as_str().unwrap_or("—")
            ));
        }
    }
    warnings.sort();
    warnings.dedup();

    Ok(json!({
        "joined": joined,
        "left": left,
        "warnings": warnings,
        "networks": snapshot["networks"],
        "node_id": snapshot["node_id"],
    }))
}

/// 单元里的启动参数：只有 ZeroTier 需要从 profile 现算端口。
async fn start_args(id: AppId) -> String {
    if id == AppId::Zerotier {
        // 位置参数才是 zerotier-one 真正的工作目录；systemd 的
        // WorkingDirectory 不会改它的 home，缺这个参数会去
        // /var/lib/zerotier-one 和系统包抢状态。
        zt_profile().start_args(&app_dir(id).to_string_lossy())
    } else {
        spec(id).start_args.to_string()
    }
}

// ---------------------------------------------------------------- 状态

pub(crate) async fn tcp_ok(host: &str, port: u16) -> bool {
    let addr = format!("{host}:{port}");
    matches!(
        tokio::time::timeout(Duration::from_millis(1200), tokio::net::TcpStream::connect(&addr))
            .await,
        Ok(Ok(_))
    )
}

/// 同步版端口探测。镜像测速要在组装候选列表时当场判断，那里不在 async 上下文里。
pub(crate) fn tcp_ok_blocking(host: &str, port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
    let Ok(mut addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    let Some(addr): Option<SocketAddr> = addrs.next() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok()
}

/// 从 `systemctl show` 的 `Key=Value` 行里取资源计数。
///
/// 单位保持内核/ systemd 的原值：CPU 是纳秒、内存是字节。界面自己决定
/// 怎么缩写，后端不替它四舍五入——否则同一份数据在两处会算出不同结果。
/// systemd 对未设置的属性会输出 `[not set]`，清空后按 `None` 处理。
fn parse_resource_props(raw: &str) -> (Option<u64>, Option<u64>, Option<u64>) {
    let mut memory = None;
    let mut cpu = None;
    let mut entered = None;
    for line in raw.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Ok(n) = value.trim().parse::<u64>() else {
            continue;
        };
        match key.trim() {
            // 无限制的 cgroup 会给出 u64::MAX，这个数不是实际占用。
            "MemoryCurrent" if n < (1u64 << 60) => memory = Some(n),
            "CPUUsageNSec" => cpu = Some(n),
            "ActiveEnterTimestampMonotonic" if n > 0 => entered = Some(n),
            _ => {}
        }
    }
    (cpu, memory, entered)
}

/// 应用运行态资源。只有 active 才去问 systemd；停用的服务没有可读的
/// cgroup 计数，不去多跑一次命令。
async fn resource_snapshot(id: AppId, active: bool) -> serde_json::Value {
    if !active {
        return json!({
            "cpu_nsec": null,
            "memory_bytes": null,
            "uptime_secs": null,
        });
    }
    let s = spec(id);
    let out = run(
        "systemctl",
        &[
            "show",
            s.service,
            "-p",
            "MemoryCurrent",
            "-p",
            "CPUUsageNSec",
            "-p",
            "ActiveEnterTimestampMonotonic",
        ],
    )
    .await
    .map(|(_, out, _)| out)
    .unwrap_or_default();
    let (cpu, memory, entered) = parse_resource_props(&out);
    // systemd 给的是开机以来的单调微秒；用 /proc/uptime 换算成“已运行多久”。
    let uptime_secs = entered.and_then(|usec| {
        let proc_uptime: f64 = std::fs::read_to_string("/proc/uptime")
            .ok()?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        let secs = proc_uptime - (usec as f64 / 1_000_000.0);
        (secs >= 0.0).then_some(secs as u64)
    });
    json!({
        "cpu_nsec": cpu,
        "memory_bytes": memory,
        "uptime_secs": uptime_secs,
    })
}

pub async fn status(id: AppId) -> serde_json::Value {
    let s = spec(id);
    let bin = bin_path(id);
    let installed = bin.is_file();
    let (_, active_out, _) = run("systemctl", &["is-active", s.service]).await.unwrap_or((
        -1,
        String::new(),
        String::new(),
    ));
    let active = rt::parse_active(&active_out);
    let (_, enabled_out, _) = run("systemctl", &["is-enabled", s.service]).await.unwrap_or((
        -1,
        String::new(),
        String::new(),
    ));
    let enabled = enabled_out.trim() == "enabled";
    let listening = match s.listen {
        Some((h, p)) => tcp_ok(h, p).await,
        None => false,
    };
    let version = if installed { binary_version(id).await } else { None };
    let mut out = json!({
        "kind": id.key(),
        "service": s.service,
        "installed": installed,
        // 文件在 ≠ 能用：截断的内核也能 exists()，靠这个字段把「假已装」暴露出来
        "binary_ok": version.is_some(),
        "binary": bin,
        "version": version,
        "active": active,
        "enabled": enabled,
        "listening": listening,
        "listen": s.listen.map(|(h, p)| format!("{h}:{p}")),
        "resource": resource_snapshot(id, active).await,
    });
    // Tailscale 没有监听端口，界面真正要看的是「登录到哪、有哪些节点、出口是谁」。
    if id == AppId::Tailscale {
        out["tailscale"] = tailscale_snapshot().await;
    }
    // ZeroTier 的控制口由 profile 决定，`spec.listen` 是常量，不能拿来判活。
    if id == AppId::Zerotier {
        let mut zt = zerotier_snapshot().await;
        // CLI 读不到有两种原因：服务没跑，或跑着但控制面坏。前者该说「未运行」，
        // 不是「不可达」——不然用户会去查端口而不是先点启动。
        if !active && zt["backend_state"] == "Unreachable" {
            zt["backend_state"] = json!("Offline");
            zt["error"] = json!("ZeroTier 服务未运行。");
        }
        out["listening"] = json!(active && zt["available"].as_bool().unwrap_or(false));
        out["listen"] = json!(format!("127.0.0.1:{}", zt_profile().port()));
        out["zerotier"] = zt;
    }
    out
}

/// 端口起来之前不算启动成功，最多等 `secs` 秒。
pub(crate) async fn wait_listening(id: AppId, secs: u64) -> bool {
    let Some((h, p)) = spec(id).listen else {
        tokio::time::sleep(Duration::from_secs(2)).await;
        return true;
    };
    for _ in 0..(secs * 2) {
        if tcp_ok(h, p).await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    false
}

/// 控制端口预检：只认「真有人在听」，不用 bind 试探。
/// bind 会把刚停掉的 TIME_WAIT 连接也算成占用，用户改完端口立刻启动就会被
/// 误判成冲突；这里直接看 `/proc/net/{tcp,udp}` 的本地地址与状态。
pub(crate) fn zt_port_free(port: u16) -> Result<(), String> {
    let hex = format!("{port:04X}");
    let checks = [
        ("/proc/net/tcp", true),
        ("/proc/net/tcp6", true),
        ("/proc/net/udp", false),
        ("/proc/net/udp6", false),
    ];
    for (file, tcp) in checks {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        for line in text.lines().skip(1) {
            let mut fields = line.split_whitespace();
            let Some(local) = fields.nth(1) else { continue };
            let Some((_, p)) = local.rsplit_once(':') else {
                continue;
            };
            if !p.eq_ignore_ascii_case(&hex) {
                continue;
            }
            // tcp 只看 LISTEN(0A)；udp 表里出现就是已绑定。
            let state = fields.nth(1).unwrap_or("");
            let listening = !tcp || state.eq_ignore_ascii_case("0A");
            if listening {
                return Err(format!(
                    "控制端口 {port}/{} 已被占用（{file}）",
                    if tcp { "tcp" } else { "udp" }
                ));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- 启停

/// 写单元 → reload → enable → restart，并等端口真的在听。
pub async fn start(id: AppId) -> Result<serde_json::Value, String> {
    let s = spec(id);
    let dir = app_dir(id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
    // 列表里点「启动」时二进制可能还没装（尤其 Tailscale / ZeroTier 首次使用）。
    // 以前只有 enable/activate 会补装，直接 start 会写出一份指向不存在文件的 unit，
    // 然后 systemd 203/EXEC。这里统一补齐，安装失败就把真实原因带回去。
    if !bin_path(id).is_file() {
        ensure_binary(id, false).await?;
    }
    if id == AppId::Zerotier {
        let (_, active, _) = run("systemctl", &["is-active", s.service]).await.unwrap_or((
            -1,
            String::new(),
            String::new(),
        ));
        if !rt::parse_active(&active) {
            zt_port_free(zt_profile().port())?;
        }
    }
    let unit = rt::unit_file_with_args(&s, &dir.to_string_lossy(), &start_args(id).await);
    let unit_file_path = unit_path(id);
    std::fs::write(&unit_file_path, unit)
        .map_err(|e| format!("写 {} 失败：{e}", unit_file_path.display()))?;

    let svc = s.service;
    let (code, _, err) = run("systemctl", &["daemon-reload"]).await?;
    if code != 0 {
        return Err(format!("daemon-reload 失败：{}", err.trim()));
    }
    let (_, _, _) = run("systemctl", &["enable", svc]).await?;
    let (code, _, err) = run("systemctl", &["restart", svc]).await?;
    if code != 0 {
        return Err(format!("启动失败：{}", err.trim()));
    }
    // ZeroTier 的「在听」不是 TCP 探测，而是 CLI 能读到 info。
    let listening = if id == AppId::Zerotier {
        wait_zerotier_ready(20).await
    } else {
        // 首次启动要下 GeoSite.dat / MMDB，实测 24 秒左右，这里给足 60 秒。
        wait_listening(id, 60).await
    };
    if !listening {
        let st = status(id).await;
        if !st["active"].as_bool().unwrap_or(false) {
            let tail = logs(id, 20).await;
            return Err(format!("服务没起来，通常是配置有错。最近日志：\n{tail}"));
        }
        if id == AppId::Zerotier {
            let tail = logs(id, 20).await;
            return Err(format!(
                "守护进程在跑，但控制端口 {} 读不到状态（端口可能被别的东西占了）。最近日志：\n{tail}",
                zt_profile().port()
            ));
        }
    }
    // Tailscale 还差最后一步：真正登录。命令是 argv 形式，不经 shell。
    // 登录属于「跑起来」的一部分，所以放在 start 里，而不是启用时。
    let login = if id == AppId::Tailscale {
        Some(match tailscale_login().await {
            Ok(v) => v,
            Err(e) => json!({ "ok": false, "detail": e }),
        })
    } else {
        None
    };
    // ZeroTier 跑起来后还要按 profile 对账网络；失败不推翻「进程已起」，
    // 但必须把原因回给界面，否则用户只看到「已启动」却一个网络都没有。
    let zerotier = if id == AppId::Zerotier {
        Some(match zerotier_sync().await {
            Ok(v) => v,
            Err(e) => json!({ "joined": [], "left": [], "warnings": [e] }),
        })
    } else {
        None
    };
    Ok(json!({
        "started": true,
        "listening": listening,
        "login": login,
        "zerotier": zerotier,
    }))
}

pub async fn stop(id: AppId) -> Result<serde_json::Value, String> {
    let (code, _, err) = run("systemctl", &["stop", spec(id).service]).await?;
    if code != 0 {
        return Err(format!("停止失败：{}", err.trim()));
    }
    Ok(json!({ "stopped": true }))
}

pub async fn disable(id: AppId) -> Result<serde_json::Value, String> {
    let (code, _, err) = run("systemctl", &["disable", "--now", spec(id).service]).await?;
    if code != 0 {
        return Err(format!("关闭失败：{}", err.trim()));
    }
    Ok(json!({ "disabled": true }))
}

pub async fn logs(id: AppId, lines: usize) -> String {
    let n = format!("-n{lines}");
    let (_, out, _) = run("journalctl", &["-u", spec(id).service, &n, "--no-pager", "-o", "cat"])
        .await
        .unwrap_or((-1, String::new(), String::new()));
    out
}

// ---------------------------------------------------------------- 探测

/// 通过代理访问一个地址，返回 (是否成功, 细节, 毫秒)。
async fn curl_via_proxy(port: u16, url: &str) -> (bool, String, u64) {
    let proxy = format!("http://127.0.0.1:{port}");
    let fmt = "\n__META__%{http_code} %{time_total}";
    let (code, out, err) = run_timeout(
        "curl",
        &["-s", "-m", "10", "-x", &proxy, "-w", fmt, url],
        "15".parse::<u64>().unwrap_or(15),
    )
    .await
    .unwrap_or((-1, String::new(), String::new()));

    let (body, meta) = match out.rsplit_once("__META__") {
        Some((b, m)) => (b.trim().to_string(), m.trim().to_string()),
        None => (out.trim().to_string(), String::new()),
    };
    let mut parts = meta.split_whitespace();
    let http: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let secs: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let ok = code == 0 && http != 0 && http < 400;
    let ms = (secs * 1000.0).round() as u64;
    let detail = if ok {
        format!("HTTP {http} · {ms} ms")
    } else if code != 0 {
        format!("失败：{}", err.lines().next().unwrap_or("连接不上代理").trim())
    } else {
        format!("HTTP {http}")
    };
    let _ = body;
    (ok, detail, ms)
}

/// 跑完一个应用声明的全部探测。`running` 为假时直接给出明确的失败原因。
pub async fn probes(id: AppId) -> Vec<serde_json::Value> {
    let s = spec(id);
    let defs = rt::probe_defs(id);
    let st = status(id).await;
    let active = st["active"].as_bool().unwrap_or(false);

    // ZeroTier 的探测不是「端口在听」：进程活着不代表连上了根节点，
    // 也不代表网络已授权。三项分别回答，避免一个绿灯掩盖另外两个失败。
    if id == AppId::Zerotier {
        let zt = zerotier_snapshot().await;
        let online = zt["online"].as_bool().unwrap_or(false);
        let net_count = zt["network_count"].as_u64().unwrap_or(0);
        let auth = zt["authorized_count"].as_u64().unwrap_or(0);
        return vec![
            json!({
                "key": "daemon", "label": "守护进程在跑", "ok": active,
                "detail": if active { "systemd 在跑" } else { "服务未运行" },
            }),
            json!({
                "key": "online", "label": "能连上 ZeroTier 根节点", "ok": online,
                "detail": if online { "在线" } else { zt["error"].as_str().unwrap_or("离线，检查 WAN/UDP 端口") },
            }),
            json!({
                "key": "networks", "label": "已加入的网络", "ok": net_count > 0,
                "detail": format!("已加入 {net_count} 个网络，{auth} 个已授权"),
            }),
        ];
    }

    let mut out = vec![];
    for d in defs {
        let value = match (s.listen, d.url) {
            (Some((_, port)), None) => {
                let ok = tcp_ok("127.0.0.1", port).await;
                json!({
                    "key": d.key, "label": d.label, "ok": ok,
                    "detail": if ok { format!("127.0.0.1:{port} 在听") } else { format!("127.0.0.1:{port} 没有响应") },
                })
            }
            (Some((_, port)), Some(url)) => {
                if !active {
                    json!({ "key": d.key, "label": d.label, "ok": false, "detail": "服务未运行" })
                } else if d.key == "location" {
                    let proxy = format!("http://127.0.0.1:{port}");
                    let (code, body, _) =
                        run_timeout("curl", &["-s", "-m", "10", "-x", &proxy, url], 15)
                            .await
                            .unwrap_or((-1, String::new(), String::new()));
                    if code != 0 {
                        json!({ "key": d.key, "label": d.label, "ok": false, "detail": "取不到出口信息" })
                    } else {
                        let v: serde_json::Value =
                            serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
                        let country = v["country"].as_str().unwrap_or("");
                        let city = v["city"].as_str().unwrap_or("");
                        let ip = v["ip"].as_str().unwrap_or("");
                        let ok = !ip.is_empty();
                        let detail = if ok {
                            [country, city, ip]
                                .iter()
                                .filter(|s| !s.is_empty())
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(" · ")
                        } else {
                            "取不到出口信息".to_string()
                        };
                        json!({ "key": d.key, "label": d.label, "ok": ok, "detail": detail })
                    }
                } else {
                    let (ok, detail, ms) = curl_via_proxy(port, url).await;
                    json!({ "key": d.key, "label": d.label, "ok": ok, "detail": detail, "ms": ms })
                }
            }
            (None, _) => {
                json!({ "key": d.key, "label": d.label, "ok": active, "detail": if active { "在跑" } else { "未运行" } })
            }
        };
        out.push(value);
    }
    out
}

// ---------------------------------------------------------------- 启用与卸载

/// 只登记、不启动：装本体 → 写单元 → daemon-reload。
///
/// 不 `systemctl enable`，也不 restart：开机自启只在「真正启动成功过」之后由 start() 写，
/// 没跑过的应用不该出现在开机自启里。
pub async fn activate(id: AppId) -> Result<serde_json::Value, String> {
    let mut steps = vec![];
    let installed = ensure_binary(id, false).await?;
    steps.push(json!({
        "name": "安装",
        "ok": true,
        "detail": if installed["skipped"].as_bool().unwrap_or(false) {
            format!("已存在：{}", installed["version"].as_str().unwrap_or("未知版本"))
        } else {
            "已下载并解出可执行文件".to_string()
        },
    }));

    // Tailscale 走命令行计划，没有常驻单元文件。
    if id != AppId::Tailscale {
        let s = spec(id);
        let dir = app_dir(id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
        let unit = rt::unit_file_with_args(&s, &dir.to_string_lossy(), &start_args(id).await);
        let unit_file_path = unit_path(id);
        std::fs::write(&unit_file_path, unit)
            .map_err(|e| format!("写 {} 失败：{e}", unit_file_path.display()))?;
        let (code, _, err) = run("systemctl", &["daemon-reload"]).await?;
        if code != 0 {
            return Err(format!("daemon-reload 失败：{}", err.trim()));
        }
        steps.push(json!({ "name": "登记", "ok": true, "detail": "单元文件已就位，等待手动启动" }));
    }

    Ok(json!({
        "steps": steps,
        "activated": true,
        "running": status(id).await["active"],
    }))
}

/// 卸载：先停，再删这个应用自己的目录（配置、原件、state 都在里面）。
/// 停失败也继续删——用户要的是「它不在了」，卡在停这一步反而删不掉。
pub async fn uninstall(id: AppId) -> Result<serde_json::Value, String> {
    let _ = disable(id).await;
    let dir = app_dir(id);
    let existed = dir.exists();
    if existed {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("删除 {} 失败：{e}", dir.display()))?;
    }
    // 单元文件不属于 app 目录，单独收掉，否则 systemctl 里还留一个死单元。
    let unit_file_path = unit_path(id);
    if unit_file_path.exists() {
        let _ = std::fs::remove_file(&unit_file_path);
        let _ = run("systemctl", &["daemon-reload"]).await;
    }
    Ok(json!({ "removed": existed, "dir": dir.to_string_lossy() }))
}

/// 登录分两条路：
/// - 有授权 key：把 `up --reset …` 完整跑完，失败就是失败；
/// - 没 key：`tailscale up` 会一直等浏览器确认。这里只等 12 秒，把授权链接
///   抓出来就收工，后台状态交给 tailscaled，用户点完链接再刷新即可。
pub async fn tailscale_login() -> Result<serde_json::Value, String> {
    let profile = std::fs::read_to_string(app_dir(AppId::Tailscale).join("profile.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<landscape_apps::TailscaleProfile>(&raw).ok())
        .unwrap_or_default();
    let plan = landscape_apps::tailscale_plan(&profile);

    let cli = ts_cli();
    if !cli.is_file() {
        return Err("Tailscale 还没安装，先点启动完成安装。".into());
    }
    let cli_s = cli.to_string_lossy().to_string();
    let socket_arg = format!("--socket={}", ts_socket().display());

    let has_key = profile.auth_key.as_ref().map(|k| !k.trim().is_empty()).unwrap_or(false);

    let mut detail: String;
    let mut captured_url = String::new();
    if has_key {
        let mut notes = vec![];
        for cmd in plan.commands {
            let mut argv: Vec<&str> = vec![socket_arg.as_str()];
            argv.extend(cmd.args.iter().map(|s| s.as_str()));
            let (code, out, err) = run_timeout(&cli_s, &argv, 60).await?;
            if code != 0 {
                return Err(format!("{} 失败：{}", cmd.program, err.trim()));
            }
            let line = out.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            if !line.is_empty() {
                notes.push(line.to_string());
            }
        }
        detail =
            if notes.is_empty() { "登录命令已执行".to_string() } else { notes.join(" / ") };
    } else {
        // 只跑 up，不跑 set --exit-node：没登录时设出口没有意义。
        let Some(up) = plan.commands.first() else {
            return Err("登录计划为空".into());
        };
        let mut argv: Vec<&str> = vec!["12", cli_s.as_str(), socket_arg.as_str()];
        argv.extend(up.args.iter().map(|s| s.as_str()));
        let (_, out, err) = run_timeout("timeout", &argv, 15).await?;
        let combined = format!("{out}\n{err}");
        let login_url = combined
            .lines()
            .find_map(|l| l.find("https://login.tailscale.com/").map(|i| l[i..].trim().to_string()))
            .unwrap_or_default();
        captured_url = login_url.clone();
        detail = if login_url.is_empty() {
            "tailscaled 已启动，但没拿到登录链接；点「登录」重新生成。".into()
        } else {
            "已生成登录链接，浏览器确认后刷新状态。".into()
        };
    }

    let snap = tailscale_snapshot().await;
    let running = snap["backend_state"].as_str() == Some("Running");
    let login_url = snap["auth_url"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(captured_url);
    if running && login_url.is_empty() {
        detail = "已登录，当前在线".into();
    }
    Ok(json!({
        "ok": running,
        "needs_login": !running,
        "login_url": login_url,
        "detail": detail,
        "tailscale": snap,
    }))
}

/// 切换已登录的 tailnet。tailscaled 自己保存账号列表，Ostium 不复制 auth key；
/// 只按 `switch --list` 里的 id 操作，避免把多个一次性 key 留在 profile 里。
pub async fn tailscale_switch(id: &str) -> Result<serde_json::Value, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("tailnet id 不能为空".into());
    }
    let cli = ts_cli();
    if !cli.is_file() {
        return Err("Tailscale 还没安装".into());
    }
    let cli_s = cli.to_string_lossy().to_string();
    let socket_arg = format!("--socket={}", ts_socket().display());
    let (code, out, err) = run_timeout(&cli_s, &[socket_arg.as_str(), "switch", id], 60).await?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("切换 tailnet 失败：{detail}"));
    }
    // 先等目标 profile 起来；未授权的 profile 直接返回，别让下面的 up 卡在等浏览器。
    let mut pre = tailscale_snapshot().await;
    for _ in 0..10 {
        if pre["backend_state"].as_str() == Some("Running") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        pre = tailscale_snapshot().await;
    }
    if pre["backend_state"].as_str() != Some("Running") {
        return Ok(json!({
            "ok": false,
            "needs_login": true,
            "detail": format!("已切到 {id}，但目标 tailnet 还没授权"),
            "tailscale": pre,
        }));
    }
    // 新 tailnet 是独立 profile，prefs 不会自动继承；把当前开关重新应用一遍。
    let profile = std::fs::read_to_string(app_dir(AppId::Tailscale).join("profile.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<landscape_apps::TailscaleProfile>(&raw).ok())
        .unwrap_or_default();
    let plan = landscape_apps::tailscale_plan(&profile);
    let mut up_args = plan
        .commands
        .first()
        .map(|c| c.args.clone())
        .unwrap_or_else(|| vec!["up".into(), "--reset".into()]);
    // 切换时复用 profile 里的 auth key 会重新登录到旧 tailnet，必须剥掉。
    up_args.retain(|a| !a.starts_with("--auth-key=") && !a.starts_with("--hostname="));
    let mut argv: Vec<&str> = vec![socket_arg.as_str()];
    argv.extend(up_args.iter().map(|s| s.as_str()));
    let (code, out2, err2) = run_timeout(&cli_s, &argv, 60).await?;
    if code != 0 {
        let detail = if err2.trim().is_empty() { out2.trim() } else { err2.trim() };
        return Err(format!("已切到 {id}，但重新应用网络开关失败：{detail}"));
    }
    for cmd in plan.commands.iter().skip(1) {
        let mut argv: Vec<&str> = vec![socket_arg.as_str()];
        argv.extend(cmd.args.iter().map(|s| s.as_str()));
        let (code, _, err) = run_timeout(&cli_s, &argv, 60).await?;
        if code != 0 {
            return Err(format!("已切到 {id}，但 {} 失败：{}", cmd.program, err.trim()));
        }
    }
    // 刚切换时 status 会短暂停在 Starting/NeedsLogin；最多等 10 秒再交给界面判断。
    let mut snap = tailscale_snapshot().await;
    for _ in 0..20 {
        if snap["backend_state"].as_str() == Some("Running") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        snap = tailscale_snapshot().await;
    }
    let running = snap["backend_state"].as_str() == Some("Running");
    let detail = if out.trim().is_empty() {
        "已切换 tailnet".to_string()
    } else {
        out.trim().to_string()
    };
    Ok(json!({
        "ok": running,
        "needs_login": !running,
        "detail": detail,
        "tailscale": snap,
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        active_tailnet, parse_resource_props, readable_update_source, tailnets_view,
        zerotier_network_row, zt_port_free,
    };

    #[test]
    fn resource_props_ignore_unset_and_unlimited() {
        let raw =
            "MemoryCurrent=[not set]\nCPUUsageNSec=123456789\nActiveEnterTimestampMonotonic=0\n";
        assert_eq!(parse_resource_props(raw), (Some(123456789), None, None));

        let raw = "MemoryCurrent=18446744073709551615\nCPUUsageNSec=42\nActiveEnterTimestampMonotonic=99\n";
        assert_eq!(parse_resource_props(raw), (Some(42), None, Some(99)));
    }

    #[test]
    fn update_sources_are_user_readable() {
        assert_eq!(
            readable_update_source("https://pkgs.tailscale.com/stable/"),
            "Tailscale 官方软件源（pkgs.tailscale.com）"
        );
        assert_eq!(
            readable_update_source(
                "https://download.zerotier.com/debian/bookworm/pool/main/z/zerotier-one/"
            ),
            "ZeroTier 官方软件源（download.zerotier.com）"
        );
        assert_eq!(readable_update_source("yunyu697/ostium"), "GitHub Release（yunyu697/ostium）");
        assert_eq!(
            readable_update_source("github/adguardhome_linux_amd64.tar.gz"),
            "GitHub 官方 Release（adguardhome_linux_amd64.tar.gz）"
        );
    }

    #[test]
    fn zerotier_network_row_uses_port_device_name_and_never_hardcodes_zt0() {
        let row = zerotier_network_row(&serde_json::json!({
            "nwid": "8056c2e21c000001",
            "name": "home",
            "status": "OK",
            "type": "PRIVATE",
            "assignedAddresses": ["10.147.20.5/24"],
            "mac": "02:aa:bb:cc:dd:ee",
            "portDeviceName": "zt7x9abc",
            "mtu": 2800,
            "dhcp": true
        }));
        assert_eq!(row["nwid"], "8056c2e21c000001");
        assert_eq!(row["name"], "home");
        assert_eq!(row["status"], "OK");
        assert_eq!(row["assigned"], serde_json::json!(["10.147.20.5/24"]));
        assert_eq!(row["mac"], "02:aa:bb:cc:dd:ee");
        assert_eq!(row["device"], "zt7x9abc");
        assert_eq!(row["mtu"], 2800);
        assert_eq!(row["dhcp"], true);
        let missing = zerotier_network_row(&serde_json::json!({ "nwid": "8056c2e21c000002" }));
        assert_eq!(missing["device"], "");
        assert_ne!(missing["device"], "zt0");
        let panel = include_str!("../../../landscape-webui/src/views/apps/ZeroTierPanel.vue");
        assert!(panel.contains("row.device || \"—\""));
        let src = include_str!("runtime.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!production.contains("\"zt0\""));
        assert!(production.contains(".map(|n| zerotier_network_row(&n))"));
    }

    #[test]
    fn tailnets_come_from_tailscale_switch_list_json() {
        let fixture = serde_json::json!([
            {"id": "-abc", "nickname": "work", "tailnet": "x", "account": "a", "selected": false},
            {"id": "def", "nickname": "home", "tailnet": "y", "account": "a", "selected": true}
        ]);
        let list = tailnets_view(Some(&fixture));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["id"], "-abc");
        assert_eq!(list[1]["selected"], true);
        assert_eq!(active_tailnet(Some(&fixture)), serde_json::json!("def"));
        assert!(tailnets_view(None).is_empty());
        assert_eq!(active_tailnet(None), serde_json::Value::Null);

        let src = include_str!("runtime.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(production.contains("ts_json(&[\"switch\", \"--list\", \"--json\"])"));
        assert!(production.contains("tailnets_view(tailnets.as_ref())"));
        assert!(production.contains("active_tailnet(tailnets.as_ref())"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn zerotier_port_conflict_guard_detects_bound_tcp_and_udp() {
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp_port = tcp.local_addr().unwrap().port();
        assert!(zt_port_free(tcp_port).is_err());
        drop(tcp);

        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let udp_port = udp.local_addr().unwrap().port();
        assert!(zt_port_free(udp_port).is_err());
        drop(udp);

        let mod_src = include_str!("mod.rs");
        assert!(mod_src.contains("zt_port_free(port)"));
        let src = include_str!("runtime.rs");
        assert!(src.contains("zt_port_free(zt_profile().port())"));
    }
}
