use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

pub use landscape_macro::LdApiError;

pub mod api_response;
pub mod args;
pub mod lan_service;

pub mod concurrency;
pub mod config;
pub mod config_service;
pub mod ddns;
pub mod dev;
pub mod dhcp;
pub mod docker;
pub mod ebpf;
pub mod error;
pub mod event;
pub mod flow;
pub mod geo_cli;
pub mod sys_config;

pub mod memtrack;
pub mod metric;
pub mod network;
pub mod observability;

pub mod self_monitor;

pub mod service;

pub mod auth;
pub mod cert;
pub mod dns;

pub mod database;
pub mod net_proto;
pub mod pty;

pub mod net;
pub mod sys_service;
pub mod test;
pub mod utils;
pub mod wan_link;
pub mod wan_service;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Home Path
pub const OSTIUM_CONFIG_DIR_NAME: &str = ".ostium";
/// 旧版配置目录。升级时继续识别，避免把已有安装当成未初始化。
pub const LEGACY_LANDSCAPE_CONFIG_DIR_NAME: &str = ".landscape-router";

/// sys token
pub const OSTIUM_SYS_TOKEN_FILE_NAME: &str = "ostium_api_token";
pub const LEGACY_LANDSCAPE_SYS_TOKEN_FILE_NAME: &str = "landscape_api_token";

/// Config file
pub const OSTIUM_CONFIG_FILE_NAME: &str = "ostium.toml";
pub const LEGACY_LANDSCAPE_CONFIG_FILE_NAME: &str = "landscape.toml";
/// init lock file name
pub const OSTIUM_INIT_LOCK_FILE_NAME: &str = "ostium_init.lock";
pub const LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME: &str = "landscape_init.lock";
/// init file name
pub const OSTIUM_INIT_FILE_NAME: &str = "ostium_init.toml";
pub const LEGACY_LANDSCAPE_INIT_FILE_NAME: &str = "landscape_init.toml";

// 旧代码仍通过这些别名引用当前（Ostium）名称；旧文件名单独用 LEGACY_*。
pub const LANDSCAPE_CONFIG_DIR_NAME: &str = OSTIUM_CONFIG_DIR_NAME;
pub const LANDSCAPE_SYS_TOKEN_FILE_ANME: &str = OSTIUM_SYS_TOKEN_FILE_NAME;
pub const LAND_CONFIG: &str = OSTIUM_CONFIG_FILE_NAME;
pub const INIT_LOCK_FILE_NAME: &str = OSTIUM_INIT_LOCK_FILE_NAME;
pub const INIT_FILE_NAME: &str = OSTIUM_INIT_FILE_NAME;

pub const TLS_DEFAULT_CERT: &str = "cert.pem";
pub const TLS_DEFAULT_KEY: &str = "key.pem";

/// NAMESPACE SOCK
pub const NAMESPACE_REGISTER_SOCK_PATH: &str = "unix_link";
pub const NAMESPACE_REGISTER_SOCK_PATH_IN_DOCKER: &str = "ld_unix_link";
pub const NAMESPACE_REGISTER_SOCK: &str = "register.sock";

/// LOG Path
pub const LANDSCAPE_LOG_DIR_NAME: &str = "logs";
/// web resource
pub const LANDSCAPE_WEBROOT_DIR_NAME: &str = "static";
// --- Metric Settings ---
pub const LANDSCAPE_METRIC_DIR_NAME: &str = "metric";
/// Metric 持久化库版本号。
///
/// 版本机制约定:metric 库**不兼容旧数据、不做迁移或原地修改**。当表结构/存储格式
/// 需要变更时,递增该版本号;启动即创建新的 `metrics_v{version}_connect.sqlite` 与
/// `metrics_v{version}_dns.sqlite` 文件,旧版本文件自然弃用(不会自动删除)。
///
/// 容量控制:主库大小由 `max_page_count`(≈ 上限 − WAL 预留)硬性封顶,写入触顶时
/// 触发 SQLITE_FULL 并走热回收;cleanup 以容量上限的 90% 为清理目标提前删除最旧
/// 数据,收敛判定基于主库逻辑占用(`page_count - freelist_count`,见
/// `landscape-metric::sink::persistent::sqlite::logical_main_size_bytes`)。
/// `auto_vacuum = INCREMENTAL` 仅对空库首次创建生效(WAL 落盘后即被忽略),
/// 删除后的物理缩容由 checkpoint + incremental_vacuum 尽力完成,非硬性保证。
pub const LANDSCAPE_METRIC_DB_VERSION: u32 = 17;

