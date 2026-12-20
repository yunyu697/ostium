# C1 设备 24h 流量缺口：结论与证据（2026-12-20）

## 结论

`traffic_24h` 恒为 `null` **不是聚合 SQL 或 24h 窗口切分错误**。

1. 有数据时窗口切分正确：新增单测 `ip_history_splits_24h_and_7d_windows_for_same_device`，同一设备 1 小时前与 3 天前两行，24h 只返回 1 行，7d 合并 2 行；WSL `cargo test -p landscape-metric --features metric-persistent ...` 为 `1 passed; 0 failed`。
2. 220 上造一个真实 LAN 设备 `192.168.5.198`（临时 netns + veth + DHCP 租约），默认 Flow 原样指向 `mihomo-tun`：TCP 到 `1.1.1.1:443` 20 次全失败，`conn_summaries` 0 行，API `traffic_24h=null`。
3. 给临时设备单独发布一条直连 WAN 的 Flow（目标 `ens18`，不碰默认 Flow），20 次 TCP 成功 19 次，`conn_summaries` 立刻出现 3 行；API `traffic_24h` 为 2124/1212 B、13/16 包、3 次连接，和库内行合计一致。
4. 回到默认 Flow，抓包显示 SYN 到达 `mihomo-tun`、mihomo 也回了 SYN-ACK，但 `br-lan` 只看到出向 SYN；`iptables FORWARD` 是 `policy DROP`，TUN→LAN 的回程被这条策略丢掉。临时 `-I FORWARD 1 -i mihomo-tun -o br-lan -j ACCEPT` 后，同样设备 TCP 5/5 成功，`traffic_24h` 变成 13786/8004 B、81/104 包、20 次连接。

所以 C1 的 24h 聚合链路本身可用；`null` 的真实含义是 **24h 窗口内没有该设备的连接摘要**。220 的默认 LAN 出口是 `mihomo-tun`，而它的回程被 Docker 遗留的 `FORWARD policy DROP` 拦住，LAN 客户端实际上不了网，自然没有摘要。

## 影响

- C1 页面 `traffic_24h`/`traffic_7d` 在默认 TUN 出口下会长期为空，不能当成“无流量”展示。
- 同一原因会让“LAN 默认走 mihomo”这条产品路径整体不通：SYN 能进 TUN，SYN-ACK 出不了 `br-lan`。
- 这不是 C1 聚合缺陷，不建议再改窗口 SQL；应修默认 TUN 出口的转发放行，或在产品口径上明确“TUN 出口暂不统计”。

## 建议

1. 在 `lan_default_redirect` 生效时，由产品幂等安装 `iptables -C/-I FORWARD 1 -i <tun> -o <lan> -j ACCEPT`，退出默认 TUN 时删除；启动时按当前 `lan_only_default` 重建。
2. 规则只放行 **TUN → LAN** 回程，不放宽 LAN → TUN 或 WAN 的既有策略。
3. 若不做防火墙改动，则设备页在默认 TUN 出口下应给出“该出口不产生连接摘要”的明确说明，不能只显示 `—`。

## 26.8.3 实施与验收

用户确认后，按上述建议 1/2 由产品维护规则，不做一次性手工修补。

- 维护点：`landscape-core/src/route/wan.rs` 的 `refresh_default_router()`（启动、默认路由或 LAN 默认出口变化时）与 `spawn_kernel_default_sync_loop()`（每 30 秒复核），统一调用 `reconcile_lan_default_forward()`；由 `landscape-core/src/route/lan.rs::get_ipv4_lan_iface_names()` 提供有 IPv4 的 LAN 接口集合。
- 规则集合：只对已知 app TUN（`mihomo-tun`、`landscape-tun`、`singbox-tun`、`landscape-tun2`）生成 `-i <tun> -o <lan> -j ACCEPT`；仅当 `active_egress` 等于该 TUN 时 `enable=true`。退出默认 TUN 时同一路径删除。
- Docker 接口（`docker0`、`docker_gwbridge`、`veth*`、`br-` + 12 位十六进制）只生成 `enable=false`，用于清掉旧版本可能已插入的规则，不会新增放行；对应单测 `docker_interfaces_are_never_enabled_but_are_cleaned`。
- `iptables` 调用统一带 `-w 2`；`-C` 命中即返回，仅在“规则不存在”时插入；缺链或 xtables 锁等错误只记 debug，下一轮重试，避免重复插入。
- 版本：`26.8.3`，首版 `503439ea`，收窄 Docker 网桥后 `503a9c69`；官方 `scripts/release_220.sh` 产物 69,475,600 B、`sha256=fb89c9f849804163f82cc58eddd045c6eedecb08e2b76cd33d8aca02afdc8100`。

220 最终复核（`26.8.3 / git=503a9c69a`）：

| 项 | 结果 |
| --- | --- |
| `iptables -S FORWARD` 中的产品规则 | 仅 `-A FORWARD -i mihomo-tun -o br-lan -j ACCEPT` |
| Docker 方向产品规则 | 0 条（Docker 自身规则仍在，未改动） |
| 真实 LAN 设备 | netns + veth 取 `192.168.5.198/24`，默认路由 `via 192.168.5.1` |
| 网关连通 | ping 4/4，0% 丢包 |
| 默认 TUN 出口 TCP `1.1.1.1:443` | 10/10 成功 |
| `traffic_24h` | 13786/8004 B、81/104 包、20 次连接（非 `null`） |
| `traffic_7d` | 同上，窗口切分一致 |
| 重启后 | 服务 `active`，规则在启动路径重建；临时设备已清空，`/lan_devices` 为 `{"data":[]}`；`br-lan` 回到 `DOWN/NO-CARRIER` |

结论：C1 的 `traffic_24h` 缺口在 26.8.3 已随默认 TUN 回程放行一并闭环；聚合与窗口逻辑未改。

## 复现与清理

- 临时 Flow 键：`bpftool map update pinned /sys/fs/bpf/landscape/rt4_slot_map key hex 00 15 00 00 00 00 00 00 value hex 05 00 00 00 00 00 00 00`；测试后已删除该键。
- 临时设备：`192.168.5.198`，MAC `02:24:00:00:00:24`，netns/veth 已删除，`br-lan` 恢复 DOWN，`iptables` 临时 ACCEPT 已删除。
- 临时脚本只保留在仓库 `target/`，未提交；220 上 `/tmp` 副本已删除。26.8.3 验收用的 `/root/tmp-24h-accept.sh`、`/root/tmp-final-check.sh`、`/root/tmp-final-check2.sh` 已于验收后删除，`ls /root/tmp-*.sh` 为空。
