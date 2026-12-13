use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config_service::geo::GeoConfigKey;
use crate::database::repository::LandscapeDBStore;
use crate::flow::ip_mark::IpConfig;
use crate::utils::id::gen_database_uuid;
use crate::utils::time::get_f64_timestamp;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FirewallBlacklistSource {
    GeoKey(GeoConfigKey),
    Config(IpConfig),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct FirewallBlacklistConfig {
    #[serde(default = "gen_database_uuid")]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub id: Uuid,
    pub name: Option<String>,
    pub enable: bool,
    pub source: Vec<FirewallBlacklistSource>,
    pub remark: String,
    #[serde(default = "get_f64_timestamp")]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub update_at: f64,
    /// Temporary ban deadline (unix seconds). `None` means permanent.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub expires_at: Option<f64>,
}

impl FirewallBlacklistConfig {
    /// Stable datapath slot used in `firewall_action.mark`. Low 32 bits of
    /// the UUID; collisions are remote (<1 in 65k with a handful of rules).
    pub fn rule_slot(&self) -> u32 {
        self.id.as_u128() as u32
    }

    pub fn is_expired_at(&self, now: f64) -> bool {
        matches!(self.expires_at, Some(deadline) if deadline <= now)
    }
}

impl LandscapeDBStore<Uuid> for FirewallBlacklistConfig {
    fn get_id(&self) -> Uuid {
        self.id
    }
    fn get_update_at(&self) -> f64 {
        self.update_at
    }
    fn set_update_at(&mut self, ts: f64) {
        self.update_at = ts;
    }
}

crate::impl_trivial_validatable!(FirewallBlacklistConfig);

#[cfg(test)]
mod tests {
    use super::FirewallBlacklistConfig;
    use uuid::Uuid;

    fn rule(id: Uuid, expires_at: Option<f64>) -> FirewallBlacklistConfig {
        FirewallBlacklistConfig {
            id,
            name: None,
            enable: true,
            source: vec![],
            remark: String::new(),
            update_at: 0.0,
            expires_at,
        }
    }

    #[test]
    fn temporary_ban_expires_at_the_deadline() {
        let config = rule(Uuid::new_v4(), Some(1_000.0));
        assert!(!config.is_expired_at(999.0));
        assert!(config.is_expired_at(1_000.0));
    }

    #[test]
    fn permanent_ban_never_expires() {
        let config = rule(Uuid::new_v4(), None);
        assert!(!config.is_expired_at(f64::MAX / 2.0));
    }

    #[test]
    fn rule_slot_is_stable_and_distinct() {
        let first = rule(Uuid::from_u128(1), None);
        let second = rule(Uuid::from_u128(2), None);
        assert_eq!(first.rule_slot(), first.rule_slot());
        assert_ne!(first.rule_slot(), second.rule_slot());
        assert_eq!(first.rule_slot(), 1);
    }
}
