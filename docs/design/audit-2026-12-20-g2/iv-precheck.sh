#!/bin/sh
# 清理 macvlan 预检，改用 ipvlan L2 预检。
set -u
ip link del mv0 2>/dev/null || true
IFACE=iv0
ip link del "$IFACE" 2>/dev/null || true
set -e
ip link add link ens18 name "$IFACE" type ipvlan mode l2
ip link set "$IFACE" up
ip addr add 10.0.0.221/24 dev "$IFACE"
sleep 2
echo "--- addr"
ip -4 addr show "$IFACE"
echo "--- ping gateway via iv0"
ping -I "$IFACE" -c 3 -W 2 10.0.0.1 || echo "GW_FAIL"
echo "--- ping 1.1.1.1 via iv0"
ping -I "$IFACE" -c 3 -W 2 1.1.1.1 || echo "NET_FAIL"
echo "--- default route (must stay ens18)"
ip route show default
