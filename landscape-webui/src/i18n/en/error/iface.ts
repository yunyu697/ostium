export default {
  "wiring.interface_readonly":
    "Interface {iface_name} is managed by an app; its wiring settings cannot be changed",
  "iface.apply_failed":
    "Failed to apply {attr} on interface {iface_name}; the change did not take effect",
  "iface.not_found": "Interface {iface_name} not found",
  "iface.delete_kind_mismatch":
    "Interface {iface_name} is not the kind this delete endpoint handles: physical ports, bridges and VLAN sub-interfaces each have their own delete path",
  "iface.delete_failed":
    "Failed to delete interface {iface_name}; the device may be in use",
  "iface.change_would_lockout":
    "Interface {iface_name} is carrying this panel session ({source}); this change would disconnect it and was rejected",
};
