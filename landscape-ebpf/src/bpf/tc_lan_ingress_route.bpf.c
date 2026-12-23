#include <vmlinux.h>

#include <bpf/bpf_endian.h>
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>
#include <bpf/bpf_core_read.h>

#include "base/landscape.h"
#include "route/route4_path.h"
#include "route/route4_lan_default.h"
#include "nat_v4/nat4_reply_bypass.h"
#include "route/route4_lan_scope.h"
#include "route/lan_default_drop.h"
#include "route/route6_lan_scope.h"
#include "route/route6_path.h"
#include "route/route4_context.h"
#include "route/route6_context.h"
#include "route/device_guard.h"
#include "route/neigh_learn.h"

#include "chain/tc_cb.h"
#include "chain/tc_handoff.h"

char LICENSE[] SEC("license") = "GPL";

const volatile u32 current_l3_offset = 14;

#define TC_LAN_INGRESS_V4_SLOT 0
#define TC_LAN_INGRESS_V6_SLOT 1

static __always_inline int tc_route4_pick_wan_in_lan(struct __sk_buff *skb, u32 current_l3_offset,
                                                     const struct route4_context *context,
                                                     const u32 flow_id,
                                                     const int skip_lan_default) {
    const u32 resolved_flow_id = get_flow_id(flow_id);

    struct route4_slot_key slot_key = {
        .flow_id = resolved_flow_id,
        .slot = route4_target_slot(context->daddr),
    };
    struct route4_target_info *target_info = NULL;
    // A group/device scope claims its own CIDR slice: match the *source* first,
    // so a client that belongs to a scope never follows the whole-LAN default.
    // `skip_lan_default` marks a static-NAT/DMZ return packet: the LAN default
    // (proxy TUN) and the per-source scopes describe client egress, and a NAT
    // reply is not client egress — it must leave on the physical WAN so the WAN
    // egress stage can restore the external address.
    //
    // Written as explicit branches on purpose: a converging
    // `if (a && b) target = lookup(...)` lets clang fold the null and the
    // pointer into a single `ptr |= 0`, which the verifier rejects with
    // "pointer arithmetic on map_value_or_null prohibited" and the whole
    // program fails to load (-EACCES).
    if (resolved_flow_id != 0 || skip_lan_default) {
        goto slot_lookup;
    }

    target_info = route4_lan_scope_target(context->saddr);
    if (target_info != NULL) {
        goto have_target;
    }

    target_info = bpf_map_lookup_elem(&rt4_lan_default_map, &slot_key);
    if (target_info != NULL) {
        goto have_target;
    }

slot_lookup:
    target_info = bpf_map_lookup_elem(&rt4_slot_map, &slot_key);

have_target:

    if (target_info == NULL) {
        if (resolved_flow_id == 0) {
            ld_from_lan_log("DROP default flow v4, no target for: %pI4 -> %pI4 slot %u",
                            &context->saddr, &context->daddr, slot_key.slot);
            return TC_ACT_SHOT;
        }
        ld_from_lan_log("DROP flow_id v4: %d, ip: %pI4 -> %pI4 slot %u", resolved_flow_id,
                        &context->saddr, &context->daddr, slot_key.slot);
        return TC_ACT_SHOT;
    }

    if (target_info->ifindex != skb->ingress_ifindex) {
        if (current_l3_offset == 0 && target_info->has_mac) {
            if (prepend_dummy_mac(skb, target_info->is_docker) != 0) {
                ld_from_lan_log("add dummy_mac fail");
                return TC_ACT_SHOT;
            }
        }

        if (target_info->is_docker) {
            int ret = bpf_skb_vlan_push(skb, ETH_P_8021Q, get_flow_vlan_id(resolved_flow_id));
            if (ret) ld_from_lan_log("bpf_skb_vlan_push error");
            return bpf_redirect(target_info->ifindex, 0);
        }
    }

    // The target link's from-LAN root owns the Ethernet rewrite and the
    // neighbour fallback.  LAN ingress only selects the link and hands the
    // packet to that link's egress chain.
    tc_cb_mark_forwarded(skb, target_info->link_chain_id);
    return bpf_redirect(target_info->ifindex, 0);
}

