#!/usr/bin/env bash
#
# ostium-uninstall —— 停止 Ostium 并回滚宿主网络接管。
#
# 用法:
#   sudo ./scripts/uninstall.sh              # 停服务、删单元、回滚宿主网络，保留配置与数据库
#   sudo ./scripts/uninstall.sh --purge      # 额外删除 /root/.ostium
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
HOME_DIR="/root/.ostium"
UNIT="/etc/systemd/system/ostium.service"
PURGE=0

log() { printf '[uninstall] %s\n' "$*"; }
die() { printf '[uninstall][error] %s\n' "$*" >&2; exit 1; }

for arg in "$@"; do
    case "$arg" in
        --purge) PURGE=1 ;;
        -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
        *) die "未知参数: $arg" ;;
    esac
done

[ "$(id -u)" -eq 0 ] || die "请用 root 运行"

log "停止并禁用服务"
systemctl disable --now ostium.service >/dev/null 2>&1 || true
rm -f "$UNIT"
systemctl daemon-reload

log "回滚宿主网络接管"
bash "$SCRIPT_DIR/hostnet.sh" restore

if [ "$PURGE" = "1" ]; then
    log "删除配置目录 $HOME_DIR"
    rm -rf "$HOME_DIR"
fi

log "完成。宿主网络管理器状态："
printf '  NetworkManager: %s\n  networkd: %s\n  resolved: %s\n' \
    "$(systemctl is-active NetworkManager 2>/dev/null || echo inactive)" \
    "$(systemctl is-active systemd-networkd 2>/dev/null || echo inactive)" \
    "$(systemctl is-active systemd-resolved 2>/dev/null || echo inactive)"
log "如地址未自动恢复，执行: systemctl restart NetworkManager"
