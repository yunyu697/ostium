# Flow 悬空 target：保存校验与 26.8.4 验收

## 结论

`POST /api/v1/flow/rules` 现在拒绝 `FlowTarget::Interface` 指向未配置 WAN link 的保存请求，返回 400 / `flow_rule.unknown_link_target`。这样不会再出现 D1 验收中的情况：给 Flow 填默认 Flow 的 `mihomo-tun` link，下发后所有匹配流量解析不到 WAN 槽，连管理面一起打挂。

## 判定口径

- `FlowTarget::Interface` 的 `link_id` 必须出现在 `wan_links` 表当前配置里；`mihomo-tun`、`singbox-tun` 等 app TUN link 不属于 WAN link，拒绝。
- `FlowTarget::Netns` 不参与 link 校验，保持容器出口能力。
- 校验在保存入口做，不改存量配置；已存在的悬空 target 仍按原下发行为处理（解析不到槽即丢流量），需要用户自行删除或改指向。
- 错误体带上具体 link id，供日志与排查；用户侧提示见 `26.8.5` 的中文文案，不展示 UUID。

## 代码

- `landscape-webserver/src/flow/rules.rs::ensure_targets_are_configured_wan_links`：逐条检查 `flow_targets`。
- `add_flow_rule` 在写库前读取 `wan_link_service.list()` 的 id 集合。
- `landscape-common/src/flow/error.rs` 新增 `FlowRuleError::UnknownLinkTarget`（400）。
- 单测 3 条：合法 WAN link 通过、未知 link 拒绝、Netns 不校验。

## 220 验收（`26.8.4 / git=c98a4dde7`）

| 用例 | 请求 | 结果 |
| --- | --- | --- |
| 未知 link | `link_id=6d3f0e2a-…`（默认 Flow 的 mihomo-tun） | 400 `flow_rule.unknown_link_target` |
| 合法 WAN link | `link_id=26f5f2f0-…`（ens18） | 200，分配 `flow_id=1`，`id=368c6187-…` |
| 清理 | 删除刚创建的 Flow | 200；`GET /flow/rules` 计数 0 |
| 默认 Flow | `GET /flow/rules/flow_id/0` | target 仍为 `6d3f0e2a-…`，未被测试改写 |
| 服务 | `systemctl is-active ostium` / `/ui/` | `active` / HTTP 200 |
| 回程规则 | `iptables -S FORWARD` | 仅 `-i mihomo-tun -o br-lan -j ACCEPT` |

证据 `evidence.json`；临时验收脚本已从 220 删除。