static __always_inline int tc_route6_pick_wan_in_lan(struct __sk_buff *skb, u32 current_l3_offset,
                                                     const struct route6_context *context,
                                                     const u32 flow_id) {
    const u32 resolved_flow_id = get_flow_id(flow_id);

    struct route6_slot_key slot_key = {
        .flow_id = resolved_flow_id,
        .slot = route6_target_slot(&context->daddr),
    };
    struct route6_target_info *target_info = NULL;
    // IPv6 mirror of the v4 rule: a scope claims its own source CIDR slice first,
    // so a client inside a scope never follows the physical WAN slot table.
    if (resolved_flow_id == 0) {
        target_info = route6_lan_scope_target(&context->saddr);
    }
    if (target_info == NULL) {
        target_info = bpf_map_lookup_elem(&rt6_slot_map, &slot_key);
    }

    if (target_info == NULL) {
        if (resolved_flow_id == 0) {
            ld_from_lan_log("DROP default flow v6, no target");
            return TC_ACT_SHOT;
        }
        ld_from_lan_log("DROP flow_id v6: %d", resolved_flow_id);
        return TC_ACT_SHOT;
    }

    if (target_info->ifindex != skb->ingress_ifindex) {
        if (current_l3_offset == 0 && target_info->has_mac) {
            if (prepend_dummy_mac_v6(skb) != 0) {
                ld_from_lan_log("add dummy_mac fail");
                return TC_ACT_SHOT;
            }
        }

        if (target_info->is_docker) {
            int ret = bpf_skb_vlan_push(skb, ETH_P_8021Q, get_flow_vlan_id(resolved_flow_id));
            if (ret) ld_from_lan_log("bpf_skb_vlan_push error");
            return bpf_redirect(target_info->ifindex, 0);
        }
    }

    // The target link's from-LAN root owns the Ethernet rewrite.
    tc_cb_mark_forwarded(skb, target_info->link_chain_id);
    return bpf_redirect(target_info->ifindex, 0);
}