// Metric Retention Defaults
pub const DEFAULT_METRIC_CONNECT_1M_RETENTION_DAYS: u64 = 1;
pub const DEFAULT_METRIC_CONNECT_1H_RETENTION_DAYS: u64 = 7;
pub const DEFAULT_METRIC_CONNECT_1D_RETENTION_DAYS: u64 = 30;
/// 0 表示不限制 conn_summaries 行数。
pub const DEFAULT_METRIC_CONNECT_SUMMARY_MAX_ROWS: u64 = 500_000;
pub const DEFAULT_METRIC_CONNECT_DB_MAX_BYTES: u64 = 512 * 1024 * 1024;
pub const DEFAULT_DNS_METRIC_RETENTION_DAYS: u64 = 7;
/// 1m 预聚合桶保留期:桶行数少、体积小,可支撑比原始行更长的图表保留期。
pub const DEFAULT_DNS_METRIC_1M_RETENTION_DAYS: u64 = 30;
pub const DEFAULT_DNS_METRIC_DB_MAX_BYTES: u64 = 1024 * 1024 * 1024;
pub const DEFAULT_METRIC_CONNECT_SECOND_WINDOW_MINUTES: u64 = 5;

// Metric Performance & Storage Defaults
pub const DEFAULT_METRIC_WRITE_BATCH_SIZE: usize = 20_000;
pub const DEFAULT_METRIC_WRITE_FLUSH_INTERVAL_SECS: u64 = 30;
pub const DEFAULT_METRIC_CLEANUP_TIME_BUDGET_MS: u64 = 2_000;
pub const DEFAULT_METRIC_CLEANUP_SLICE_WINDOW_SECS: u64 = 300;

pub const MIN_METRIC_DB_MAX_MB: u64 = 16;
pub const MAX_METRIC_DB_MAX_MB: u64 = 1024 * 1024;

// --- DNS Settings ---
pub const DEFAULT_DNS_CACHE_CAPACITY: u32 = 4096;
pub const DEFAULT_DNS_CACHE_TTL: u32 = 24 * 60 * 60;
pub const DEFAULT_DNS_NEGATIVE_CACHE_TTL: u32 = 120;
pub const DEFAULT_DNS_DOH_LISTEN_PORT: u16 = 6053;
/// Port shared by plain DNS/UDP and DNS/TCP.
pub const DNS_LISTEN_PORT: u16 = 53;
pub const DEFAULT_LAN_HOSTNAME_ENABLE: bool = true;
pub const DEFAULT_DNS_LAN_SUFFIX: &str = "lan";

// --- Time Settings ---
pub const DEFAULT_TIME_ENABLE: bool = false;
pub const DEFAULT_TIME_SERVERS: &[&str] =
    &["ntp.aliyun.com:123", "time.cloudflare.com:123", "pool.ntp.org:123"];
pub const DEFAULT_TIME_FALLBACK_SERVER: &str = "pool.ntp.org:123";
pub const DEFAULT_TIME_SYNC_INTERVAL_SECS: u64 = 3600;
pub const DEFAULT_TIME_TIMEOUT_SECS: u64 = 3;
pub const DEFAULT_TIME_STEP_THRESHOLD_MS: u64 = 500;
pub const DEFAULT_TIME_SAMPLES_PER_SERVER: u8 = 3;

#[cfg(debug_assertions)]
pub const DEFAULT_METRIC_CLEANUP_INTERVAL_SECS: u64 = 60;
#[cfg(not(debug_assertions))]
pub const DEFAULT_METRIC_CLEANUP_INTERVAL_SECS: u64 = 300;

/// 返回默认配置目录。已有旧目录且没有新目录时继续使用旧目录，
/// 让直接替换二进制的升级仍能读到原配置；新安装统一落到 `.ostium`。
pub fn default_config_home() -> Option<PathBuf> {
    let home = homedir::my_home().ok().flatten()?;
    let ostium = home.join(OSTIUM_CONFIG_DIR_NAME);
    if ostium.exists() {
        return Some(ostium);
    }
    let legacy = home.join(LEGACY_LANDSCAPE_CONFIG_DIR_NAME);
    if legacy.exists() {
        return Some(legacy);
    }
    Some(ostium)
}

