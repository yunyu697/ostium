#ifndef __LD_FLOW_MATCH_H__
#define __LD_FLOW_MATCH_H__
#include <vmlinux.h>
#include <bpf/bpf_helpers.h>
#include "base/landscape.h"

#define FLOW_ENTRY_MODE_MAC 0
#define FLOW_ENTRY_MODE_IP 1

static __always_inline int read_flow_src_mac(struct __sk_buff *skb, u8 mac[6]) {
    char *data = (char *)(long)skb->data;
    char *data_end = (char *)(long)skb->data_end;
    if ((char *)(data + 12) > data_end) {
        if (skb->len < 12 || bpf_skb_pull_data(skb, 12) != 0) return -1;
        data = (char *)(long)skb->data;
        data_end = (char *)(long)skb->data_end;
        if ((char *)(data + 12) > data_end) return -1;
    }
    __builtin_memcpy(mac, data + 6, 6);
    return 0;
}

// IPV4 32 + 32 = 64
#define FLOW_IP_IPV4_MATCH_LEN 64
// IPV4 32 + 128 = 160
#define FLOW_IP_IPV6_MATCH_LEN 160

// IPV4 32 + 48 = 80
#define FLOW_MAC_MATCH_LEN 80

struct imac_addr {
    u8 mac[6];
};

struct flow_match_key {
    u32 prefixlen;
    // vlan id
    // u32 vlan_tci;
    // tos value
    // u8 tos;
    // IP 协议: IPv4 Ipv6
    u8 l3_protocol;
    // IP 层协议: TCP / UDP
    // u8 l4_protocol;

    // FLOW_ENTRY_MODE_MAC | FLOW_ENTRY_MODE_IP
    u8 is_match_ip;

    u8 _pad[2];
    union {
        // 源 IP 地址
        struct in6_addr src_addr;
        // MAC
        struct imac_addr mac;
    };
};

/* Value of one configured entry rule. `prefixlen` is the rule's own LPM
 * prefix (80 for MAC, 32 + IP prefix for IPv4, 32 + 128 for IPv6).
 * `entry_index` is the rule's position in the flow config, so counters stay
 * addressable when an IP/CIDR lookup returns a packet-specific address. */
struct flow_match_value {
    u32 flow_id;
    u32 prefixlen;
    u32 entry_index;
};

/* Stable counter key: one flow plus the configured entry position. Using the
 * packet's lookup key would make every non-/32 rule unreachable, because LPM
 * returns the full packet address while the config stores the network prefix. */
struct flow_hit_key {
    u32 flow_id;
    u32 entry_index;
};

struct {
    __uint(type, BPF_MAP_TYPE_LPM_TRIE);
    __type(key, struct flow_match_key);
    __type(value, struct flow_match_value);
    __uint(max_entries, 65536);
    __uint(pinning, LIBBPF_PIN_BY_NAME);
    __uint(map_flags, BPF_F_NO_PREALLOC | BPF_F_RDONLY_PROG);
} flow_match_map SEC(".maps");

/* Packet hits per configured entry rule. The key is `{flow_id, entry_index}`
 * rather than the LPM lookup key, so a CIDR rule counts all packets in its
 * prefix instead of only the exact source address. */
struct {
    __uint(type, BPF_MAP_TYPE_HASH);
    __type(key, struct flow_hit_key);
    __type(value, u64);
    __uint(max_entries, 65536);
    __uint(map_flags, BPF_F_NO_PREALLOC);
} flow_entry_hits SEC(".maps");

/* Packet hits per resolved flow id, including the default flow. This covers
 * traffic that reached the flow without matching an entry rule (DNS / dest-IP
 * / fallback), which the per-entry map cannot attribute. */
struct {
    __uint(type, BPF_MAP_TYPE_HASH);
    __type(key, u32);
    __type(value, u64);
    __uint(max_entries, 1024);
    __uint(map_flags, BPF_F_NO_PREALLOC);
} flow_total_hits SEC(".maps");

static __always_inline void flow_hit_add_entry(struct flow_hit_key *key) {
    u64 *hits = bpf_map_lookup_elem(&flow_entry_hits, key);
    if (hits) {
        __sync_fetch_and_add(hits, 1);
        return;
    }
    u64 init = 1;
    bpf_map_update_elem(&flow_entry_hits, key, &init, BPF_NOEXIST);
}

static __always_inline void flow_hit_add_total(u32 flow_id) {
    u64 *hits = bpf_map_lookup_elem(&flow_total_hits, &flow_id);
    if (hits) {
        __sync_fetch_and_add(hits, 1);
        return;
    }
    u64 init = 1;
    bpf_map_update_elem(&flow_total_hits, &flow_id, &init, BPF_NOEXIST);
}

