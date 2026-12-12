#include <vmlinux.h>

#include <bpf/bpf_endian.h>
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>
#include <bpf/bpf_core_read.h>

#include "base/landscape.h"
#include "dns/dns_dispatcher.h"
#include "route/flow_match.h"

char LICENSE[] SEC("license") = "GPL";

/* Set per loaded skeleton before load. One reuseport group serves exactly
 * one listener role (UDP, DoH, or plain DNS/TCP). */
volatile const __u32 dns_listener_role_id = DNS_LISTENER_ROLE_INVALID;

SEC("sk_reuseport/migrate")
int reuseport_dns_dispatcher(struct sk_reuseport_md *reuse_md) {
    // struct bpf_sock *sk;
    // struct bpf_sock *msk = reuse_md->migrating_sk;

    struct flow_match_key match_key = {0};
    int ret = 0;
    __u32 flow_id = 0;

    /* Unset or out-of-range role (e.g. the INVALID default) must never be
     * treated as a valid role, otherwise it would alias a real key space. */
    if (dns_listener_role_id > DNS_LISTENER_ROLE_TCP) {
        ld_log("reuseport_dns_dispatcher, invalid listener role");
        return SK_DROP;
    }

    ret = bpf_skb_load_bytes_relative(reuse_md, 6, &match_key.mac.mac, 6, BPF_HDR_START_MAC);
    if (!ret) {
        match_key.prefixlen = FLOW_MAC_MATCH_LEN;
        match_key.is_match_ip = FLOW_ENTRY_MODE_MAC;

        // PRINT_MAC_ADDR(match_key.mac.mac);

        struct flow_match_value *mac_value = bpf_map_lookup_elem(&flow_match_map, &match_key);
        if (mac_value != NULL) {
            flow_id = mac_value->flow_id;
        }
    }

    match_key.is_match_ip = FLOW_ENTRY_MODE_IP;
    if (reuse_md->eth_protocol == ETH_IPV4) {
        match_key.prefixlen = FLOW_IP_IPV4_MATCH_LEN;
        match_key.l3_protocol = LANDSCAPE_IPV4_TYPE;
        ret = bpf_skb_load_bytes_relative(reuse_md, offsetof(struct iphdr, saddr),
                                          &match_key.src_addr, 4, BPF_HDR_START_NET);
        if (ret) {
            ld_log("reuseport_dns_dispatcher, read src IP error: %d", ret);
            return SK_DROP;
        }
        // ld_log("src ip: %pI4", &match_key.src_addr);
    } else {
        match_key.prefixlen = FLOW_IP_IPV6_MATCH_LEN;
        match_key.l3_protocol = LANDSCAPE_IPV6_TYPE;
        ret = bpf_skb_load_bytes_relative(reuse_md, offsetof(struct ipv6hdr, saddr),
                                          &match_key.src_addr, 16, BPF_HDR_START_NET);
        if (ret) {
            ld_log("reuseport_dns_dispatcher, read src IP error: %d", ret);
            return SK_DROP;
        }

        // ld_log("src ip: %pI6", &match_key.src_addr);
    }

    struct flow_match_value *ip_value = bpf_map_lookup_elem(&flow_match_map, &match_key);
    if (ip_value != NULL) {
        flow_id = ip_value->flow_id;
    }

    // Keep UDP, DoH, and plain TCP sockets in separate key spaces:
    // key = (listener_role << 8) | flow_id.
    __u32 flow_sock_key = (dns_listener_role_id << DNS_FLOW_KEY_ROLE_SHIFT) | flow_id;

    // ld_log("find flow_id: %d, key: %d", flow_id, flow_sock_key);
    ret = bpf_sk_select_reuseport(reuse_md, &dns_flow_socks, &flow_sock_key, 0);
    if (ret) {
        /* 这个 flow 没有自己的 DNS 运行时：它只配了出口规则（比如指定走某个
         * WAN、或者走 mihomo 的 TUN），没有配任何 DNS 规则，所以 DNS 服务
         * 从来不会为它建 socket。
         *
         * 直接 DROP 的表现是：客户端的域名解析全部 refused / 超时，而纯 IP
         * 访问完全正常 —— 非常容易误判成 TUN 或代理的问题。
         *
         * 回落到默认 flow(0) 的 socket：解析仍然由 Ostium 自己做，记录里
         * 也仍然是客户端的真实源地址，只是规则用全局默认的那一套。
         */
        if (flow_id != 0) {
            flow_sock_key = dns_listener_role_id << DNS_FLOW_KEY_ROLE_SHIFT;
            ret = bpf_sk_select_reuseport(reuse_md, &dns_flow_socks, &flow_sock_key, 0);
        }
        if (ret) {
            ld_log("bpf_sk_select_reuseport err: %d", ret);
            return SK_DROP;
        }
    }

    return SK_PASS;
}
