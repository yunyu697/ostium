# 26.9.3 实机验收证据（2026-12-22，220 / `git=9334a3ebf`）

| 文件 | 内容 | 结果 |
| --- | --- | --- |
| `acc-2693-vlan.json` | 接口 zone / VLAN 归属校验 23 个判定（含前置条件与收尾复原） | 23/23 PASS，`fail=0` |
| `acc-2693-pppoe.json` | PPPoE 退避阶梯、载波恢复唤醒、会话建立与保持、AC 消失反应、清理核对 | `fail=0` |

要点（复现所需，不含过程）：

- VLAN：`ens19` 前置分区是 `wan`，验收临时改 `lan` 建 `acc-vlan2693`(VID 2693) 后复原；`config.vlan_id` / `config.vlan_parent` / netlink `status.vlan_id` 三处一致。
- PPPoE：退避阶梯取到 `retry_count=1 → 5s`、`2 → 10s`；唤醒只拨对端 `ppac`，目标口 `ppcli` 保持 admin UP，离开退避用时 0.00s，日志 `carrier recovered during backoff, redialing immediately previous_retry_count=2` 与 `physical carrier recovered (LOWER_UP), waking PPPoE redial backoff ifindex=99`。
- 会话：起 AC 后 4.3s `online`（IPCP `10.99.0.2/10.99.0.1`、`session_id=1`），20s 内四次采样全 `online`；停 AC 后回 `dialing`。
- 收尾：链路删除、veth 删除、AC 停止、`ppp`/`pppoe` 卸载、`/etc/ppp` 删除；残留接口 0，默认路由与 `ens19` 分区回原值。
