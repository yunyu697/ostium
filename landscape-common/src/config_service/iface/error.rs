use landscape_macro::LdApiError;

/// 接口域错误。
///
/// 只在「命令类」接口上使用：目标是改状态、改配置，对象不存在就必须让调用方看见失败。
///
/// 删除类接口的口径是「**有事可做就成功、无事可做就报错**」：
/// - 配置行还在（即使内核 link 已消失，例如父口被移除、重启后 link 没回来）→ 清库，200；
/// - 配置行和内核 link 都不在 → 这次删除什么都没删到（名字写错、对象已不存在），返 404，
///   不许把「什么都没发生」包成成功；
/// - 对象存在但**类型不对**（拿 `/bridge` 删一个物理口、拿 `/vlan` 删一个网桥）→ 409：
///   这条以前是直接按名字删 link，会把物理口的 WAN 配置一起带走。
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

    /// 用错了删除入口：拿 `/bridge` 删一个物理口 / VLAN 子接口，或拿 `/vlan` 删别的类型。
    ///
    /// 两种删除在内核侧都只是「按名字删 link」，不查类型就会把无关设备连同它的
    /// 分区、服务、静态地址配置一起删掉。
    #[error("interface '{iface_name}' is a {actual}, cannot be deleted as a {expected}")]
    #[api_error(id = "iface.delete_kind_mismatch", status = 409)]
    DeleteKindMismatch { iface_name: String, expected: String, actual: String },

    /// 对象确实在，但内核拒绝删除（设备正忙、权限不足……）。以前这种情况包成 200。
    #[error("failed to delete interface '{iface_name}'")]
    #[api_error(id = "iface.delete_failed", status = 500)]
    DeleteFailed { iface_name: String },
}
