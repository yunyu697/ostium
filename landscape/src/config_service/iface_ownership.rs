//! 接口归属规则：分区（zone）、VLAN 父子、网桥成员。
//!
//! 这些判据过去散在各个写入口（建 VLAN、改分区、挂网桥、访客网络向导），
//! 任一入口漏判都会留下自相矛盾的现场：VLAN 的父口被拉进 WAN、
//! 已经挂着 VLAN 子接口的网口被挂到别的网桥上、两张不同名字的 VLAN
//! 抢同一个 (父口, VID)。这里收成纯函数，由写入口在内核变更与落库之前调用。
//!
//! 返回值直接用 [`IfaceError`]（带 api id），前端可按码分支。

use landscape_common::config_service::iface::{
    CreateDevType, IfaceError, IfaceZoneType, NetworkIfaceConfig,
};
use landscape_common::dev::{DeviceKind, LandscapeInterface};

/// 父口能否承载一个独立 VLAN 子接口。
///
/// `parent_config` 是父口的配置记录（可能还没有，比如刚插上的网卡）；
/// `lan_bridge` 是默认 LAN 网桥名——挂在它下面的成员仍然可以开 VLAN，
/// 这是「单臂」拓扑，不属于「父口被别的网桥占用」。
pub fn vlan_parent_violation(
    parent: &LandscapeInterface,
    parent_config: Option<&NetworkIfaceConfig>,
    lan_bridge: &str,
) -> Option<IfaceError> {
    if parent.is_lo() {
        return Some(invalid_parent(parent, "it is the loopback interface"));
    }
    if !parent.has_eth_header() {
        return Some(invalid_parent(parent, "it does not carry an Ethernet header"));
    }
    match parent.dev_kind {
        DeviceKind::Bridge => {
            return Some(invalid_parent(parent, "it is a bridge"));
        }
        DeviceKind::Vlan => {
            return Some(invalid_parent(parent, "it is itself a VLAN interface"));
        }
        _ => {}
    }
    if parent_config.is_some_and(|config| config.zone_type == IfaceZoneType::Wan) {
        return Some(IfaceError::VlanParentZone { name: parent.name.clone() });
    }
    if let Some(master_id) = parent.controller_id {
        let master_name = parent_config.and_then(|config| config.controller_name.clone());
        if master_name.as_deref() != Some(lan_bridge) {
            let why = match master_name {
                Some(name) => format!("it is enslaved to bridge '{name}'"),
                None => format!("it is enslaved to bridge #{master_id}"),
            };
            return Some(invalid_parent(parent, why));
        }
    }
    None
}

fn invalid_parent(parent: &LandscapeInterface, why: impl Into<String>) -> IfaceError {
    IfaceError::InvalidVlanParent { name: parent.name.clone(), why: why.into() }
}

/// 同一个父口的同一个 VID 是否已经被别的 VLAN 占着。
///
/// 内核允许 `eth0.10` 和 `trunk0.10`（同为 eth0 的 VLAN 10、名字不同）同时存在，
/// 两张网卡会收到同一批带 tag 的帧。配置侧和内核侧都要查：
/// 配置侧能抓到「建了一半失败、只留下配置」的残留，内核侧能抓到手工 `ip link add` 建的。
pub fn vlan_slot_conflict(
    configs: &[NetworkIfaceConfig],
    devices: &[LandscapeInterface],
    parent_name: &str,
    parent_index: u32,
    vlan_id: u16,
) -> Option<IfaceError> {
    let stored = configs.iter().find(|config| {
        config.create_dev_type == CreateDevType::Vlan
            && config.vlan_parent.as_deref() == Some(parent_name)
            && config.vlan_id == Some(vlan_id)
    });
    let live = devices.iter().find(|device| {
        matches!(&device.dev_kind, DeviceKind::Vlan)
            && device.vlan_id == Some(vlan_id)
            && device.peer_link_id == Some(parent_index)
    });
    stored.map(|config| config.name.clone()).or_else(|| live.map(|device| device.name.clone())).map(
        |holder| IfaceError::VlanSlotTaken { parent: parent_name.to_string(), vlan_id, holder },
    )
}

