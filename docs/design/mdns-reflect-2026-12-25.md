# 跨 VLAN mDNS 反射（L1 / 26.13.2）

mDNS 只在自己那一段广播域里有效：访客 VLAN 的手机看不见 LAN 的 AirPlay / 打印机，
因为 5353 的多播根本过不了路由器。L1 做的是「把选定的 mDNS 报文从一段搬到另一段」，
并且**只搬用户点过名的服务类型**。本文件是本轮唯一口径来源。

## 1. 三条口径

1. **默认关闭**。没有配置、配置损坏、白名单为空、接口不足两个，都等于不反射；
   不存在「装上就开始转发」的默认行为。
2. **只反射白名单服务**。报文里必须至少出现一个服务类型（`_xxx._tcp` / `_xxx._udp`），
   且出现的**每一个**服务类型都在白名单里，才转发；出现一个没点名的服务类型，
   整条报文丢弃（不做逐条记录裁剪——裁剪 NAPTR/TXT 会让对端拿到残缺记录）。
3. **不额外占 5353**。Ostium 不 bind、不 listen `0.0.0.0:5353`，只从 `AF_PACKET` 旁路收帧；
   5353 上的监听者仍是既有的 DNS/mDNS 服务（Ostium 自身就坐在这个端口上，不是 avahi），
   反射不给它增加任何监听者。`GET` 里 `binds_5353=false` 是硬事实，不是配置项。

## 2. 采集与转发

- 采集：每个参与反射的接口开一个 `AF_PACKET`（`ETH_P_IP`）套接字，按 `sll_ifindex` 绑定；
  只吃 `UDP:5353 → 224.0.0.251`（含单播回执 `dst_port=5353`），VLAN tag 由内核剥，
  带 802.1Q 的帧按 `0x8100` 偏移再读。
- 丢弃自己的回声：`sll_pkttype == PACKET_OUTGOING` 的帧不处理——否则每反射一次就会
  在自己的出口上再收一次，形成回环。
- 转发：单个 `AF_INET` UDP 套接字，`IP_MULTICAST_IF` 指向出口接口的 IPv4 地址、
  `IP_MULTICAST_TTL=255`（mDNS 规定），`sendto 224.0.0.251:5353`。出口 = 参与接口里
  除入口之外的每一个；没有 IPv4 的接口跳过并记 `last_error`。
- 只做 IPv4。IPv6 的 `ff02::fb` 本轮不做，`GET` 里 `ipv6_reflect=false` 写明，
  L3 若需要再单开一轮，不在验收里冒充已覆盖。

## 3. 白名单

- 条目形态固定 `_服务._传输`（`_airplay._tcp`、`_ipp._tcp`、`_googlecast._tcp` …），
  允许带 `.local` 后缀，统一小写去空格；非法条目直接 400，不静默丢弃。
- 服务类型从报文里"认"出来：标签序列中出现 `_tcp` / `_udp` 且其后紧跟 `local` 时，
  取前一个标签组成服务类型。子类型 `_printer._sub._ipp._tcp.local` 归到 `_ipp._tcp`，
  不要求用户把子类型也列一遍。
- 服务枚举查询 `_services._dns-sd._udp.local` 归到 `_dns-sd._udp`：没点名就不放行。
- 上限 32 条；重复条目去重后保存。

## 4. TTL / 缓存

- `cache_ttl_secs`（0–60，默认 5）是**去重窗口**，不是记录 TTL：key =（入口接口, 报文载荷哈希），
  窗口内同一条报文不再重复反射。mDNS 查询会按 1s / 2s / 4s 重发，
  没有这层窗口会把同一问题连续搬到对岸三次以上。
- 设 0 表示不去重（每帧都转），用于排障；不接受负数与超过 60 秒的值。
- 缓存表上限 2048 条，超出按过期时间清最旧，不做无界增长。

## 5. 接口与统计

- 配置 `LAND_HOME_PATH/mdns_reflect.json`，目录 `0700`、文件 `0600`、同目录 `.tmp` 后 rename；
  坏文件按「默认关闭」启动并记日志，不阻塞进程。
- `GET /api/v1/system/mdns-reflect`：配置 + 运行态（`running`、每接口 `capturing/packets/last_error`）
  + 计数（`seen`、`reflected`、`dropped_no_service`、`dropped_not_allowed`、`dropped_cache`、
  `dropped_parse`、`dropped_send`）+ `binds_5353=false` + `ipv6_reflect=false` + `notes`。
- `PUT /api/v1/system/mdns-reflect`：保存即生效（supervisor 每秒对齐一次配置与套接字），
  返回保存后的状态视图。
- 接口地址每秒刷新一次：配置保存时接口还没拿到 IPv4（DHCP 未回、网桥刚起）的，
  地址一到就自动作为出口参与转发，不需要再保存一遍。
- 错误码：`mdns_reflect.invalid`(400) —— 接口不存在 / 不足两个 / 重复 / 超过 8 个、
  白名单为空或非法条目、TTL 越界；`mdns_reflect.store_failed`(500) —— 写盘失败。

## 6. 边界

- 不改防火墙、不改接口配置、不动既有的 5353 监听者；反射是纯旁路进程内行为，停服务即停。
- 不做 IGMP snooping / 不做 mDNS 代理应答（不替别人回答），只做搬运。
- 不做「按客户端 MAC 允许」这类 ACL：白名单的粒度是服务类型，设备级放行留给后续轮次。
- 不做跨 WAN：参与接口必须存在于本机且不是 `lo`；WAN 口要不要开由用户自己选，
  代码不判断分区归属。
- 本轮的 220 验收用合成 mDNS 报文（RFC 6762 线格式）跑通白名单/去重/不抢端口；
  真实设备（AirPlay / 打印机）跨 VLAN 联调在 L3 做，L1 不声称已验证真实设备。
