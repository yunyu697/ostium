# AdGuard Home 与内置 DNS 的能力对比与接入决定

- 状态：决定已定稿（2026-12-17），实现未开始
- 关联：[app-roadmap.md](app-roadmap.md) §2 / §4、[dns-and-failover.md](dns-and-failover.md)、[app-wiring-contract.md](app-wiring-contract.md)
- 结论：**AdGuard Home 不能替代内置 DNS，只做可选「过滤上游」**。内置 DNS 继续独占 53，AdGuard 固定 `127.0.0.1:5353`。

## 1. 为什么必须先对比

`app-roadmap.md` 把 AdGuard 定义为「DNS 引擎二选一」，但 Ostium 的内置 DNS 不只是解析器，它同时承担：

- 按客户端来源解析 scope，决定查询走哪个 active 出口；
- 应答携带 `scope_id` 与 Flow mark，后续连接继承同一出口；
- scope 切换时按 scope 清缓存、清 conntrack，并记录 `FailoverEvent`；
- AAAA 与 `ipv6_policy`（direct/drop/proxy）按 scope 生效；
- 与 Flow / 连接统计共用一套可解释的规则来源。

AdGuard Home 是面向单机/家庭的过滤型 DNS，没有 scope、没有 Flow mark、没有按出口的缓存失效。把它放到 53 上，上面五条会同时失效，这是能力倒退，不是替换。

## 2. 能力矩阵

| 能力 | 内置 DNS | AdGuard Home | 判断 |
| --- | --- | --- | --- |
| 按客户端 scope 选出口 | 有（`scope_id` → active egress） | 无，只有全局 upstream | 内置不可替代 |
| 应答携带 Flow mark | 有，后续连接继承 | 无 | 内置不可替代 |
| 出口切换后按 scope 清缓存 | 有（含 conntrack） | 无，缓存全局 | 内置不可替代 |
| IPv6 策略（direct/drop） | 有，按 scope | 只能全局开关 AAAA | 内置更细 |
| 广告/跟踪过滤 | 无 | 有，规则库成熟 | AdGuard 独有 |
| 查询日志与客户端统计 | 只有指标聚合，不是逐条日志 | 有，逐条查询日志 | AdGuard 独有 |
| DoH / DoT 服务端 | 无 | 有 | AdGuard 独有 |
| 按客户端/分组策略 | 无 | 有 | AdGuard 独有 |
| DNS rewrite / 自定义应答 | 有限（规则重定向） | 有，界面可管 | AdGuard 更直接 |
| 单进程资源占用 | 与主进程一体 | 独立进程，约 30–60 MB | 内置更省 |
| 升级方式 | 跟随 Ostium 版本 | 官方 GitHub Release 二进制 | 独立更新通道 |
| 53 端口归属 | 唯一 owner | 默认抢 53 | 必须硬隔离 |

## 3. 三个方案

### 方案 A：AdGuard 接管 53，内置 DNS 停用

- 优点：过滤、查询日志、DoH/DoT 直接用上，配置最简单。
- 缺点：scope 选出口、Flow mark、按 scope 清缓存、IPv6 策略全部丢失；`dns-and-failover.md` 的目标契约作废；出问题无法解释某次查询为什么走某个出口。
- 结论：**否决**。这不是「换引擎」，是把网关核心能力拆掉。

### 方案 B：AdGuard 独立跑 5353，LAN 仍用 53

- 优点：零风险，不碰内置 DNS。
- 缺点：DHCP 只能下发 IP，不能下发端口；LAN 设备仍然查 53，AdGuard 的过滤对全网不生效，只能给手动指 5353 的设备用。价值接近「一个独立玩具」。
- 结论：**只作为安装后的默认安全态**，不作为最终形态。

### 方案 C：内置 DNS 保留 53，把 AdGuard 作为「过滤上游」

链路：

```text
LAN client → Ostium DNS :53
                │  按 scope 决定 egress / mark / IPv6 策略
                ▼
        AdGuard Home 127.0.0.1:5353   （过滤 + 查询日志）
                │  upstream = Ostium 已配置的外部上游（DoH/DoT/UDP）
                ▼
             外部 DNS
```