/// 接口是否还挂着 VLAN 子接口，返回那个子接口的名字。
///
/// `index` 是内核侧的 ifindex（接口可能在配置里没有记录），没有就只查配置侧。
pub fn vlan_child_of(
    configs: &[NetworkIfaceConfig],
    devices: &[LandscapeInterface],
    name: &str,
    index: Option<u32>,
) -> Option<String> {
    let stored = configs.iter().find(|config| {
        config.create_dev_type == CreateDevType::Vlan && config.vlan_parent.as_deref() == Some(name)
    });
    if let Some(config) = stored {
        return Some(config.name.clone());
    }
    let index = index?;
    devices
        .iter()
        .find(|device| {
            matches!(&device.dev_kind, DeviceKind::Vlan) && device.peer_link_id == Some(index)
        })
        .map(|device| device.name.clone())
}

/// 把「还挂着子接口」转成带 api id 的错误，供改分区、挂网桥这类会破坏父口的入口使用。
pub fn vlan_children_violation(
    configs: &[NetworkIfaceConfig],
    devices: &[LandscapeInterface],
    name: &str,
    index: Option<u32>,
) -> Option<IfaceError> {
    vlan_child_of(configs, devices, name, index)
        .map(|child| IfaceError::HasVlanChildren { name: name.to_string(), child })
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::dev::{DevState, DeviceType};

    fn eth(name: &str, index: u32) -> LandscapeInterface {
        LandscapeInterface {
            name: name.to_string(),
            index,
            mac: Some(landscape_common::net::MacAddr(2, 0, 0, 0, 0, index as u8)),
            perm_mac: None,
            dev_type: DeviceType::Ethernet,
            dev_kind: DeviceKind::UnKnow,
            dev_status: DevState::Up,
            controller_id: None,
            carrier: true,
            netns_id: None,
            peer_link_id: None,
            vlan_id: None,
            is_wireless: false,
        }
    }

    fn vlan_dev(name: &str, index: u32, parent_index: u32, vlan_id: u16) -> LandscapeInterface {
        LandscapeInterface {
            dev_kind: DeviceKind::Vlan,
            peer_link_id: Some(parent_index),
            vlan_id: Some(vlan_id),
            ..eth(name, index)
        }
    }

    fn iface_config(name: &str, zone: IfaceZoneType) -> NetworkIfaceConfig {
        NetworkIfaceConfig {
            name: name.to_string(),
            zone_type: zone,
            ..NetworkIfaceConfig::crate_bridge(name.to_string(), None)
        }
    }

    fn vlan_config(name: &str, parent: &str, vlan_id: u16) -> NetworkIfaceConfig {
        NetworkIfaceConfig::crate_vlan(name.to_string(), parent.to_string(), vlan_id, None)
    }

    #[test]
    fn plain_ethernet_can_host_a_vlan() {
        let parent = eth("eth0", 2);
        assert!(vlan_parent_violation(&parent, None, "br_lan").is_none());
        let lan_member = iface_config("eth0", IfaceZoneType::Lan);
        assert!(vlan_parent_violation(&parent, Some(&lan_member), "br_lan").is_none());
    }

    #[test]
    fn non_l2_parents_are_rejected() {
        let mut ppp = eth("ppp0", 3);
        ppp.mac = None;
        assert!(matches!(
            vlan_parent_violation(&ppp, None, "br_lan"),
            Some(IfaceError::InvalidVlanParent { .. })
        ));

        let mut lo = eth("lo", 1);
        lo.mac = None;
        assert!(matches!(
            vlan_parent_violation(&lo, None, "br_lan"),
            Some(IfaceError::InvalidVlanParent { .. })
        ));

        let mut bridge = eth("br0", 4);
        bridge.dev_kind = DeviceKind::Bridge;
        assert!(matches!(
            vlan_parent_violation(&bridge, None, "br_lan"),
            Some(IfaceError::InvalidVlanParent { .. })
        ));

        let vlan = vlan_dev("eth0.10", 5, 2, 10);
        assert!(matches!(
            vlan_parent_violation(&vlan, None, "br_lan"),
            Some(IfaceError::InvalidVlanParent { .. })
        ));
    }

    #[test]
    fn wan_parent_is_rejected_but_unassigned_is_not() {
        let parent = eth("eth0", 2);
        let wan = iface_config("eth0", IfaceZoneType::Wan);
        assert!(matches!(
            vlan_parent_violation(&parent, Some(&wan), "br_lan"),
            Some(IfaceError::VlanParentZone { .. })
        ));
        let undefined = iface_config("eth0", IfaceZoneType::Undefined);
        assert!(vlan_parent_violation(&parent, Some(&undefined), "br_lan").is_none());
    }

    #[test]
    fn enslaved_parent_only_survives_on_the_lan_bridge() {
        let mut parent = eth("eth0", 2);
        parent.controller_id = Some(9);
        let mut member = iface_config("eth0", IfaceZoneType::Lan);
        member.controller_name = Some("br_custom".into());
        assert!(matches!(
            vlan_parent_violation(&parent, Some(&member), "br_lan"),
            Some(IfaceError::InvalidVlanParent { .. })
        ));

        // 只在配置里写着挂在 br_lan 下，仍然允许单臂 VLAN。
        let mut on_lan = member.clone();
        on_lan.controller_name = Some("br_lan".into());
        assert!(vlan_parent_violation(&parent, Some(&on_lan), "br_lan").is_none());

        // 内核里有 master、配置里没有记录（手工 ip link set master）：一律拒绝。
        assert!(matches!(
            vlan_parent_violation(&parent, None, "br_lan"),
            Some(IfaceError::InvalidVlanParent { .. })
        ));
    }

    #[test]
    fn duplicate_parent_and_vid_is_rejected_from_config_and_kernel() {
        let configs = [vlan_config("eth0.10", "eth0", 10)];
        let devices: [LandscapeInterface; 0] = [];
        assert!(matches!(
            vlan_slot_conflict(&configs, &devices, "eth0", 2, 10),
            Some(IfaceError::VlanSlotTaken { holder, .. }) if holder == "eth0.10"
        ));
        assert!(vlan_slot_conflict(&configs, &devices, "eth0", 2, 11).is_none());
        assert!(vlan_slot_conflict(&configs, &devices, "eth1", 3, 10).is_none());

        // 手工建的、没进配置的 VLAN 同样占位。
        let external = [vlan_dev("vlan-manual", 7, 2, 10)];
        assert!(matches!(
            vlan_slot_conflict(&[], &external, "eth0", 2, 10),
            Some(IfaceError::VlanSlotTaken { holder, .. }) if holder == "vlan-manual"
        ));
        // 同一个 VID 压在不同父口上不冲突。
        assert!(vlan_slot_conflict(&[], &external, "eth1", 3, 10).is_none());
    }

    #[test]
    fn children_are_found_from_config_and_from_kernel() {
        let configs = [vlan_config("eth0.10", "eth0", 10)];
        let devices: [LandscapeInterface; 0] = [];
        assert_eq!(vlan_child_of(&configs, &devices, "eth0", Some(2)), Some("eth0.10".into()));
        assert_eq!(vlan_child_of(&configs, &devices, "eth1", Some(3)), None);

        // 配置里没有、内核里有的子接口也要拦：否则改分区后它变成孤儿。
        let live = [vlan_dev("vlan-manual", 7, 2, 11)];
        assert_eq!(vlan_child_of(&[], &live, "eth0", Some(2)), Some("vlan-manual".into()));
        // 拿不到 ifindex 时只信配置，不能猜。
        assert_eq!(vlan_child_of(&[], &live, "eth0", None), None);
    }
}
