//! UPnP / NAT-PMP 的审计日志。
//!
//! 映射是「替外部打开一个洞」，出问题时要能回答「谁在什么时候开了哪个端口」，
//! 所以每一次 Add / Delete / 到期回收都留一行；租约回收也要留，否则映射凭空消失
//! 时没人能解释。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::Ipv4Addr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path as FsPath, PathBuf};

use serde::{Deserialize, Serialize};

use super::{UPNP_DIR, UpnpProtocol};

const AUDIT_FILE: &str = "audit.jsonl";
/// 日志按行追加，读取只给尾部；上限沿用告警列表的口径。
pub const MAX_AUDIT_EVENTS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    Accepted,
    Rejected,
    Deleted,
    Expired,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEntry {
    pub ts: f64,
    pub outcome: AuditOutcome,
    pub client_ip: Option<Ipv4Addr>,
    pub external_port: Option<u16>,
    pub internal_port: Option<u16>,
    pub protocol: Option<UpnpProtocol>,
    pub description: String,
    /// 拒绝原因或补充说明；接受时为空串。
    #[serde(default)]
    pub detail: String,
}

pub fn audit_path(home: &FsPath) -> PathBuf {
    home.join(UPNP_DIR).join(AUDIT_FILE)
}

/// 追加一行。日志写失败不能让映射失败——但也不能静默吞掉：
/// 调用方拿到错误后只记日志，业务继续。
pub fn append(home: &FsPath, entry: &AuditEntry) -> std::io::Result<()> {
    let path = audit_path(home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    let mut line = serde_json::to_string(entry).map_err(std::io::Error::other)?;
    line.push('\n');

    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    file.write_all(line.as_bytes())?;
    file.sync_data()
}

/// 读最近 `limit` 条，按时间倒序（新的在前）。
pub fn tail(home: &FsPath, limit: usize) -> Vec<AuditEntry> {
    let path = audit_path(home);
    let Ok(body) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let limit = limit.clamp(1, MAX_AUDIT_EVENTS);
    let mut entries: Vec<AuditEntry> = body
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<AuditEntry>(line).ok())
        .collect();
    entries.reverse();
    entries.truncate(limit);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ostium-upnp-audit-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry(outcome: AuditOutcome, port: u16) -> AuditEntry {
        AuditEntry {
            ts: 1.0,
            outcome,
            client_ip: Some("192.168.5.20".parse().unwrap()),
            external_port: Some(port),
            internal_port: Some(8080),
            protocol: Some(UpnpProtocol::Tcp),
            description: "qbittorrent".to_string(),
            detail: String::new(),
        }
    }

    #[test]
    fn entries_append_and_read_back_newest_first() {
        let home = temp_home();

        append(&home, &entry(AuditOutcome::Accepted, 50000)).unwrap();
        append(&home, &entry(AuditOutcome::Deleted, 50001)).unwrap();

        let entries = tail(&home, 10);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].outcome, AuditOutcome::Deleted);
        assert_eq!(entries[1].external_port, Some(50000));
    }

    #[test]
    fn tail_is_capped_and_missing_file_is_empty() {
        let home = temp_home();
        assert!(tail(&home, 10).is_empty());

        for port in 40_000..40_005 {
            append(&home, &entry(AuditOutcome::Accepted, port)).unwrap();
        }

        assert_eq!(tail(&home, 2).len(), 2);
    }

    #[test]
    fn audit_file_is_not_world_readable() {
        let home = temp_home();
        append(&home, &entry(AuditOutcome::Accepted, 50000)).unwrap();

        let mode = fs::metadata(audit_path(&home)).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "audit log must stay owner-only");
    }
}