/// 按顺序返回第一个存在的文件，用于新旧文件名兼容读取。
pub fn first_existing(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|name| dir.join(name)).find(|path| path.exists())
}

pub fn existing_init_lock_path(dir: &Path) -> Option<PathBuf> {
    first_existing(dir, &[OSTIUM_INIT_LOCK_FILE_NAME, LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME])
}

pub fn existing_init_file_path(dir: &Path) -> Option<PathBuf> {
    first_existing(dir, &[OSTIUM_INIT_FILE_NAME, LEGACY_LANDSCAPE_INIT_FILE_NAME])
}

pub fn existing_db_path(dir: &Path) -> Option<PathBuf> {
    first_existing(dir, &[OSTIUM_DB_SQLITE_NAME, LEGACY_LANDSCAPE_DB_SQLITE_NAME])
}

pub fn existing_sys_token_path(dir: &Path) -> Option<PathBuf> {
    first_existing(dir, &[OSTIUM_SYS_TOKEN_FILE_NAME, LEGACY_LANDSCAPE_SYS_TOKEN_FILE_NAME])
}

/// default sqlite path
pub const OSTIUM_DB_SQLITE_NAME: &str = "ostium_db.sqlite";
pub const LEGACY_LANDSCAPE_DB_SQLITE_NAME: &str = "landscape_db.sqlite";
pub const LANDSCAPE_DB_SQLITE_NAME: &str = OSTIUM_DB_SQLITE_NAME;
/// LOG Path
pub const LANDSCAPE_HOSTAPD_TMP_DIR: &str = "hostapd_tmp";
/// GEO cache sqlite databases (site/ip) path
pub const LANDSCAPE_GEO_CACHE_DIR: &str = "geo/cache";
/// GEO raw source files (downloaded originals, format as configured) path
pub const LANDSCAPE_GEO_RAW_DIR: &str = "geo/raw";
/// Transformed geo snapshots used as durable rebuild sources.
pub const LANDSCAPE_GEO_SNAPSHOT_DIR: &str = "geo/snapshots";

/// Ostium default lan bridge name
pub const LANDSCAPE_DEFAULT_LAN_NAME: &str = "br_lan";

pub const LANDSCAPE_DEFAULE_LAN_DHCP_SERVER_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 5, 1);
pub const LANDSCAPE_DEFAULT_LAN_DHCP_SERVER_NETMASK: u8 = 24_u8;
pub const LANDSCAPE_DEFAULE_LAN_DHCP_RANGE_START: Ipv4Addr = Ipv4Addr::new(192, 168, 5, 100);

pub const LANDSCAPE_DEFAULE_DHCP_V4_CLIENT_PORT: u16 = 68;
pub const LANDSCAPE_DEFAULE_DHCP_V4_SERVER_PORT: u16 = 67;

pub const LANDSCAPE_DEFAULE_DHCP_V6_CLIENT_PORT: u16 = 546;
pub const LANDSCAPE_DEFAULE_DHCP_V6_SERVER_PORT: u16 = 547;

#[cfg(debug_assertions)]
pub const LANDSCAPE_DHCP_DEFAULT_ADDRESS_LEASE_TIME: u32 = 40;

#[cfg(not(debug_assertions))]
pub const LANDSCAPE_DHCP_DEFAULT_ADDRESS_LEASE_TIME: u32 = 60 * 60 * 12;

pub const SYSCTL_IPV6_RA_ACCEPT_PATTERN: &str = "net.ipv6.conf.{}.accept_ra";
pub const SYSCTL_IPV4_RP_FILTER_PATTERN: &str = "net.ipv4.conf.{}.rp_filter";

// 1
pub const SYSCTL_IPV4_ARP_IGNORE_PATTERN: &str = "net.ipv4.conf.{}.arp_ignore";
// 2
pub const SYSCTL_IPV4_ARP_ANNOUNCE_PATTERN: &str = "net.ipv4.conf.{}.arp_announce";

#[cfg(debug_assertions)]
pub const LAND_ARP_SCAN_INTERVAL: u64 = 1000 * 60 * 5;

#[cfg(not(debug_assertions))]
pub const LAND_ARP_SCAN_INTERVAL: u64 = 1000 * 60 * 60;
