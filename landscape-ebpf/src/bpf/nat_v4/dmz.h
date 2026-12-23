/* SPDX-License-Identifier: GPL-2.0-or-later */
#ifndef LAND_NAT_V4_DMZ_H
#define LAND_NAT_V4_DMZ_H

/*
 * One-key DMZ: forward every WAN port the router does not need itself to a
 * single LAN host, port preserved.
 *
 * Why it lives in the NAT4 stage: inbound packets are intercepted by TC/XDP
 * before netfilter, so an nft DNAT chain would never see them. A DMZ that only
 * exists in nft would be a switch that does nothing.
 *
 * Precedence: explicit static mappings win because they are looked up in
 * napt_from_wan first; this table is only consulted on a miss.
 */

struct nat4_dmz_config {
    __be32 target_addr;
    __u32 enabled;
};

struct {
    __uint(type, BPF_MAP_TYPE_ARRAY);
    __uint(max_entries, 1);
    __type(key, __u32);
    __type(value, struct nat4_dmz_config);
} nat4_dmz SEC(".maps");

/*
 * Ports the DMZ must never take over: everything below 1024 (panel, SSH, DNS,
 * DHCP, NTP...) plus every port already named by an explicit rule. Presence in
 * this array means "excluded"; it is seeded from userspace, never written here.
 */
struct {
    __uint(type, BPF_MAP_TYPE_ARRAY);
    __uint(max_entries, 65536);
    __type(key, __u32);
    __type(value, __u8);
} nat4_dmz_exclude SEC(".maps");

/*
 * Resolve `external_port` against the DMZ rule. Returns 1 and fills `out` with a
 * synthetic static mapping (internal port = external port) when the port is
 * covered, 0 otherwise.
 */
static __always_inline int napt_dmz_resolve(__u8 proto, __be16 external_port,
                                            struct napt_from_wan_value *out) {
    __u32 zero = 0;
    __u32 port = (__u32)bpf_ntohs(external_port);
    struct nat4_dmz_config *cfg;

    if (proto != IPV4_PROTO_TCP && proto != IPV4_PROTO_UDP) return 0;

    cfg = bpf_map_lookup_elem(&nat4_dmz, &zero);
    if (!cfg || !cfg->enabled || cfg->target_addr == 0) return 0;

    /*
     * ARRAY 的 lookup 只要 key < max_entries 就返回槽位指针，永远非空；
     * 判定必须看槽位里的值，否则任何端口都被当成"已排除"，DMZ 一条也不转发。
     */
    __u8 *excluded = bpf_map_lookup_elem(&nat4_dmz_exclude, &port);
    if (excluded && *excluded) return 0;

    __builtin_memset(out, 0, sizeof(*out));
    out->internal_addr = cfg->target_addr;
    out->internal_port = external_port;
    out->kind = NAPT_MAPPING_STATIC;
    out->allow_reuse = 1;
    out->state_ref = ((__u64)NAPT_WAN_STATE_ACTIVE) << NAPT_WAN_STATE_SHIFT;
    return 1;
}

/*
 * The LAN half of a DMZ flow. A DMZ keeps the port, so the target host's reply
 * leaves with `sport == external_port`; without this the LAN ingress stage sees
 * "no mapping, no SYN" and drops the SYN-ACK, which 220 showed as a WAN-side
 * timeout while the DNAT itself was working.
 *
 * Deliberately returns 0 unless `src_addr` is exactly the DMZ target: a DMZ
 * never widens into a static NAT for the whole LAN.
 */
static __always_inline int napt_dmz_lan_resolve(__u8 proto, __be32 src_addr, __be16 internal_port,
                                                struct napt_from_lan_value *out) {
    __u32 zero = 0;
    __u32 port = (__u32)bpf_ntohs(internal_port);
    struct nat4_dmz_config *cfg;

    if (proto != IPV4_PROTO_TCP && proto != IPV4_PROTO_UDP) return 0;

    cfg = bpf_map_lookup_elem(&nat4_dmz, &zero);
    if (!cfg || !cfg->enabled || cfg->target_addr == 0) return 0;
    if (cfg->target_addr != src_addr) return 0;
    /* 同上：ARRAY 槽位永远存在，必须看值。 */
    __u8 *excluded = bpf_map_lookup_elem(&nat4_dmz_exclude, &port);
    if (excluded && *excluded) return 0;

    __builtin_memset(out, 0, sizeof(*out));
    out->external_port = internal_port;
    out->kind = NAPT_MAPPING_STATIC;
    out->allow_reuse = 1;
    out->generation = 0;
    return 1;
}

#endif /* LAND_NAT_V4_DMZ_H */
