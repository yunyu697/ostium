//! 进程托管：把「有配置」变成「真在跑」。
//!
//! 这一层只产出**纯文本与决策**，不碰系统：
//! - systemd unit 的内容；
//! - 从 GitHub release / Tailscale 下载页里挑哪个资产；
//! - 探测要发哪些请求、怎么判成败；
//! - `systemctl is-active` 之类的输出怎么读。
//!
//! 真正的下载、启停、抓日志在 webserver 的 `apps::runtime` 里做，
//! 这样这一层可以被单测覆盖，也能被将来的其他宿主复用。

use serde::{Deserialize, Serialize};

use crate::spec::AppId;

/// 下载下来的包是什么形态，决定用什么方式解出来。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Archive {
    /// 直接就是可执行文件
    Raw,
    /// 单文件 gzip（mihomo 的发法）
    Gz,
    /// tar.gz（sing-box、tailscale 的发法）
    TarGz,
}

#[derive(Debug, Clone)]
pub struct RuntimeSpec {
    pub kind: &'static str,
    /// systemd 单元名
    pub service: &'static str,
    /// 主程序名（放在 `apps/<kind>/bin/` 下）
    pub binary: &'static str,
    /// 需要一起装的附带二进制（tailscale 的 CLI）
    pub extra_binary: Option<&'static str>,
    /// GitHub 仓库，None 表示不走 GitHub
    pub github_repo: Option<&'static str>,
    /// 启动参数（相对 WorkingDirectory）
    pub start_args: &'static str,
    /// 本地监听地址，用于端口探测
    pub listen: Option<(&'static str, u16)>,
}

pub fn spec(id: AppId) -> RuntimeSpec {
    match id {
        AppId::Mihomo => RuntimeSpec {
            kind: "mihomo",
            service: "ostium-app-mihomo.service",
            binary: "mihomo",
            extra_binary: None,
            github_repo: Some("MetaCubeX/mihomo"),
            start_args: " -d .",
            listen: Some(("127.0.0.1", 7891)),
        },
        AppId::SingBox => RuntimeSpec {
            kind: "sing-box",
            service: "ostium-app-sing-box.service",
            binary: "sing-box",
            extra_binary: None,
            github_repo: Some("SagerNet/sing-box"),
            start_args: " run -c config.json",
            listen: Some(("127.0.0.1", 7892)),
        },
        AppId::Tailscale => RuntimeSpec {
            kind: "tailscale",
            service: "ostium-app-tailscale.service",
            binary: "tailscaled",
            extra_binary: Some("tailscale"),
            github_repo: None,
            start_args: " --state=tailscaled.state --socket=tailscaled.sock --port=41641",
            listen: None,
        },
        AppId::Zerotier => RuntimeSpec {
            kind: "zerotier",
            service: "ostium-app-zerotier.service",
            binary: "zerotier-one",
            extra_binary: Some("zerotier-cli"),
            github_repo: Some("zerotier/ZeroTierOne"),
            // 端口与 home 都由 profile/应用目录决定，真正写单元时用
            // `start_args()` 渲染成「-p<port> <app_dir>」；这里的默认值只服务
            // 不读 profile 的展示路径。
            start_args: " -p9994",
            listen: None,
        },
    }
}

/// 生成 systemd unit。`dir` 是应用的绝对目录（含 bin/）。
pub fn unit_file(s: &RuntimeSpec, dir: &str) -> String {
    unit_file_with_args(s, dir, s.start_args)
}

/// 启动参数需要从 profile 现算（ZeroTier 的端口可改）时走这一支，
/// 避免「预览按 profile、单元文件按常量」的静默分叉。
pub fn unit_file_with_args(s: &RuntimeSpec, dir: &str, args: &str) -> String {
    let path_env =
        format!("{dir}/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin");
    format!(
        "[Unit]\n\
         Description=Ostium 应用：{kind}\n\
         Documentation=https://github.com/{repo}\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         # 配置写坏时 mihomo 会立刻 fatal 退出；没有上限的话 Restart=always 会 3 秒一次\n\
         # 无限重启，把日志刷满、CPU 拉高，界面上却一直显示「正在启动」。\n\
         StartLimitIntervalSec=120\n\
         StartLimitBurst=5\n\
         \n\
         [Service]\n\
         Type=simple\n\
         WorkingDirectory={dir}\n\
         Environment=PATH={path}\n\
         ExecStart={dir}/bin/{bin}{args}\n\
         Restart=always\n\
         RestartSec=3\n\
         LimitNOFILE=65535\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        kind = s.kind,
        repo = s.github_repo.unwrap_or("tailscale/tailscale"),
        dir = dir,
        path = path_env,
        bin = s.binary,
        args = args,
    )
}

/// 从 release 的资产列表里挑出本机要下的那个。
///
/// `assets` 是 `(name, url)`；返回 `(url, 文件名, 形态)`。
pub fn pick_github_asset(
    id: AppId,
    arch: &str,
    assets: &[(String, String)],
) -> Option<(String, String, Archive)> {
    let arch_tag = match arch {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        _ => return None,
    };
    match id {
        AppId::Mihomo => {
            // mihomo-linux-amd64-v1.19.0.gz；跳过 compatible / go120 这类变体
            let matches = |n: &str, allow_go: bool| {
                let n = n.to_ascii_lowercase();
                n.starts_with("mihomo-linux-")
                    && n.contains(&format!("-{arch_tag}-"))
                    && n.ends_with(".gz")
                    && !n.contains("compatible")
                    && (allow_go || !n.contains("go1"))
            };
            // 优先不带 go1xx 标记的正式包，没有再退到带标记的
            let found = assets
                .iter()
                .find(|(n, _)| matches(n, false))
                .or_else(|| assets.iter().find(|(n, _)| matches(n, true)));
            found.map(|(n, u)| (u.clone(), n.clone(), Archive::Gz))
        }
        AppId::SingBox => {
            // sing-box-1.12.0-linux-amd64.tar.gz
            let found = assets.iter().find(|(n, _)| {
                let n = n.to_ascii_lowercase();
                n.starts_with("sing-box-")
                    && n.contains(&format!("linux-{arch_tag}"))
                    && n.ends_with(".tar.gz")
            });
            found.map(|(n, u)| (u.clone(), n.clone(), Archive::TarGz))
        }
        AppId::Tailscale => None,
        AppId::Zerotier => None,
    }
}

/// 从 pkgs.tailscale.com/stable/ 的目录页里挑出全部可用的 linux 静态包。
/// 返回按版本从新到旧排序的 `(版本, 下载地址)`。
pub fn list_tailscale_tarballs(html: &str, arch: &str) -> Vec<(String, String)> {
    let arch_tag = match arch {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        _ => return Vec::new(),
    };
    let mut all: Vec<(Vec<u32>, String, String)> = Vec::new();
    for token in html.split(|c: char| {
        c == '"'
            || c == '\''
            || c == '>'
            || c == '<'
            || c == ' '
            || c == '\n'
            || c == '\t'
            || c == '='
    }) {
        let t = token.trim();
        if !t.starts_with("tailscale_") || !t.ends_with(".tgz") {
            continue;
        }
        if !t.contains(&format!("_{arch_tag}.tgz")) {
            continue;
        }
        let version = t
            .trim_start_matches("tailscale_")
            .trim_end_matches(&format!("_{arch_tag}.tgz"))
            .to_string();
        let nums: Vec<u32> = version.split('.').filter_map(|p| p.parse::<u32>().ok()).collect();
        if nums.len() != 3 {
            continue;
        }
        if all.iter().any(|(_, v, _)| v == &version) {
            continue;
        }
        all.push((nums, version, t.to_string()));
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().map(|(_, v, f)| (v, format!("https://pkgs.tailscale.com/stable/{f}"))).collect()
}

/// 最新一个 Tailscale 包，等价于版本列表的第一项。
pub fn pick_tailscale_tarball(html: &str, arch: &str) -> Option<(String, String)> {
    list_tailscale_tarballs(html, arch).into_iter().next()
}

/// 从 download.zerotier.com 的 Debian 包目录页里挑出全部本机架构的包。
/// 返回按版本从新到旧排序的 `(版本, 下载地址)`。
pub fn list_zerotier_debs(html: &str, arch: &str) -> Vec<(String, String)> {
    let arch_tag = match arch {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        "armv7" | "armv7l" => "armhf",
        "i686" | "i386" => "i386",
        "ppc64le" => "ppc64el",
        "s390x" => "s390x",
        _ => return Vec::new(),
    };
    let mut all: Vec<(Vec<u32>, String, String)> = Vec::new();
    for token in html.split(|c: char| {
        c == '"'
            || c == '\''
            || c == '>'
            || c == '<'
            || c == ' '
            || c == '\n'
            || c == '\t'
            || c == '='
    }) {
        let file = token.trim().rsplit('/').next().unwrap_or("");
        if !file.starts_with("zerotier-one_") || !file.ends_with(&format!("_{arch_tag}.deb")) {
            continue;
        }
        let version = file
            .trim_start_matches("zerotier-one_")
            .trim_end_matches(&format!("_{arch_tag}.deb"))
            .to_string();
        let nums: Vec<u32> = version.split('.').filter_map(|p| p.parse::<u32>().ok()).collect();
        if nums.len() != 3 {
            continue;
        }
        if all.iter().any(|(_, v, _)| v == &version) {
            continue;
        }
        all.push((nums, version, file.to_string()));
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter()
        .map(|(_, v, f)| {
            (
                v,
                format!(
                    "https://download.zerotier.com/debian/bookworm/pool/main/z/zerotier-one/{f}"
                ),
            )
        })
        .collect()
}

/// 最新一个 ZeroTier 包，等价于版本列表的第一项。
pub fn pick_zerotier_deb(html: &str, arch: &str) -> Option<(String, String)> {
    list_zerotier_debs(html, arch).into_iter().next()
}

/// 一个探测步骤。`key` 与 `spec.rs` 里声明的 probes 一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProbeDef {
    pub key: &'static str,
    pub label: &'static str,
    /// 要走代理去访问的地址；None 表示只探本地端口
    pub url: Option<&'static str>,
}

/// 每个应用要跑哪几项探测。
///
/// 顺序有意义：先证明「端口在听」，再证明「出口能用」，最后才是「位置」和「分流」。
pub fn probe_defs(id: AppId) -> Vec<ProbeDef> {
    if id == AppId::Zerotier {
        return vec![
            ProbeDef {
                key: "daemon", label: "守护进程在跑", url: None
            },
            ProbeDef {
                key: "online",
                label: "能连上 ZeroTier 根节点",
                url: None,
            },
            ProbeDef {
                key: "networks", label: "已加入的网络", url: None
            },
        ];
    }
    let proxy = matches!(id, AppId::Mihomo | AppId::SingBox);
    if !proxy {
        return vec![
            ProbeDef {
                key: "daemon", label: "守护进程在跑", url: None
            },
            ProbeDef {
                key: "backend", label: "能连上控制面", url: None
            },
        ];
    }
    vec![
        ProbeDef {
            key: "egress",
            label: "出口可用",
            url: Some("https://www.gstatic.com/generate_204"),
        },
        ProbeDef {
            key: "location",
            label: "出口位置",
            url: Some("https://ipinfo.io/json"),
        },
        ProbeDef {
            key: "split_cn",
            label: "国内域名可达",
            url: Some("http://www.baidu.com"),
        },
        ProbeDef {
            key: "split_global",
            label: "境外域名可达",
            url: Some("https://www.google.com/generate_204"),
        },
    ]
}

/// `systemctl is-active` 的输出是不是「在跑」。
pub fn parse_active(s: &str) -> bool {
    matches!(s.trim(), "active" | "activating" | "reloading")
}

/// 从 `mihomo -v` / `sing-box version` 这类输出里取第一行非空内容当版本号。
pub fn parse_version_line(s: &str) -> Option<String> {
    s.lines().map(|l| l.trim()).find(|l| !l.is_empty()).map(|l| l.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_has_working_dir_and_exec() {
        let s = spec(AppId::Mihomo);
        let u = unit_file(&s, "/root/.ostium/apps/mihomo");
        assert!(u.contains("WorkingDirectory=/root/.ostium/apps/mihomo"));
        assert!(u.contains("ExecStart=/root/.ostium/apps/mihomo/bin/mihomo -d ."));
        assert!(u.contains("Restart=always"));
        assert!(u.contains("WantedBy=multi-user.target"));
    }

    #[test]
    fn mihomo_asset_skips_compatible() {
        let assets = vec![
            (
                "mihomo-linux-amd64-compatible-v1.19.0.gz".to_string(),
                "https://x/compatible".to_string(),
            ),
            ("mihomo-linux-amd64-v1.19.0.gz".to_string(), "https://x/plain".to_string()),
            ("mihomo-darwin-arm64-v1.19.0.gz".to_string(), "https://x/mac".to_string()),
        ];
        let (url, name, kind) = pick_github_asset(AppId::Mihomo, "x86_64", &assets).unwrap();
        assert_eq!(url, "https://x/plain");
        assert_eq!(name, "mihomo-linux-amd64-v1.19.0.gz");
        assert_eq!(kind, Archive::Gz);
    }

    #[test]
    fn singbox_asset_matches_linux_amd64() {
        let assets = vec![
            ("sing-box-1.12.0-linux-arm64.tar.gz".to_string(), "https://x/arm".to_string()),
            ("sing-box-1.12.0-linux-amd64.tar.gz".to_string(), "https://x/amd".to_string()),
        ];
        let (url, _, kind) = pick_github_asset(AppId::SingBox, "x86_64", &assets).unwrap();
        assert_eq!(url, "https://x/amd");
        assert_eq!(kind, Archive::TarGz);
    }

    #[test]
    fn tailscale_picks_highest_version() {
        let html = r#"
        <a href="/stable/tailscale_1.74.0_amd64.tgz">tailscale_1.74.0_amd64.tgz</a>
        <a href="/stable/tailscale_1.90.6_amd64.tgz">tailscale_1.90.6_amd64.tgz</a>
        <a href="/stable/tailscale_1.90.6_arm64.tgz">tailscale_1.90.6_arm64.tgz</a>
        <a href="/stable/tailscale_1.100.0_amd64.tgz">tailscale_1.100.0_amd64.tgz</a>
        "#;
        let (v, url) = pick_tailscale_tarball(html, "x86_64").unwrap();
        assert_eq!(v, "1.100.0");
        assert!(url.ends_with("tailscale_1.100.0_amd64.tgz"));
    }

    #[test]
    fn active_parsing() {
        assert!(parse_active("active\n"));
        assert!(!parse_active("inactive"));
        assert!(!parse_active("failed"));
    }

    #[test]
    fn zerotier_picks_highest_version_and_arch() {
        let html = r#"
        <a href="/debian/bookworm/pool/main/z/zerotier-one/zerotier-one_1.14.0_amd64.deb">zerotier-one_1.14.0_amd64.deb</a>
        <a href="/debian/bookworm/pool/main/z/zerotier-one/zerotier-one_1.16.2_amd64.deb">zerotier-one_1.16.2_amd64.deb</a>
        <a href="/debian/bookworm/pool/main/z/zerotier-one/zerotier-one_1.16.2_arm64.deb">zerotier-one_1.16.2_arm64.deb</a>
        "#;
        let (v, url) = pick_zerotier_deb(html, "x86_64").unwrap();
        assert_eq!(v, "1.16.2");
        assert!(url.ends_with("zerotier-one_1.16.2_amd64.deb"));
        assert!(pick_zerotier_deb(html, "riscv64").is_none());
    }

    #[test]
    fn zerotier_unit_uses_profile_port() {
        let s = spec(AppId::Zerotier);
        let p = crate::zerotier::ZerotierProfile { primary_port: 19993, ..Default::default() };
        let u = unit_file_with_args(
            &s,
            "/root/.ostium/apps/zerotier",
            &p.start_args("/root/.ostium/apps/zerotier"),
        );
        assert!(u.contains(
            "ExecStart=/root/.ostium/apps/zerotier/bin/zerotier-one -p19993 /root/.ostium/apps/zerotier"
        ));
    }

    #[test]
    fn proxy_probes_have_four_steps() {
        assert_eq!(probe_defs(AppId::Mihomo).len(), 4);
        assert_eq!(probe_defs(AppId::SingBox)[0].key, "egress");
    }
}