SEC("tc/ingress")
int tc_route4_lan_ingress(struct __sk_buff *skb) {
    int ret = 0;
    u32 flow_mark = skb_mark(skb);
    struct route4_context context = {0};
    struct route_view view = {0};

    ret = scan_route_packet(skb, current_l3_offset, &view);
    if (ret == TC_ACT_SHOT) {
        return TC_ACT_SHOT;
    }
    if (ret != TC_ACT_OK) {
        return TC_ACT_OK;
    }

    ret = route4_read_context_from_scan(skb, &view, &context);
    if (ret != TC_ACT_OK) {
        return TC_ACT_OK;
    }

    if (unlikely(is_broadcast_ip4(context.daddr))) {
        return TC_ACT_UNSPEC;
    }

    // C2 device governance: a blocked client must not reach a WAN. Packets
    // addressed inside the LAN (the router's own addresses and local routes)
    // are exempt, mirroring the nft table's `forward`-only scope, so a paused
    // device can still open the panel / DNS / SSH used to unblock it.
    if (unlikely(device_guard_mac_blocked(skb))) {
        struct route4_lan_key lan_key = {
            .prefixlen = 32,
            .addr = context.daddr,
        };
        if (bpf_map_lookup_elem(&rt4_lan_map, &lan_key) == NULL) {
            ld_from_lan_log("DROP device guard v4: %pI4 -> %pI4", &context.saddr, &context.daddr);
            return TC_ACT_SHOT;
        }
    }

    // Deliberate drop: the scope's `fallback_action=drop` is armed, so LAN
    // traffic must not fall back to the physical WAN. Checked before the LAN
    // cache so a remembered WAN slot cannot leak packets around the switch.
    // Packets addressed to the router's own LAN address (panel / DNS / SSH)
    // are exempt: they never touch a WAN, and keeping them alive is the only
    // way back in once a scope is dark.
    if (get_flow_id(flow_mark) == 0 && lan_default_drop_enabled()) {
        if (lan_default_drop_allow_v4_hit(context.daddr)) {
            ld_from_lan_log("ALLOW lan default v4 to router by drop switch: %pI4", &context.daddr);
        } else {
            ld_from_lan_log("DROP lan default v4 by drop switch: %pI4 -> %pI4", &context.saddr,
                            &context.daddr);
            return TC_ACT_SHOT;
        }
    }

    // 静态 NAT / DMZ 的回程：ct 里已有静态映射，这条应答必须直出物理 WAN，
    // 不能被 LAN 默认出口（代理 TUN）或分流缓存接走，否则 WAN 侧永远做不了
    // 地址还原，公网侧只有超时。
    int static_nat_reply =
        napt_static_reply_in_lan(skb, current_l3_offset, context.saddr, context.daddr);

    // A LAN-only default (mihomo TUN) must win over the per-destination LAN
    // cache.  The cache remembers the physical WAN slot from before the
    // switch and would otherwise redirect the packet straight to `ens18`
    // without ever reaching `tc_route4_pick_wan_in_lan`.  The same applies to a
    // per-scope target: the cache does not know which client belongs to which
    // scope, so any scope owned by this source must bypass it.
    bool has_lan_default = false;
    if (!static_nat_reply && get_flow_id(flow_mark) == 0) {
        if (route4_lan_scope_target(context.saddr) != NULL) {
            has_lan_default = true;
        } else {
            struct route4_slot_key default_key = {
                .flow_id = 0,
                .slot = route4_target_slot(context.daddr),
            };
            has_lan_default = bpf_map_lookup_elem(&rt4_lan_default_map, &default_key) != NULL;
        }
    }
    if (!has_lan_default && !static_nat_reply) {
        ret = route4_search_cache_in_lan(skb, current_l3_offset, &context, &flow_mark);
        if (ret != TC_ACT_OK) {
            skb_set_mark(skb, flow_mark);
            return ret;
        }
    }

    learn_src_ip_mac_v4_tc(skb, &context, current_l3_offset);

    ret = tc_route4_lan_redirect_check_in_lan(skb, current_l3_offset, &context);
    if (ret != TC_ACT_OK) {
        return ret;
    }

    ret = route4_flow_verdict(skb, current_l3_offset, &context, &flow_mark, 1);
    if (ret != TC_ACT_OK) {
        return ret;
    }
    skb_set_mark(skb, flow_mark);

    ret = tc_route4_pick_wan_in_lan(skb, current_l3_offset, &context, flow_mark, static_nat_reply);

    if (ret == TC_ACT_REDIRECT && !static_nat_reply) {
        route4_set_cache_in_lan(&context, flow_mark);
    }
    return ret;
}

