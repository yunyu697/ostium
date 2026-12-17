//! Debian apt 版本源的展示口径。
//!
//! `apt-cache madison` 的第三段是软件源 URI。直接把它显示在面板上，
//! 用户看到的是 `http://mirrors.ustc.edu.cn/debian` 这类地址，既长又
//! 难以判断含义。这里统一把 URI 归一成「来源名称（主机）」，
//! 后端只产出展示文案，不改变实际 apt 行为。

const SOURCE_PREFIX: &str = "http://";
const SOURCE_PREFIX_HTTPS: &str = "https://";

/// 从 `apt-cache madison` 输出中取软件源 URI。
fn source_uri(raw: &str) -> Option<&str> {
    raw.lines()
        .filter_map(|line| line.split('|').nth(2))
        .filter_map(|tail| tail.split_whitespace().next())
        .find(|part| part.starts_with(SOURCE_PREFIX) || part.starts_with(SOURCE_PREFIX_HTTPS))
}

fn host_of(uri: &str) -> &str {
    uri.trim_start_matches(SOURCE_PREFIX)
        .trim_start_matches(SOURCE_PREFIX_HTTPS)
        .split('/')
        .next()
        .unwrap_or(uri)
}

fn source_name(host: &str) -> Option<&'static str> {
    let host = host.to_ascii_lowercase();
    if host == "deb.debian.org" || host == "security.debian.org" {
        return Some("Debian 官方源");
    }
    if host == "mirrors.ustc.edu.cn" {
        return Some("中科大镜像");
    }
    if host == "mirrors.tuna.tsinghua.edu.cn" {
        return Some("清华镜像");
    }
    if host == "mirrors.aliyun.com" {
        return Some("阿里云镜像");
    }
    if host == "repo.huaweicloud.com" {
        return Some("华为云镜像");
    }
    if host == "mirrors.cloud.tencent.com" {
        return Some("腾讯云镜像");
    }
    if host == "mirrors.sjtug.sjtu.edu.cn" {
        return Some("上海交大镜像");
    }
    if host == "mirrors.bfsu.edu.cn" {
        return Some("北外镜像");
    }
    None
}

/// 把 apt 软件源 URI 转成用户能读懂的来源文案。
pub fn source_label(raw: &str) -> String {
    let Some(uri) = source_uri(raw) else {
        return "Debian 官方源".to_string();
    };
    let host = host_of(uri);
    if host.is_empty() {
        return "Debian 官方源".to_string();
    }
    match source_name(host) {
        Some(name) => format!("{name}（{host}）"),
        None => host.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_mirrors_to_readable_labels() {
        let raw =
            "fail2ban | 1.1.0-8 | http://mirrors.ustc.edu.cn/debian trixie/main amd64 Packages\n";
        assert_eq!(source_label(raw), "中科大镜像（mirrors.ustc.edu.cn）");
    }

    #[test]
    fn keeps_unknown_host_as_traceable_host() {
        let raw =
            "mosquitto | 2.0.21-1 | https://repo.example.org/debian trixie/main amd64 Packages\n";
        assert_eq!(source_label(raw), "repo.example.org");
    }

    #[test]
    fn falls_back_when_apt_has_no_uri() {
        assert_eq!(source_label("fail2ban | 1.1.0-8 | (none)\n"), "Debian 官方源");
    }
}
