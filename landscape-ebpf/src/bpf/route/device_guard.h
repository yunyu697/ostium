#ifndef __LD_DEVICE_GUARD_H__
#define __LD_DEVICE_GUARD_H__
#include <vmlinux.h>
#include <bpf/bpf_helpers.h>

#include "base/landscape.h"

// Per-device forwarding block for the C2 device-governance controls.
//
// The nft `inet ostium_device_guard` table only sees packets that reach
// netfilter. The LAN ingress program redirects at TC before routing, so a
// blocked device's packets never enter the `forward` hook. This map is the
// authoritative block on that path: user space mirrors every active control
// MAC into it and the ingress program drops the packet before any route
// lookup. The nft table stays as the fallback for paths that do not run the
// eBPF redirect (and as an operator-visible record).
//
// Key = source MAC (6 bytes, wire order). An absent key means "allow", so an
// unarmed guard costs one failed lookup per LAN packet.
struct device_guard_mac_key {
    u8 octets[6];
};

struct {
    __uint(type, BPF_MAP_TYPE_HASH);
    __type(key, struct device_guard_mac_key);
    __type(value, u8);
    __uint(max_entries, 1024);
    __uint(map_flags, BPF_F_NO_PREALLOC);
} device_guard_blocked_mac SEC(".maps");

static __always_inline bool device_guard_mac_blocked(struct __sk_buff *skb) {
    struct device_guard_mac_key key = {0};
    if (bpf_skb_load_bytes(skb, 6, &key.octets, 6) != 0) return false;
    return bpf_map_lookup_elem(&device_guard_blocked_mac, &key) != NULL;
}

#endif /* __LD_DEVICE_GUARD_H__ */