SEC("tc/ingress")
int tc_route6_lan_ingress(struct __sk_buff *skb) {
    int ret = 0;
    u32 flow_mark = skb_mark(skb);
    struct route6_context context = {0};
    struct route_view view = {0};

    ret = scan_route_packet(skb, current_l3_offset, &view);
    if (ret == TC_ACT_SHOT) {
        return TC_ACT_SHOT;
    }
    if (ret != TC_ACT_OK) {
        return TC_ACT_OK;
    }

    ret = route6_read_context_from_scan(skb, &view, &context);
    if (ret != TC_ACT_OK) {
        return TC_ACT_OK;
    }

    if (unlikely(is_broadcast_ip6(context.daddr.in6_u.u6_addr8))) {
        return TC_ACT_UNSPEC;
    }

    // IPv6 half of the guard: same LAN exemption, keyed by the v6 LAN map.
    if (unlikely(device_guard_mac_blocked(skb))) {
        struct route6_lan_key lan_key = {
            .prefixlen = 128,
            .addr = context.daddr,
        };
        if (bpf_map_lookup_elem(&rt6_lan_map, &lan_key) == NULL) {
            ld_from_lan_log("DROP device guard v6: %pI6 -> %pI6", &context.saddr, &context.daddr);
            return TC_ACT_SHOT;
        }
    }

    // IPv6 mirrors the IPv4 exemption: packets addressed to the router's own
    // LAN IPv6 addresses end at the router and must survive the switch, otherwise
    // a v6-only client loses the panel / DNS / SSH used to undo the dark scope.
    if (get_flow_id(flow_mark) == 0 && lan_default_drop_enabled()) {
        if (lan_default_drop_allow_v6_hit(&context.daddr)) {
            ld_from_lan_log("ALLOW lan default v6 to router by drop switch: %pI6", &context.daddr);
            // The exemption table only ever holds the router's own LAN
            // addresses, so the packet terminates here: hand it to the local
            // stack instead of falling through to the LAN route lookup, which
            // would need the (possibly empty) LAN v6 route map to recognise the
            // address and would otherwise still drop it.
            return TC_ACT_UNSPEC;
        } else {
            ld_from_lan_log("DROP lan default v6 by drop switch: %pI6 -> %pI6", &context.saddr,
                            &context.daddr);
            return TC_ACT_SHOT;
        }
    }

    // A per-scope target must win over the per-destination LAN cache: the cache
    // remembers the physical WAN slot from before the switch and would otherwise
    // send the packet straight to `ens18` without ever reaching
    // `tc_route6_pick_wan_in_lan`. The cache cannot know which client belongs to
    // which scope, so any scope owning this source must bypass it.
    bool has_scope_target = false;
    if (get_flow_id(flow_mark) == 0) {
        has_scope_target = route6_lan_scope_target(&context.saddr) != NULL;
    }
    if (!has_scope_target) {
        ret = route6_search_cache_in_lan(skb, current_l3_offset, &context, &flow_mark);
        if (ret != TC_ACT_OK) {
            skb_set_mark(skb, flow_mark);
            return ret;
        }
    }

    learn_src_ip_mac_v6_tc(skb, &context, current_l3_offset);

    ret = tc_route6_lan_redirect_check_in_lan(skb, current_l3_offset, &context);
    if (ret != TC_ACT_OK) {
        return ret;
    }

    ret = route6_flow_verdict(skb, current_l3_offset, &context, &flow_mark, 1);
    if (ret != TC_ACT_OK) {
        return ret;
    }
    skb_set_mark(skb, flow_mark);

    ret = tc_route6_pick_wan_in_lan(skb, current_l3_offset, &context, flow_mark);

    if (ret == TC_ACT_REDIRECT) {
        route6_set_cache_in_lan(&context, flow_mark);
    }
    return ret;
}

struct {
    __uint(type, BPF_MAP_TYPE_PROG_ARRAY);
    __uint(max_entries, 2);
    __uint(key_size, sizeof(u32));
    __uint(value_size, sizeof(__u32));
    __array(values, int());
} ls_lan_ingress_tails SEC(".maps") = {
    .values =
        {
            [TC_LAN_INGRESS_V4_SLOT] = (void *)&tc_route4_lan_ingress,
            [TC_LAN_INGRESS_V6_SLOT] = (void *)&tc_route6_lan_ingress,
        },
};

SEC("tc/ingress")
int tc_lan_ingress_route(struct __sk_buff *skb) {
    bool is_ipv4;
    int ret;

    int handoff_ret = xdp_handoff_check(skb, true);
    if (handoff_ret != TC_ACT_OK) return handoff_ret;

    if (likely(current_l3_offset > 0)) {
        ret = is_broadcast_mac(skb);
        if (unlikely(ret != TC_ACT_OK)) {
            return ret;
        }
    }

    ret = current_pkg_type(skb, current_l3_offset, &is_ipv4);
    if (unlikely(ret != TC_ACT_OK)) {
        return TC_ACT_OK;
    }

    if (is_ipv4) {
        bpf_tail_call_static(skb, &ls_lan_ingress_tails, TC_LAN_INGRESS_V4_SLOT);
        ld_from_lan_log("bpf_tail_call_static error");
    } else {
        bpf_tail_call_static(skb, &ls_lan_ingress_tails, TC_LAN_INGRESS_V6_SLOT);
        ld_from_lan_log("bpf_tail_call_static error");
    }

    return TC_ACT_SHOT;
}
