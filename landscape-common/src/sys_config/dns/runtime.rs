use serde::{Deserialize, Serialize};

use super::config::{LandscapeDnsCacheConfig, LandscapeDohConfig};
use crate::dns::error::DnsServiceError;
use crate::sys_config::{RuntimeConfigSource, runtime::repair_on_error};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CacheRuntimeConfig {
    pub cache_capacity: u32,
    pub cache_ttl: u32,
    pub negative_cache_ttl: u32,
    /// Optional AdGuard Home filtering hop. Off by default; when on, the
    /// resolver sends the query to `127.0.0.1:<adguard_port>` first and falls
    /// back to its own upstream on timeout or SERVFAIL.
    #[serde(default)]
    pub adguard_filter: bool,
    #[serde(default = "default_adguard_port")]
    pub adguard_port: u16,
}

pub const DEFAULT_ADGUARD_FILTER_PORT: u16 = 5353;

fn default_adguard_port() -> u16 {
    DEFAULT_ADGUARD_FILTER_PORT
}

impl Default for CacheRuntimeConfig {
    fn default() -> Self {
        Self {
            cache_capacity: crate::DEFAULT_DNS_CACHE_CAPACITY,
            cache_ttl: crate::DEFAULT_DNS_CACHE_TTL,
            negative_cache_ttl: crate::DEFAULT_DNS_NEGATIVE_CACHE_TTL,
            adguard_filter: false,
            adguard_port: DEFAULT_ADGUARD_FILTER_PORT,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DohRuntimeConfig {
    pub listen_port: u16,
    pub http_endpoint: String,
}

impl RuntimeConfigSource for LandscapeDnsCacheConfig {
    type Runtime = CacheRuntimeConfig;
    type Error = DnsServiceError;

    fn validate(&self) -> Result<(), Self::Error> {
        if self.adguard_filter.unwrap_or(false) {
            let port = self.adguard_port.unwrap_or(DEFAULT_ADGUARD_FILTER_PORT);
            if port == crate::DNS_LISTEN_PORT || port < 1024 {
                return Err(DnsServiceError::AdguardPortConflict { port });
            }
        }
        Ok(())
    }

    fn build_runtime(&self) -> CacheRuntimeConfig {
        CacheRuntimeConfig {
            cache_capacity: self.capacity.unwrap_or(crate::DEFAULT_DNS_CACHE_CAPACITY),
            cache_ttl: self.ttl.unwrap_or(crate::DEFAULT_DNS_CACHE_TTL),
            negative_cache_ttl: self.negative_ttl.unwrap_or(crate::DEFAULT_DNS_NEGATIVE_CACHE_TTL),
            adguard_filter: self.adguard_filter.unwrap_or(false),
            adguard_port: self.adguard_port.unwrap_or(DEFAULT_ADGUARD_FILTER_PORT),
        }
    }
}

// DNS/UDP and DNS/TCP own port 53; DoH must use a different port.
fn checked_doh_port(port: u16) -> Result<u16, DnsServiceError> {
    if port == crate::DNS_LISTEN_PORT {
        Err(DnsServiceError::DohPortConflict { port })
    } else {
        Ok(port)
    }
}

impl RuntimeConfigSource for LandscapeDohConfig {
    type Runtime = DohRuntimeConfig;
    type Error = DnsServiceError;

    fn validate(&self) -> Result<(), Self::Error> {
        if let Some(port) = self.listen_port {
            checked_doh_port(port)?;
        }
        Ok(())
    }

    fn build_runtime(&self) -> DohRuntimeConfig {
        DohRuntimeConfig {
            listen_port: repair_on_error(
                "dns.doh",
                "listen_port",
                checked_doh_port(self.listen_port.unwrap_or(crate::DEFAULT_DNS_DOH_LISTEN_PORT)),
                crate::DEFAULT_DNS_DOH_LISTEN_PORT,
                "using default port",
            ),
            http_endpoint: self.http_endpoint.clone().unwrap_or_else(|| "/dns-query".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AGENTS §11 R-db7c80c5：过滤开关默认关闭，未显式开启时运行时也不会走过滤跳。
    #[test]
    fn filter_defaults_off_and_runtime_port_is_5353() {
        let section = LandscapeDnsCacheConfig::default();
        assert_eq!(section.adguard_filter, None);
        let runtime = section.build_runtime();
        assert!(!runtime.adguard_filter);
        assert_eq!(runtime.adguard_port, DEFAULT_ADGUARD_FILTER_PORT);
        assert_eq!(DEFAULT_ADGUARD_FILTER_PORT, 5353);

        let conflict = LandscapeDnsCacheConfig {
            adguard_filter: Some(true),
            adguard_port: Some(crate::DNS_LISTEN_PORT),
            ..Default::default()
        };
        assert!(conflict.validate().is_err());
    }
}
