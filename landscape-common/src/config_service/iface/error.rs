use landscape_macro::LdApiError;

/// 接口域错误。
///
/// 只在「命令类」接口上使用：目标是改状态、改配置，对象不存在就必须让调用方看见失败。
/// 删除/清理类接口保持幂等 200，不要往这里塞。
#[derive(thiserror::Error, Debug, LdApiError)]
#[api_error(crate_path = "crate")]
pub enum IfaceError {
    #[error("interface '{iface_name}' not found")]
    #[api_error(id = "iface.not_found", status = 404)]
    NotFound { iface_name: String },

    #[error("interface '{name}' already exists in config")]
    #[api_error(id = "iface.already_exists", status = 409)]
    AlreadyExists { name: String },

    #[error("VLAN id {vlan_id} is outside 1..=4094")]
    #[api_error(id = "iface.invalid_vlan_id", status = 422)]
    InvalidVlanId { vlan_id: u16 },

    /// 父口本身不具备承载 802.1Q 的条件：没有以太网头（PPP / 隧道）、
    /// 本身是网桥或已经是 VLAN 子接口。
    #[error("interface '{name}' cannot host a VLAN: {why}")]
    #[api_error(id = "iface.invalid_vlan_parent", status = 422)]
    InvalidVlanParent { name: String, why: String },

    /// 父口在 WAN 分区。WAN 分区的接口带着 PPPoE / NAT / 拨号等服务，
    /// 在它上面开 VLAN 等于让 VLAN 继承一套 WAN 语义，不是用户想要的。
    #[error("interface '{name}' is in the WAN zone and cannot host standalone VLANs")]
    #[api_error(id = "iface.vlan_parent_zone", status = 409)]
    VlanParentZone { name: String },

    /// 内核允许多个不同名字的 VLAN 设备压在同一个父口、同一个 VID 上，
    /// 两张网卡会收到同一批带 tag 的帧。这种重叠必须在建之前挡掉。
    #[error("VLAN {vlan_id} on '{parent}' is already used by '{holder}'")]
    #[api_error(id = "iface.vlan_slot_taken", status = 409)]
    VlanSlotTaken { parent: String, vlan_id: u16, holder: String },

    /// 接口还挂着 VLAN 子接口。改分区或挂到网桥上都会把子接口变成孤儿
    /// （父口换了 master，子接口仍指着一个已经不承载流量的父口）。
    #[error("interface '{name}' still carries VLAN interface '{child}'")]
    #[api_error(id = "iface.has_vlan_children", status = 409)]
    HasVlanChildren { name: String, child: String },

    /// 归属规则都过了，是内核拒绝建 VLAN（父口被删、权限不足……）。
    #[error("failed to create VLAN '{name}' on '{parent}'")]
    #[api_error(id = "iface.vlan_create_failed", status = 500)]
    VlanCreateFailed { name: String, parent: String },

    /// 归属规则都过了，是内核拒绝改 master（设备正忙、master 不存在……）。
    #[error("failed to update the controller of '{iface_name}'")]
    #[api_error(id = "iface.set_controller_failed", status = 500)]
    SetControllerFailed { iface_name: String },

    /// 设备层属性（wifi 模式、XPS/RPS 位图）没能写进内核。
    ///
    /// 这类属性是「改了网卡本身」而不是「改了配置」：写不进去时必须让调用方看见失败，
    /// 不能把设备没改、配置已改的状态包成 200。
    #[error("failed to apply {attr} on interface '{iface_name}'")]
    #[api_error(id = "iface.apply_failed", status = 500)]
    ApplyFailed { iface_name: String, attr: String },
}
