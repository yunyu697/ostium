#!/bin/sh
# 临时把默认出口切到 ipvlan，验证外部连通性；退出时无条件切回 ens18。
set -u
trap 'ip route replace default via 10.0.0.1 dev ens18' EXIT
ip route replace default via 10.0.0.1 dev iv0
echo "--- default via iv0"
ip route show default
echo "--- ping 1.1.1.1 via iv0"
ping -I iv0 -c 3 -W 2 1.1.1.1 || echo "NET_FAIL"
