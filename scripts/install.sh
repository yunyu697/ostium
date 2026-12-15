#!/usr/bin/env bash
#
# landscape-install —— 手动安装 Ostium，并让 Ostium 完全接管宿主网络。
#
# 用法:
#   sudo ./scripts/install.sh --binary /root/landscape-webserver --static-dir /root/landscape-static
#   sudo ./scripts/install.sh --binary ... --ifaces "ens18 ens19"
#
# 做的事:
#   1. 校验前提（内核 >= 6.12、BTF、root）
#   2. 落盘二进制与前端静态资源到 /root/.landscape-router
#   3. 宿主网络接管（scripts/hostnet.sh takeover）：摘掉 NM/networkd/ifupdown/dhcpcd/resolved/ufw
#   4. 写入 systemd 单元并启动
#
# 卸载请用 ./scripts/uninstall.sh（会先停服务再回滚宿主网络）。
#
set -euo pipefail

HOME_DIR="/root/.landscape-router"
UNIT="/etc/systemd/system/landscape.service"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
UI_LAN_PORT="${UI_LAN_PORT:-443}"

BINARY=""
STATIC_DIR=""
IFACES=""
ADMIN_USER=""
ADMIN_PASS=""

log()  { printf '[install] %s\n' "$*"; }
warn() { printf '[install][warn] %s\n' "$*" >&2; }
die()  { printf '[install][error] %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --binary)     BINARY="${2:-}"; shift 2 ;;
        --binary=*)   BINARY="${1#*=}"; shift ;;
        --static-dir) STATIC_DIR="${2:-}"; shift 2 ;;
        --static-dir=*) STATIC_DIR="${1#*=}"; shift ;;
        --ifaces)     IFACES="${2:-}"; shift 2 ;;
        --ifaces=*)   IFACES="${1#*=}"; shift ;;
        --admin-user) ADMIN_USER="${2:-}"; shift 2 ;;
        --admin-user=*) ADMIN_USER="${1#*=}"; shift ;;
        --admin-pass) ADMIN_PASS="${2:-}"; shift 2 ;;
        --admin-pass=*) ADMIN_PASS="${1#*=}"; shift ;;
        --purge)      die "--purge 属于卸载：请用 ./scripts/uninstall.sh --purge" ;;
        -h|--help)    sed -n '2,25p' "$0"; exit 0 ;;
        *) die "未知参数: $1" ;;
    esac
done

[ "$(id -u)" -eq 0 ] || die "请用 root 运行"

# 1. 前提检查
kernel="$(uname -r | cut -d- -f1)"
log "内核: $kernel"
awk -v k="$kernel" 'BEGIN{split(k,a,"."); if (a[1] < 6 || (a[1] == 6 && a[2] < 12)) exit 1}' ||
    die "需要 Linux 内核 >= 6.12（Ostium eBPF 依赖），当前 $kernel"
[ -e /sys/kernel/btf/vmlinux ] || die "未检测到 BTF（/sys/kernel/btf/vmlinux），请用带 BTF 的内核"

# 2. 落盘
mkdir -p "$HOME_DIR"
if [ -n "$BINARY" ]; then
    [ -f "$BINARY" ] || die "找不到二进制: $BINARY"
    install -m 0755 "$BINARY" "$HOME_DIR/landscape-webserver"
    log "二进制已安装: $HOME_DIR/landscape-webserver"
elif [ ! -x "$HOME_DIR/landscape-webserver" ]; then
    die "未提供 --binary，且 $HOME_DIR/landscape-webserver 不存在"
fi

if [ -n "$STATIC_DIR" ]; then
    [ -d "$STATIC_DIR" ] || die "找不到静态资源目录: $STATIC_DIR"
    rm -rf "$HOME_DIR/static"
    mkdir -p "$HOME_DIR/static"
    cp -a "$STATIC_DIR"/. "$HOME_DIR/static"/
    log "前端资源已安装: $HOME_DIR/static"
elif [ ! -f "$HOME_DIR/static/index.html" ]; then
    die "未提供 --static-dir，且 $HOME_DIR/static/index.html 不存在"
fi

# 3. 宿主网络接管（若已接管则跳过）
if [ -f /var/lib/landscape-hostnet/state ]; then
    log "检测到已有接管状态，跳过 takeover"
else
    log "开始接管宿主网络…"
    export IFACES
    if [ -n "$IFACES" ]; then
        bash "$SCRIPT_DIR/hostnet.sh" takeover --ifaces "$IFACES"
    else
        bash "$SCRIPT_DIR/hostnet.sh" takeover
    fi
fi

# 4. systemd 单元（接管结果持久化在 /etc 与 /var/lib 中，重启后依然生效，无需额外守护单元）
ADMIN_ARGS=""
[ -n "$ADMIN_USER" ] && ADMIN_ARGS="$ADMIN_ARGS --admin-user $ADMIN_USER"
[ -n "$ADMIN_PASS" ] && ADMIN_ARGS="$ADMIN_ARGS --admin-pass $ADMIN_PASS"

cat >"$UNIT" <<EOF
[Unit]
Description=Ostium
After=network.target

[Service]
Type=simple
User=root
WorkingDirectory=$HOME_DIR
ExecStart=$HOME_DIR/landscape-webserver$ADMIN_ARGS
Restart=always
RestartSec=3
LimitNOFILE=1048576
LimitMEMLOCK=infinity

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable --now landscape.service

# 5. 等面板起来，然后建 WAN 侧管理口保活映射
#    （WAN 链一旦启用，宿主 22/443 在 WAN 侧就收不到包，只有静态 NAT 能穿过去）
for _ in $(seq 1 30); do
    ss -lnt 2>/dev/null | grep -q ":${UI_LAN_PORT}" && break
    sleep 1
done

if ss -lnt 2>/dev/null | grep -q ":${UI_LAN_PORT}"; then
    log "${UI_LAN_PORT} 已监听，配置 WAN 侧管理口…"
    UI_LAN_PORT="$UI_LAN_PORT" bash "$SCRIPT_DIR/hostnet.sh" mgmt || warn "管理口保活映射未建成，启用 WAN 链前请手动执行 hostnet.sh mgmt"
else
    warn "等待 30 秒仍未监听 ${UI_LAN_PORT}，请查看 journalctl -u landscape"
fi

sleep 1
log "服务状态: $(systemctl is-active landscape)"
log "管理入口: LAN 侧 https://<LAN 侧 IP>:${UI_LAN_PORT}；WAN 侧 https://<WAN IP>:${UI_WAN_PORT:-8443} 与 ssh root@<WAN IP>（静态 NAT 保活）"
log "默认账号 root/root，首次登录请立即改密码（--admin-user / --admin-pass 可改）"
log "如需卸载并回滚宿主网络: sudo $SCRIPT_DIR/uninstall.sh"
