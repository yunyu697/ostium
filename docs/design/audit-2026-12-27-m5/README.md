# M5 单机语义补证 · 220 现场读数（`26.14.3 / git=ccccdb328`）

**全部样本均为合成对端（`veth` + netns 里第二个 keepalived 实例），非第二台真机。**
本目录只存命令形状与读数，不含界面截图（M5 未改界面与代码，无出包）。

## 拓扑与命令形状

```
# 本机侧
ip netns add ha-p0ns
ip link add ha-h0 type veth peer name ha-p0
ip link set ha-p0 netns ha-p0ns
ip link set ha-h0 up && ip addr add 10.90.0.1/24 dev ha-h0
ip netns exec ha-p0ns ip link set lo up
ip netns exec ha-p0ns ip link set ha-p0 up
ip netns exec ha-p0ns ip addr add 10.90.0.2/24 dev ha-p0

# 合成对端：priority 200、同 vrid 77、同 VIP 10.90.0.100/24、带健康脚本
printf '#!/bin/sh\n[ -f /tmp/m5_peer_ok ] && exit 0\nexit 3\n' > /tmp/m5_peer_health.sh
chmod 0700 /tmp/m5_peer_health.sh
ip netns exec ha-p0ns keepalived -t -f /root/m5_peer.conf
ip netns exec ha-p0ns setsid nohup keepalived -f /root/m5_peer.conf -n --vrrp --log-console \
  --pid /tmp/m5p.pid -r /tmp/m5p.vrrp > /tmp/m5_peer.log 2>&1 &

# 本机配置一律走面板 API（GET/POST/DELETE /api/v1/system/ha）
# 观察：journalctl -u ostium-keepalived | grep 'Entering ... STATE'；ip -j addr show ha-h0
# 抓包：tcpdump -i ha-h0 -n 'ip proto 112'（VRRP 是 IP 协议号 112，不是 UDP 112）
```

## 一、双向抢占与回切

| 步骤 | 读数 |
| --- | --- |
| 对端健康（`touch /tmp/m5_peer_ok`）→ 抢走 | 4.4s / 4.6s（两次样本）；对端 `Entering MASTER STATE` |
| 抢走后本机视图 | `role=backup / vip_held=false / peer=observed / script=ok` |
| 对端脚本失败（`rm`）→ 让出 | 2.7s；对端 `Entering FAULT STATE` |
| 本机收回 | 0.4s（对端已 FAULT）/ 3.1s（含 fall 2 检测）；`role=master / vip_held=true / peer=observed` |
| 对端再恢复 → 二次抢走 | 4.6s；本机 `role=backup / vip_held=false` |
| 对端日志证据 | `received lower priority (150) advert from 10.90.0.1 - discarding` 紧接 `Entering MASTER STATE` |

## 二、`fall/rise` 极值

| 组 | POST | 让位 | 回位 |
| --- | --- | --- | --- |
| `interval 2 / fall 2 / rise 1` | `200` | 停面板后 **1.86s** 让出 VIP、进 `FAULT`（名义窗口 `fall×interval` 4s，首次检查立即执行故偏短） | **5.4s** 回 `MASTER` 持 VIP（名义 `rise×interval` 2s，其余是面板进程启动耗时） |
| `interval 30 / fall 10 / rise 10` | `200` | 停面板后 **60s 仍 `MASTER` 且持 VIP**（名义窗口 300s） | 恢复后 `MASTER` |

对照结论：上界组在 60s 内不让位，下界组 1.86s 让位，证明 `fall`/`rise` 计数按配置生效、API 两端极值都被接受而不是被截断。
journal 脚本行：`VRRP_Script(ostium_health) failed (exited with status 3)`。

## 三、多对端并发（含不可达）

对端列表 `["10.90.0.2", "10.90.0.99", "10.99.1.1"]`（上限 3 内）：`POST 200`、`unit=active`、journal 无 `error/fatal/assert`、VIP 不移位、视图 `unicast_peers` 原样回读三项。

发送侧两级读数：

| 层 | 读数 |
| --- | --- |
| 路由 | `10.90.0.2 / 10.90.0.99` → `dev ha-h0`；`10.99.1.1` → `via 10.0.0.1 dev ens18` |
| 发送尝试（ARP） | `ARP who-has` 三个目标全在重试：`10.90.0.99`、`10.99.1.1`（8s 内 19 个 ARP 帧） |
| 实发（IP proto 112） | 只对 ARP 可解析的 `10.90.0.2` 实发，8s 8 包（1/s）；`10.90.0.99` 与 `10.99.1.1` 无 VRRP 帧出线；`ens18` 上 0 包 |

即：不可路由的对端只留下 ARP 重试，包不出线，但本机选举与 VIP 完全不受影响——「能区分可达与不可达」靠这两级读数，不能表述成「填了就生效」。

## 现场清理

`DELETE /api/v1/system/ha` → `unit=inactive`、`ha=null`、`ip netns list` 0 行、veth 0 条、临时文件全删。
