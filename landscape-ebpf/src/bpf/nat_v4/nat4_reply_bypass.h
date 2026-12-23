/* SPDX-License-Identifier: GPL-2.0-or-later */
#ifndef LAND_NAT4_REPLY_BYPASS_H
#define LAND_NAT4_REPLY_BYPASS_H

#include <vmlinux.h>
#include <bpf/bpf_endian.h>
#include <bpf/bpf_helpers.h>

#include "base/ipv4.h"
#include "nat_v4/tc_nat4_map.h"

/*
 * 静态 NAT / DMZ 的回程必须走物理 WAN 出口。
 *
 * DNAT 只在 WAN 入向做过一次改写：被转发主机看到的对端是「公网客户端」，
 * 它的应答包在 LAN 入向看起来就是一条普通的 LAN→WAN 新连接。分流一旦把
 * LAN 默认出口指向代理 TUN（本机 LAN 默认 = mihomo-tun），这条应答会被送进
 * 隧道，WAN 侧的地址还原（tc_v4_from_lan）永远轮不到它执行，公网侧只能看到
 * 超时。220 实测：清空 rt4_lan_default_map 后同一条静态映射立刻通，恢复后
 * 又不通——回程抢走的正是分流默认出口。
 *
 * 判定只认「ct 里已存在的静态映射」：静态规则来自显式端口转发、UPnP 租约和
 * DMZ，都是外部主动连进来的流量；动态映射（LAN 主动外连）的应答在 LAN 里
 * 根本不存在（其中一端在代理 TUN 上），因此不会误伤分流。
 */
static __always_inline int napt_static_reply_in_lan(struct __sk_buff *skb, __u32 l3, __be32 saddr,
                                                    __be32 daddr) {
    struct iphdr iph = {};
    struct napt_ct_key key = {};
    struct napt_ct_value *ct;
    __be16 ports[2] = {0, 0};

    if (bpf_skb_load_bytes(skb, l3, &iph, sizeof(iph)) != 0) return 0;
    if (iph.protocol != IPV4_PROTO_TCP && iph.protocol != IPV4_PROTO_UDP) return 0;
    if (iph.ihl < 5) return 0;
    if (bpf_skb_load_bytes(skb, l3 + ((__u32)iph.ihl * 4u), ports, sizeof(ports)) != 0) return 0;

    napt_ct_key_init(&key, saddr, ports[0], daddr, ports[1], iph.protocol);
    ct = bpf_map_lookup_elem(&napt_ct, &key);
    if (!ct) return 0;
    return ct->is_static ? 1 : 0;
}

#endif /* LAND_NAT4_REPLY_BYPASS_H */
