export default {
  "wiring.interface_readonly":
    "接口 {iface_name} 由应用接线托管，不能直接改区域或上级",
  "iface.apply_failed": "接口 {iface_name} 的 {attr} 没能写入内核，改动未生效",
  "iface.not_found": "找不到接口 {iface_name}",
  "iface.delete_kind_mismatch":
    "接口 {iface_name} 的类型与这个删除入口不符：物理接口 / 网桥 / VLAN 子接口各走各的删除入口",
  "iface.delete_failed": "接口 {iface_name} 删除失败，设备可能正被占用",
  "iface.change_would_lockout":
    "接口 {iface_name} 正承载当前面板连接（{source}），这项改动会立刻断线，已拒绝",
};
