<div align="center">

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-green.svg)](https://www.gnu.org/licenses/gpl-3.0)  

**Ostium 按域名路由流量——不止 IP。每个 flow 拥有独立 DNS 服务器**

**DNS 应答填充内核 eBPF map。数据包通过 XDP/TC 导向**

**无用户态数据路径。无 iptables**

> 基于 Rust / eBPF 开发。

> Ostium 是 [Landscape](https://github.com/ThisSeanZhang/landscape) 的衍生版本（GPLv3，版权属于 ThisSeanZhang 及贡献者），本项目在其基础上修改。与上游项目无隶属或背书关系。

</div>

[简体中文](./README.zh.md) | [English](./README.md) | [文档](https://landscape.whileaway.dev/)

## 截图
![Ostium Web UI](./assets/main.zh.png)

## 架构

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/arch-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="./assets/arch-light.svg">
  <img alt="Ostium 架构图" src="./assets/arch-light.svg">
</picture>

Ostium 将流量导向分为两层：

**DNS 平面（用户态）。** flow 即策略组，设备通过 IP/MAC 加入。每个 flow 拥有独立的 Hickory DNS 服务器，独立缓存、上游（UDP/DoH/DoT/DoQ）和规则。DNS 应答填充对应流的 eBPF map。

**数据平面（内核态）。** XDP 与 TC 钩子读取 eBPF map，直接在内核中导向数据包。命中 flow 的数据包按策略导向，其余流量直接通过，不产生用户态切换开销。

DNS 解析 → eBPF 流 map → TC/XDP 内核导向 → 接口路由

DNS 平面决策。内核执行。

## 核心特性
* DNS 驱动 eBPF 分流 — DNS 应答填充对应流的 kernel map
* 细粒度 NAT — 默认采用比对称型 NAT 更严格的策略，按域名/IP 放通全锥型 NAT（[详情](https://landscape.whileaway.dev/zh/features/nat.html)）
* 每流独立 DNS 隔离 — 独立缓存与上游配置，无跨流泄漏
* 命中 flow 的数据包导入 Docker 容器 — 可运行任意 TProxy 兼容程序
* 地理数据库管理 — 支持 DAT/TXT 格式
* 完整 REST API — UI 所有功能均可脚本化

## 为什么选择 Ostium

**标准 Linux，不被锁定。** Debian、Arch、openSUSE。不仅是你的“路由”，更是“你的”路由。

**升级无忧。** 单目录管理。替换二进制即升级，配置自动迁移，降级同样支持。

**NAT，按需开放。** BT/PT 按需使用全锥型 NAT，其余默认使用严格 NAT — 域名/IP 级控制，不搞一刀切。

**故障不扩散。** 每流独立 DNS 和分流策略。容器挂了？只有经过它的流量受影响。

## 使用 lkit 安装

[Landscape Kit](https://github.com/landscape-router/landscape-kit) 提供 `lkit` 控制台与 CLI，用于安装和管理 Ostium —— 首次部署、更新、版本切换、备份/恢复、修复以及网络接管。

```bash
curl --proto '=https' --tlsv1.2 -fsSL https://github.com/landscape-router/landscape-kit/releases/latest/download/install.sh | sudo sh
# 或者：
wget -qO- https://github.com/landscape-router/landscape-kit/releases/latest/download/install.sh | sudo sh
```

然后启动控制台：

```bash
sudo lkit
```

`sudo lkit` 会打开交互式控制台。自动化场景请使用明确的子命令，例如 `sudo lkit --non-interactive install --password-file /root/lkit-password`。发布二进制支持基于 glibc 的 Linux `x86_64` 与 `aarch64`；不支持 Alpine 等 musl 发行版。

如果你希望手动安装，仍可使用下面的步骤。

### Debian 包与跨版本迁移

Debian 13.x 可以直接安装 `.deb`；跨 Debian 大版本前先用迁移工具导出：

```bash
sudo apt install ./landscape-router_0.29.0_amd64.deb
sudo landscape-migrate export --with-token --output /root/landscape-before-upgrade.tar.gz
sudo landscape-migrate verify /root/landscape-before-upgrade.tar.gz
```

安装包用 `dpkg-shlibdeps` 声明运行库依赖，`preinst` 检查内核与 BTF，apt hook 会提示 Debian 大版本升级，并且不会在宿主网络接管前自动启动服务。完整流程见 [docs/UPGRADE.zh.md](./docs/UPGRADE.zh.md) / [docs/UPGRADE.en.md](./docs/UPGRADE.en.md)。

> **裸机手动安装：必须让 Ostium 独占网络栈。**
> 刚装好的 Debian/Ubuntu 上，NetworkManager、systemd-networkd、systemd-resolved 仍在管理同一批网卡。直接起二进制会出现：同一张网卡两套 DHCP 租约（双地址、双默认路由）、53 端口被 resolved 占用导致内置 DNS 报错。请用下面的包装脚本，而不是直接 `./landscape-webserver` —— 它会做一次**有记录、可回滚**的宿主网络接管。

### 带宿主接管的手动安装（推荐）

```bash
# 先在本地准备好二进制与解压后的静态资源
sudo ./scripts/install.sh --binary ./landscape-webserver --static-dir ./static
```

它做的事：

1. 校验内核 ≥ 6.12 与 BTF；
2. 把二进制与前端资源装到 `/root/.landscape-router`；
3. 执行 `scripts/hostnet.sh takeover`：把目标网卡在 NetworkManager 中设为 unmanaged、备份并移走 `systemd-networkd` 配置、注释 `ifupdown` 里对应 stanza、停用 `dhcpcd`、让 `systemd-resolved` 释放 53 端口、关闭 `ufw`，最后清掉残留的 IPv4 地址与默认路由，交给 Ostium 重新下发；
4. 写入 systemd 单元并启动服务。

所有改动都记录在 `/var/lib/landscape-hostnet/state`，可精确回滚：

```bash
sudo ./scripts/hostnet.sh status                 # 查看宿主侧现状与接管记录
sudo ./scripts/hostnet.sh takeover               # 仅接管，不启动服务
sudo ./scripts/hostnet.sh restore                # 回滚到接管前
sudo ./scripts/uninstall.sh [--purge]            # 停服务 + 删单元 + 回滚宿主网络
```

如果目标网卡正好承载当前 ssh 会话，takeover/restore 会自动把自己放进临时 systemd 单元里执行，清地址不会中断操作本身；期间会有一次短暂断连，等 Ostium 重新拿到 WAN 地址即可。

#### 停服务与回滚的顺序：先 restore，再考虑停服务

takeover 会把 `/etc/resolv.conf` 指向 `127.0.0.1`（DNS 交给 Ostium 自己提供）。只看服务状态的话，`systemctl stop landscape` 之后宿主的 DNS 会立刻失效，`curl`、`apt`、`ping` 域名全部报“无法解析”——看起来像“网络坏了”，其实是 resolv.conf 还指着一个已经没人监听的地址。

正确顺序：

```bash
systemctl stop landscape
bash scripts/hostnet.sh restore     # 恢复 NM/networkd/ifupdown/dhcpcd/resolved/ufw 以及原 resolv.conf
```

`uninstall.sh` 内部就是按这个顺序做的；手工操作照抄即可。反过来（先 restore 再停服务）也没问题，restore 不依赖服务状态。

#### 管理入口：WAN 链开启时用静态 NAT 保活

Ostium 是路由器：WAN 路由服务一启用，eBPF 的 WAN 链就接管该网卡的入口流量，把它重定向进 LAN，**宿主自己的 22/443 在 WAN 侧就此收不到包**。这不是故障，是路由器的默认姿态。

唯一还能穿过去的是静态 NAT —— 把 WAN 端口 DNAT 到 LAN 网关地址（也就是宿主自己）。所以管理口要自己给自己做一条映射：

```bash
sudo ./scripts/hostnet.sh mgmt                    # 建两条保活映射（幂等，可重复执行）
sudo ./scripts/hostnet.sh mgmt --mgmt-ports '22 9000'   # 额外保活其它端口
```

默认建两条：

- `WAN 22 → 192.168.5.1:22`：WAN 侧 SSH 保活；
- `WAN 8443 → 192.168.5.1:443`：WAN 侧面板入口。

`install.sh` 在服务起来并监听到 443 之后会自动调用 `mgmt`；`hostnet.sh guard` 验收通过时也会补一次，所以正常安装流程下不需要你手动处理。

> 坑：eBPF 的 NAT 表按 **LAN 端口** 做 key，同一个 LAN 端口只能挂一个 WAN 端口。所以不要再给 `443` 建 `443 → 443`，那会把 `8443 → 443` 顶掉（实测：新增之后 8443 立刻不通，删掉立刻恢复）。

实测（Debian 13，`ens18=10.0.0.220/24`，`br-lan=192.168.5.1/24`）：

| WAN 链 | 22 | 443（直连） | 8443（NAT） | LAN 客户端出网 |
| --- | --- | --- | --- | --- |
| 关 | 通 | 通 | 不通 | 不通 |
| 开 | 通（保活映射） | 不通 | 通 | 通 |

早先“一开 WAN 链就失联、只能进 console 救”的根本原因不是链本身，而是缺这两条映射；补上之后 WAN 链开着也能正常 SSH 和管理。

#### 从别的网段打开管理界面

有了上面两条映射，运维机在 WAN 网段（如 `10.0.0.0/24`）时可以直接用：

```bash
ssh root@<WAN IP>                        # 22 保活
https://<WAN IP>:8443                    # 面板（自签证书，忽略告警）
```

如果映射没建成、或你就是想走 LAN 侧，仍可用 SSH 隧道兜底：

```bash
ssh -L 8443:192.168.5.1:443 root@<WAN IP>
# 然后打开 https://127.0.0.1:8443
```

> 自检：`sudo ./scripts/hostnet.sh guard` 会在接管后确认“目标网卡是否真的拿到 IPv4、443 是否在监听”，不满足就自动回滚（接管时默认在 180 秒后自动跑一次，可用 `--no-guard` 关闭）；验收通过时会顺带补齐 WAN 侧管理口保活映射。

## 快速开始

### 前提条件

- Linux 内核 ≥ 6.12，启用 BTF/BPF，需要 `root` 权限；不支持非 Linux 内核（FreeBSD、macOS）
- Docker（可选，用于容器导流）

### 1. 创建配置目录

```bash
mkdir -p /root/.landscape-router
```

### 2. 下载发布资源

- 从 [Releases](https://github.com/ThisSeanZhang/landscape/releases)（后端二进制和前端静态资源分开发布）
  - 下载 `static.zip`
  - 下载对应架构的 `landscape-webserver` 二进制文件
- 解压到 `/root/.landscape-router/static`（可额外指定，此为默认路径）

### 3. 启动 Ostium

使用 `root` 运行：

```bash
./landscape-webserver
```

默认参数：配置目录 `/root/.landscape-router`，HTTPS 端口 `443`，用户/密码 `root` / `root`。首次登录后请立即修改默认密码。

Ostium 可以在没有预置配置文件的情况下直接启动。如果你想通过 `landscape_init.toml` 进行初始化，请查看文档站中的配置说明。

更多参数可通过 `./landscape-webserver --help` 查看。

### 4. 打开管理界面

- `http://landscape.local:80` 会自动跳转到 HTTPS
- `https://landscape.local:443` 打开 Web UI
- `https://landscape.local:443/api/docs` 打开 REST API 文档

## systemd 服务

确认服务运行正常后，可以把它配置成 `systemd` 服务：

```ini
[Unit]
Description=Ostium

[Service]
ExecStart=/root/landscape-webserver
Restart=always
User=root
LimitMEMLOCK=infinity

[Install]
WantedBy=multi-user.target
```

请把 `ExecStart` 改成你实际的二进制路径。

## 开发

构建指南：[BUILD.md](./BUILD.md) | [BUILD.zh.md](./BUILD.zh.md)

## License

- `landscape-ebpf`：[GNU General Public License v2.0](https://www.gnu.org/licenses/old-licenses/gpl-2.0.html)
- 其他部分：[GNU General Public License v3.0](https://www.gnu.org/licenses/gpl-3.0.html)

如果你有建议或遇到问题，请在这里提交 Issue：<https://github.com/ThisSeanZhang/landscape/issues>
