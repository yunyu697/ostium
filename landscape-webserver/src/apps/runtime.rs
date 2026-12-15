//! 应用的进程托管：下载二进制、写 systemd 单元、启停、回读状态、跑探测。
//!
//! 判断标准只有一条：**用户点一下「启用」之后，链路真的能用**。
//! 所以这里把「安装 → 起服务 → 探测 → 报告」串成一次动作，
//! 失败就当场说清楚卡在哪一步，而不是让用户去翻 journal。

use std::path::PathBuf;
use std::time::Duration;

use landscape_apps::AppId;
use landscape_apps::runtime::{self as rt, RuntimeSpec};
use landscape_common::args::LAND_HOME_PATH;
use serde_json::json;
use tokio::process::Command;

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
        AppId::Tailscale => install_tailscale(id).await,
        _ => super::kernel::install_latest(id, force).await,
    }
}

/// Tailscale 不走 GitHub，单独一条：从官方稳定版目录页里挑最新的 amd64 包。
async fn install_tailscale(id: AppId) -> Result<serde_json::Value, String> {
    let s = spec(id);
    let bin = bin_path(id);
    std::fs::create_dir_all(bin_dir(id)).map_err(|e| format!("创建目录失败：{e}"))?;
    let tmp = std::env::temp_dir().join(format!("landscape-app-{}", id.key()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("创建临时目录失败：{e}"))?;

    let arch = std::env::consts::ARCH;
    let html = curl_text("https://pkgs.tailscale.com/stable/", 30).await?;
    let (ver, url) = rt::pick_tailscale_tarball(&html, arch)
        .ok_or_else(|| "Tailscale 下载页里没找到可用的 linux 包".to_string())?;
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
    };
    let (code, out, err) = run(&bin, args).await.ok()?;
    if code != 0 {
        return None;
    }
    rt::parse_version_line(&out).or_else(|| rt::parse_version_line(&err))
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
    ts_view(&raw, &prefs)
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
    });
    // Tailscale 没有监听端口，界面真正要看的是「登录到哪、有哪些节点、出口是谁」。
    if id == AppId::Tailscale {
        out["tailscale"] = tailscale_snapshot().await;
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

// ---------------------------------------------------------------- 启停

/// 写单元 → reload → enable → restart，并等端口真的在听。
pub async fn start(id: AppId) -> Result<serde_json::Value, String> {
    let s = spec(id);
    let dir = app_dir(id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
    let unit = rt::unit_file(&s, &dir.to_string_lossy());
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
    // 首次启动要下 GeoSite.dat / MMDB，实测 24 秒左右，这里给足 60 秒。
    let listening = wait_listening(id, 60).await;
    if !listening && matches!(id, AppId::Mihomo | AppId::SingBox) {
        // 进程还活着就当成「在初始化」，进程死了才是配置有错。
        let st = status(id).await;
        if !st["active"].as_bool().unwrap_or(false) {
            let tail = logs(id, 20).await;
            return Err(format!("服务没起来，通常是配置有错。最近日志：\n{tail}"));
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
    Ok(json!({ "started": true, "listening": listening, "login": login }))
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
        let unit = rt::unit_file(&s, &dir.to_string_lossy());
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