- Ostium DNS 仍是唯一 53 owner，scope、mark、缓存失效、IPv6 策略全部保留；
- AdGuard 只负责「过滤 + 日志 + 可选 DoH/DoT 服务」，不参与出口选择；
- AdGuard 的上游必须是 Ostium 的外部上游，**不能指向 `127.0.0.1:53`**，否则形成回环；
- Ostium 把 AdGuard 返回的应答继续按 scope 打标，连接仍走正确出口；
- AdGuard 故障或超时，Ostium 在 300 ms 内回退直连上游，查询不因过滤器挂掉而全断；
- scope 切换/失效切换时，除清 Ostium 缓存外，还要通过 AdGuard API 清它的缓存（或安装时关闭 AdGuard 缓存，只保留 Ostium 缓存）。

结论：**采用方案 C**。它拿到 AdGuard 的过滤与日志，同时不破坏 Ostium 的 DNS 契约。

## 4. 硬约束（实现时必须遵守）

1. 端口：AdGuard DNS 固定 `127.0.0.1:5353`，Web 固定 `127.0.0.1:3000`；不得监听 `0.0.0.0`，不得占用 53/80/443。安装前用 `GET /api/v1/system/ports` 校验 53 的 owner 必须是 Ostium。
2. 上游：AdGuard 的 upstream 只允许填 Ostium 当前外部上游；保存时拒绝 `127.0.0.1:53`、`<LAN IP>:53` 与空值。
3. 开关：内置 DNS 设置里新增「AdGuard 过滤」总开关，默认关闭；开启时必须先探测 `5353` 可解析，探测失败不允许保存。
4. 回退：单次查询在 AdGuard 上超过 300 ms 或返回 SERVFAIL，立即走直连上游并在指标里记 `adguard_fallback`；不允许整站等待。
5. 缓存：安装时写 `cache.enabled: false`；若用户手动开启，scope 切换时必须调用 AdGuard `POST /control/cache/clear`，失败只记日志不阻断切换。
6. 安装：只认官方 GitHub Release `AdguardTeam/AdGuardHome` 的 `AdGuardHome_linux_<arch>.tar.gz`，校验官方 `checksums.txt` 的 sha256；落 `/opt/AdGuardHome`，配置与数据落 `/var/lib/adguardhome`，systemd unit `adguardhome.service`。
7. 首次配置：安装后不自动接管 DNS。默认生成最小配置（bind `127.0.0.1`、port `5353`、web `3000`、cache 关闭、无 DoH/DoT），管理员密码由 Ostium 生成并只在安装结果里展示一次；用户从门户进 AdGuard 完成规则配置。
8. 更新：版本列表来自 GitHub Release，允许指定版本与降级；下载 → 校验 → 备份当前目录 → 原子替换 → 重启 → 读 `--version` 校验，失败回滚。
9. 门户：AdGuard 已在 `portal.json` 登记为 `proxy` 3000；安装完成后门户「打开」才可用。不得把 3000 暴露到 LAN。
10. 采集：查询日志只留在 AdGuard 本地，Ostium 不复制、不上传；保留期默认 7 天，可在 AdGuard 内改。

## 5. 验收判据

- 安装前：53 owner = Ostium，3000/5353 空闲；安装后 AdGuard 只监听 `127.0.0.1:5353` 与 `127.0.0.1:3000`。
- 关闭过滤：LAN 查询路径与现在完全一致，抓包可见不经过 5353。
- 开启过滤：命中广告域名的查询被 AdGuard 拦截；普通域名解析正常，`dig` 结果与直连上游一致。
- 模拟 AdGuard 停止：查询在 300 ms 内回退，成功率不下降；指标出现 fallback 计数。
- 切换 scope 出口：旧 scope 缓存不再返回，AdGuard 缓存同步清空；新连接走新出口。
- 指定版本安装/降级：`/api/version` 与 AdGuard `--version` 一致；失败自动回滚且页面可读。
- 门户：票据换 Cookie 后能打开 AdGuard 登录页；未安装时「打开」置灰并说明原因。

## 6. 不做

- 不做 53 接管模式，不提供「停用内置 DNS」按钮。
- 不做 Pi-hole、mosdns、unbound 的同类入口。
- 不把 AdGuard 查询日志同步进 Ostium 指标库。
- 不在路由器上默认开启 DoH/DoT 服务端；需要时由用户在 AdGuard 内显式开启，并先做端口冲突检查。