static __always_inline int match_flow_id_v4(struct __sk_buff *skb, u32 current_l3_offset,
                                            __be32 saddr, u32 *default_flow_id_, int count_hits) {
    struct flow_match_key match_key = {0};
    struct flow_hit_key hit_key = {0};
    int hit_stage = 0;
    u32 ret_flow_id = *default_flow_id_;

    if (current_l3_offset != 0) {
        if (read_flow_src_mac(skb, match_key.mac.mac)) {
            ld_log("read mac error");
            return TC_ACT_SHOT;
        }

        match_key.prefixlen = FLOW_MAC_MATCH_LEN;
        match_key.is_match_ip = FLOW_ENTRY_MODE_MAC;

        struct flow_match_value *value = bpf_map_lookup_elem(&flow_match_map, &match_key);
        if (value != NULL) {
            ret_flow_id = value->flow_id;
            hit_key.flow_id = ret_flow_id;
            hit_key.entry_index = value->entry_index;
            hit_stage = 1;
            // if (ret_flow_id == 201) {
            //     ld_log("find flow_id by MAC: %u, ip: %pI4", ret_flow_id, &saddr);
            //     PRINT_MAC_ADDR(match_key.mac.mac);
            // }
        }
    }

    /* Zero the MAC bytes before the IP lookup: the union tail would otherwise
     * survive in the LPM probe key (harmless for LPM, but confusing in logs). */
    __builtin_memset(&match_key.mac, 0, sizeof(match_key.mac));
    match_key.l3_protocol = LANDSCAPE_IPV4_TYPE;
    match_key.is_match_ip = FLOW_ENTRY_MODE_IP;
    match_key.prefixlen = FLOW_IP_IPV4_MATCH_LEN;
    match_key.src_addr.in6_u.u6_addr32[0] = saddr;

    struct flow_match_value *ip_value = bpf_map_lookup_elem(&flow_match_map, &match_key);
    if (ip_value != NULL) {
        ret_flow_id = ip_value->flow_id;
        hit_key.flow_id = ret_flow_id;
        hit_key.entry_index = ip_value->entry_index;
        hit_stage = 2;
        // if (ret_flow_id == 201) {
        //     ld_log("find flow_id: %u, ip: %pI4", ret_flow_id,
        //     match_key.src_addr.in6_u.u6_addr32);
        // }
        // if (context->l3_protocol == LANDSCAPE_IPV4_TYPE) {
        //     ld_log("find flow_id: %u, ip: %pI4", ret_flow_id,
        //     match_key.src_addr.in6_u.u6_addr32);
        // } else {
        //     ld_log("find flow_id: %u, ip: %pI6", ret_flow_id,
        //     match_key.src_addr.in6_u.u6_addr32);
        // }
    }

    if (count_hits) {
        if (hit_stage) flow_hit_add_entry(&hit_key);
        flow_hit_add_total(ret_flow_id);
    }

    *default_flow_id_ = ret_flow_id;
    // ld_log("flow_id: %u", ret_flow_id);
    return TC_ACT_OK;
}

static __always_inline int match_flow_id_v6(struct __sk_buff *skb, u32 current_l3_offset,
                                            const struct in6_addr *saddr, u32 *default_flow_id_,
                                            int count_hits) {
    struct flow_match_key match_key = {0};
    struct flow_hit_key hit_key = {0};
    int hit_stage = 0;
    u32 ret_flow_id = *default_flow_id_;

    if (current_l3_offset != 0) {
        if (read_flow_src_mac(skb, match_key.mac.mac)) {
            ld_log("read mac error");
            return TC_ACT_SHOT;
        }

        match_key.prefixlen = FLOW_MAC_MATCH_LEN;
        match_key.is_match_ip = FLOW_ENTRY_MODE_MAC;

        struct flow_match_value *value = bpf_map_lookup_elem(&flow_match_map, &match_key);
        if (value != NULL) {
            ret_flow_id = value->flow_id;
            hit_key.flow_id = ret_flow_id;
            hit_key.entry_index = value->entry_index;
            hit_stage = 1;
            // ld_log("find flow_id by MAC: %u", ret_flow_id);
            // PRINT_MAC_ADDR(match_key.mac.mac);
        }
    }

    __builtin_memset(&match_key.mac, 0, sizeof(match_key.mac));
    match_key.l3_protocol = LANDSCAPE_IPV6_TYPE;
    match_key.is_match_ip = FLOW_ENTRY_MODE_IP;
    match_key.prefixlen = FLOW_IP_IPV6_MATCH_LEN;
    COPY_ADDR_FROM(match_key.src_addr.in6_u.u6_addr32, saddr->in6_u.u6_addr8);

    struct flow_match_value *ip_value = bpf_map_lookup_elem(&flow_match_map, &match_key);
    if (ip_value != NULL) {
        ret_flow_id = ip_value->flow_id;
        hit_key.flow_id = ret_flow_id;
        hit_key.entry_index = ip_value->entry_index;
        hit_stage = 2;
        // if (context->l3_protocol == LANDSCAPE_IPV4_TYPE) {
        //     ld_log("find flow_id: %u, ip: %pI4", ret_flow_id,
        //     match_key.src_addr.in6_u.u6_addr32);
        // } else {
        //     ld_log("find flow_id: %u, ip: %pI6", ret_flow_id,
        //     match_key.src_addr.in6_u.u6_addr32);
        // }
    }

    if (count_hits) {
        if (hit_stage) flow_hit_add_entry(&hit_key);
        flow_hit_add_total(ret_flow_id);
    }

    *default_flow_id_ = ret_flow_id;
    // ld_log("flow_id: %u", ret_flow_id);
    return TC_ACT_OK;
}

#endif /* __LD_FLOW_MATCH_H__ */