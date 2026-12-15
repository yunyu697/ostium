# Ostium 升级与迁移

我是 Ostium 的维护者。这份文档只讲一件事：怎么在不把现有配置弄丢的前提下，把 Ostium 从一个 Debian 换到另一个 Debian。

先把结论放在前面：

- 同一个 Debian 大版本内的安全更新，风险低，正常 `apt upgrade` 即可。
- 跨 Debian 大版本，不要在原机上直接硬升。优先“新机安装 + 导入数据 + 重新接管网络”。
- 必须带走的是 `/root/.ostium/ostium_db.sqlite` 和 `ostium_init.lock`。少了 lock，Ostium 会认为这是一台新机器，可能把配置清空。
- 不要带走 `/var/lib/ostium-hostnet`。网络接管状态和接口名绑定，换机后必须重新做。

## 1. 先确认当前环境

```bash
ostium-upgrade-check
```

它会打印内核、Debian 版本、BTF、服务状态和安装基线。Ostium 的硬门槛是：

- Linux 内核 >= 6.12
- `/sys/kernel/btf/vmlinux` 存在
- root 运行
- Debian 13.x 是当前支持基线，Debian 14 需要先验证

如果 BTF 不存在，或者内核低于 6.12，先不要升级，先换内核。

## 2. 同版本 Debian 更新

Debian 13.x 内部的 `apt update && apt upgrade` 可以正常做。Ostium 的 `.deb` 已经用 `dpkg-shlibdeps` 声明了运行库依赖，安全更新不会因为库版本变化把已安装的二进制弄坏。

只有一件事要注意：不要为了“顺手”把 `debian.sources` 改成下一个大版本。那就是跨版本升级，不是安全更新。

## 3. 跨版本升级：推荐新机冷迁移

这是我最推荐的方式，也是回滚成本最低的方式。

### 3.1 在旧机导出

```bash
sudo ostium-migrate export --with-token \
  --output /root/ostium-before-upgrade.tar.gz
sudo ostium-migrate verify /root/ostium-before-upgrade.tar.gz
```

默认使用 SQLite online backup，不需要停服务。导出包里有：

- `ostium_db.sqlite`
- `ostium_init.lock`
- `ostium_init.toml`（如果存在）
- `metric/*.sqlite`
- `geo/cache`
- `ostium_api_token`（带 `--with-token` 时）
- `manifest.env` 和 `SHA256SUMS`

`manifest.env` 里的 `INTERFACES` 是旧机网卡名。新机装好后先对照 `ip -o link show`，接口名不一致时，最稳妥的做法是用 udev / systemd `.link` 把新网卡命名成旧名字，再导入。否则 WAN/LAN、静态 NAT 会错位。

### 3.2 在新机安装

新机装 Debian 13.x，确认内核和 BTF 达标，然后：

```bash
sudo apt install ./ostium_26.1.0_amd64.deb
sudo OSTIUM_START_SERVICE=0 ostium-migrate import \
  /root/ostium-before-upgrade.tar.gz --force
```

还没有接管网络前，不要让服务先跑起来。导入完成后：

```bash
sudo ostium-hostnet takeover --ifaces 'ens18 ens19'
sudo systemctl enable --now ostium.service
```

`--ifaces` 按“WAN LAN”的顺序写，具体名字以新机为准。

### 3.3 验收

```bash
ostium-upgrade-check
systemctl is-active ostium.service
ip route
```

再从浏览器确认：

- 8443 面板能打开
- DNS 解析正常
- 分流追踪能出结果
- 静态映射、WAN/LAN、证书都还在

## 4. 原地跨版本升级

只有在有 console / IPMI / 物理键盘屏幕的情况下才做。远程 SSH 升级 Debian 大版本，网络中断后你无法收尾。

```bash
# 1. 导出并验证
sudo ostium-migrate export --with-token \
  --output /root/ostium-before-upgrade.tar.gz
sudo ostium-migrate verify /root/ostium-before-upgrade.tar.gz

# 2. 把网络还给 Debian
sudo ostium-hostnet restore

# 3. 切换软件源到新 Debian（按你的镜像源实际路径修改）
#    然后执行
sudo apt update
sudo apt full-upgrade

# 4. 安装新的 Ostium 包
sudo apt install ./ostium_26.1.0_amd64.deb

# 5. 先不要启动服务，导入旧数据
sudo OSTIUM_START_SERVICE=0 ostium-migrate import \
  /root/ostium-before-upgrade.tar.gz --force

# 6. 重新接管网络，再启动
sudo ostium-hostnet takeover --ifaces 'ens18 ens19'
sudo systemctl enable --now ostium.service
```

如果第 3 步之后机器没起来，不要在现场反复重装。保留磁盘，先用 console 把 `ostium_db.sqlite` 和 `ostium_init.lock` 取出来，再按“新机冷迁移”恢复。

## 5. apt 升级提示

安装包会放一个 apt hook：`/etc/apt/apt.conf.d/99ostium-guard`。

当 `base-files` 的候选版本跨 Debian 大版本时，它会在 apt 输出里打印警告，并写入：

```bash
cat /run/ostium/upgrade-warning
```

它只提示，不拦安全更新。如果你确实想在无人值守环境里强制拦住跨版本升级：

```bash
sudo OSTIUM_BLOCK_DIST_UPGRADE=1 apt upgrade
```

## 6. 回滚

导入前，`ostium-migrate import` 会自动把当前数据库备份到：

```bash
/root/ostium-pre-migrate-<时间戳>.tar.gz
```

需要回滚时：

```bash
sudo systemctl stop ostium.service
sudo tar -C /root/.ostium -xzf /root/ostium-pre-migrate-<时间戳>.tar.gz
sudo systemctl start ostium.service
```

不要删除 `/root/.ostium`。这个目录里不只有数据库，还有证书、指标、Geo 缓存和初始化锁。

## 7. 哪些东西不要搬

- `/var/lib/ostium-hostnet`：接管状态、备份和接口名绑定，换机必须重做。
- `/root/.ostium/static*`：前端静态文件，新包自带。
- `/root/.ostium/*.bak-*`、`static.old-*`：历史备份，搬过去只会占空间。
- `/root/.ostium/logs`：日志没有迁移价值。
- `unix_link/register.sock`：运行时 socket，不要复制。
- Docker 数据：如果新机也要保留容器，单独迁 `/var/lib/docker`，不要塞进 Ostium 迁移包。

## 8. 迁移包校验

```bash
sudo ostium-migrate verify /path/to/bundle.tar.gz
```

校验只做结构和路径安全检查，不会执行导入。导入完成后至少确认：

- `systemctl is-active ostium.service`
- 8443 面板可访问
- `ostium_init.lock` 还在
- 原有设备、DNS、分流规则、证书都在

如果接口名变了，先改网卡名，再改配置。不要先启动服务再猜。
