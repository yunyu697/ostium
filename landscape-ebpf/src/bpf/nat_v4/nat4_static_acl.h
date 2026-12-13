#ifndef LAND_NAT4_STATIC_ACL_H
#define LAND_NAT4_STATIC_ACL_H

#include <vmlinux.h>
#include <bpf/bpf_endian.h>
#include <bpf/bpf_helpers.h>

/*
 * Optional WAN source restriction for static port forwards.
 * Key: (l4_protocol << 16) | wan_port (host order port).
 * Missing entry = accept any source, preserving legacy mappings.
 */
struct nat4_static_acl_value {
    __be32 network;
    __be32 mask;
};

struct {
    __uint(type, BPF_MAP_TYPE_HASH);
    __uint(max_entries, 1024);
    __type(key, u32);
    __type(value, struct nat4_static_acl_value);
} nat4_static_acl SEC(".maps");

static __always_inline int nat4_static_source_allowed(u8 proto, __be16 port, __be32 src_addr) {
    u32 key = ((u32)proto << 16) | (u32)bpf_ntohs(port);
    struct nat4_static_acl_value *acl = bpf_map_lookup_elem(&nat4_static_acl, &key);
    if (!acl) return 1;
    return (src_addr & acl->mask) == acl->network;
}

#endif /* LAND_NAT4_STATIC_ACL_H */
