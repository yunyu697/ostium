use serde::{Deserialize, Serialize};

use super::wifi::LandscapeWifiInterface;
use crate::config_service::iface::{IfaceZoneType, NetworkIfaceConfig};
use crate::dev::LandscapeInterface;

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BridgeCreate {
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct VlanCreate {
    /// 新建 VLAN 子接口名，例如 `eth0.100`。
    pub name: String,
    /// 父物理网口名，例如 `eth0`。
    pub parent: String,
    /// 802.1Q VID，1..=4094。
    pub vlan_id: u16,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub zone_type: IfaceZoneType,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub enable_in_boot: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct AddController {
    pub link_name: String,
    pub link_ifindex: u32,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true, nullable = true))]
    pub master_name: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true, nullable = true))]
    pub master_ifindex: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ChangeZone {
    pub iface_name: String,
    pub zone: IfaceZoneType,
    /// 该口正承载当前面板会话时，操作员看过「会立刻断线」的说明后才由前端置 true。
    /// 后端不拿它当依据，只拿它当放行条件：判据本身来自内核地址，不是前端自报。
    #[serde(default)]
    pub confirm_lockout: bool,
}

#[derive(Serialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct IfaceTopology {
    #[serde(flatten)]
    pub config: NetworkIfaceConfig,
    #[serde(flatten)]
    pub status: LandscapeInterface,
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub wifi_info: Option<LandscapeWifiInterface>,
}

#[derive(Serialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct IfaceInfo {
    pub config: NetworkIfaceConfig,
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub status: Option<LandscapeInterface>,
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub wifi_info: Option<LandscapeWifiInterface>,
}

#[derive(Serialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RawIfaceInfo {
    pub status: LandscapeInterface,
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub wifi_info: Option<LandscapeWifiInterface>,
}

#[derive(Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct IfacesInfo {
    pub managed: Vec<IfaceInfo>,
    pub unmanaged: Vec<RawIfaceInfo>,
}
