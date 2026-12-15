#!/usr/bin/env bash
#
# Ostium 一次性迁移：旧 Landscape 安装目录/服务单元/数据文件改名，保留旧文件可回退。
#
# 用法（在 220 上 root 执行）：
#   bash migrate_to_ostium.sh \
#     --binary /root/ostium-webserver.new \
#     --static-tgz /root/ostium-static.tgz
#
# 回退（把目录、文件名、应用单元、服务全部改回旧 Landscape）：
#   bash migrate_to_ostium.sh --rollback
#
# 设计约束：
#   - 不删除旧数据；目录用 mv 整体改名，单个文件只做 rename。
#   - 已存在同名新文件时跳过，不覆盖。
#   - 新服务单元启动失败时，脚本退出并提示执行 --rollback。
#
set -euo pipefail

OLD_HOME="/root/.landscape-router"
NEW_HOME="/root/.ostium"
OLD_UNIT="/etc/systemd/system/landscape.service"
NEW_UNIT="/etc/systemd/system/ostium.service"
BINARY=""
STATIC_TGZ=""
ROLLBACK=0
STATE_FILE="$NEW_HOME/.migrate-state"

log() { printf '[migrate] %s\n' "$*"; }
warn() { printf '[migrate][warn] %s\n' "$*" >&2; }
die() { printf '[migrate][error] %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --binary) BINARY="${2:-}"; shift 2 ;;
        --binary=*) BINARY="${1#*=}"; shift ;;
        --static-tgz) STATIC_TGZ="${2:-}"; shift 2 ;;
        --static-tgz=*) STATIC_TGZ="${1#*=}"; shift ;;
        --rollback) ROLLBACK=1; shift ;;
        -h|--help) sed -n '2,26p' "$0"; exit 0 ;;
        *) die "未知参数: $1" ;;
    esac
done

[ "$(id -u)" -eq 0 ] || die "请用 root 运行"

if [ "$ROLLBACK" -eq 1 ]; then
    [ -d "$NEW_HOME" ] || die "找不到 $NEW_HOME，无法回退"
    APPS_WERE_ACTIVE=""
    [ -f "$STATE_FILE" ] && APPS_WERE_ACTIVE="$(cat "$STATE_FILE")"

    log "停止 ostium.service"
    systemctl stop ostium.service >/dev/null 2>&1 || true
    systemctl disable ostium.service >/dev/null 2>&1 || true

    SYSTEMD_DIR="/etc/systemd/system"
    for app in mihomo sing-box tailscale; do
        new="$SYSTEMD_DIR/ostium-app-${app}.service"
        old="$SYSTEMD_DIR/landscape-app-${app}.service"
        [ -f "$new" ] || continue
        systemctl stop "ostium-app-${app}.service" >/dev/null 2>&1 || true
        systemctl disable "ostium-app-${app}.service" >/dev/null 2>&1 || true
        sed -i "s#/root/.ostium#/root/.landscape-router#g" "$new"
        if [ ! -e "$old" ]; then
            mv "$new" "$old"
            log "应用单元回退 ostium-app-${app}.service -> landscape-app-${app}.service"
        else
            warn "$old 已存在，保留 $new"
        fi
    done

    # 文件和目录名反向改回；新二进制留在目录中不参与旧服务启动。
    for name in ostium_db.sqlite ostium_db.sqlite-wal ostium_db.sqlite-shm \
                ostium.toml ostium_init.lock ostium_init.toml ostium_api_token; do
        old_name="${name/ostium/landscape}"
        if [ -f "$NEW_HOME/$name" ] && [ ! -e "$NEW_HOME/$old_name" ]; then
            mv "$NEW_HOME/$name" "$NEW_HOME/$old_name"
            log "文件回退 $name -> $old_name"
        fi
    done
    if [ -f "$NEW_HOME/ostium-webserver.legacy" ]; then
        mv "$NEW_HOME/ostium-webserver.legacy" "$NEW_HOME/landscape-webserver"
        log "旧二进制恢复为 landscape-webserver"
    fi
    if [ -d "$NEW_HOME/static.legacy" ]; then
        if [ ! -e "$NEW_HOME/static.ostium" ]; then
            mv "$NEW_HOME/static" "$NEW_HOME/static.ostium" 2>/dev/null || true
            mv "$NEW_HOME/static.legacy" "$NEW_HOME/static"
            log "旧静态目录已恢复"
        fi
    fi
    sed -i -e "s#/root/.ostium#/root/.landscape-router#g" "$NEW_HOME/landscape.toml" 2>/dev/null || true

    mv "$NEW_HOME" "$OLD_HOME"
    systemctl daemon-reload
    systemctl enable landscape.service >/dev/null 2>&1 || true
    systemctl restart landscape.service
    for _ in $(seq 1 30); do
        [ "$(systemctl is-active landscape.service 2>/dev/null || true)" = "active" ] && break
        sleep 1
    done
    if [ "$(systemctl is-active landscape.service 2>/dev/null || true)" != "active" ]; then
        systemctl status landscape.service --no-pager -l >&2 || true
        die "landscape.service 未恢复 active，请人工检查 $OLD_HOME"
    fi
    for app in $APPS_WERE_ACTIVE; do
        systemctl enable --now "landscape-app-${app}.service" >/dev/null 2>&1 || warn "landscape-app-${app}.service 启动失败"
    done
    log "已回退为 Landscape；新目录内容仍在 $OLD_HOME 内（ostium-webserver、static.ostium）"
    exit 0
fi
[ -n "$BINARY" ] || die "必须给 --binary（新 ostium-webserver 的绝对路径）"
[ -f "$BINARY" ] || die "找不到二进制: $BINARY"

if [ -d "$OLD_HOME" ] && [ ! -e "$NEW_HOME" ]; then
    log "停止旧服务 landscape.service"
    systemctl stop landscape.service >/dev/null 2>&1 || true
    log "目录改名 $OLD_HOME -> $NEW_HOME"
    mv "$OLD_HOME" "$NEW_HOME"
elif [ -d "$NEW_HOME" ]; then
    log "已存在 $NEW_HOME，跳过目录改名"
else
    die "既没有 $OLD_HOME 也没有 $NEW_HOME"
fi

rename_if_exists() {
    local old="$1" new="$2"
    if [ -f "$NEW_HOME/$old" ] && [ ! -e "$NEW_HOME/$new" ]; then
        mv "$NEW_HOME/$old" "$NEW_HOME/$new"
        log "文件改名 $old -> $new"
    elif [ -f "$NEW_HOME/$old" ] && [ -e "$NEW_HOME/$new" ]; then
        warn "$old 与 $new 同时存在，保留两者"
    fi
}

# 数据库三个文件一起改，避免只剩 WAL/SHM 找不到主库。
rename_if_exists "landscape_db.sqlite" "ostium_db.sqlite"
rename_if_exists "landscape_db.sqlite-wal" "ostium_db.sqlite-wal"
rename_if_exists "landscape_db.sqlite-shm" "ostium_db.sqlite-shm"
rename_if_exists "landscape.toml" "ostium.toml"
rename_if_exists "landscape_init.lock" "ostium_init.lock"
rename_if_exists "landscape_init.toml" "ostium_init.toml"
rename_if_exists "landscape_api_token" "ostium_api_token"

# 配置中的绝对路径与文件名一起改；旧配置里可能直接写死了旧路径。
if [ -f "$NEW_HOME/ostium.toml" ]; then
    sed -i \
        -e "s#/root/.landscape-router#/root/.ostium#g" \
        -e "s#landscape_db.sqlite#ostium_db.sqlite#g" \
        -e "s#landscape_api_token#ostium_api_token#g" \
        -e "s#landscape_init.toml#ostium_init.toml#g" \
        -e "s#landscape_init.lock#ostium_init.lock#g" \
        "$NEW_HOME/ostium.toml"
    log "已重写 ostium.toml 内的旧路径"
fi

# 安装新二进制。先备份旧二进制（rename，不删除）。
mkdir -p "$NEW_HOME"
if [ -f "$NEW_HOME/landscape-webserver" ] && [ ! -e "$NEW_HOME/ostium-webserver" ]; then
    mv "$NEW_HOME/landscape-webserver" "$NEW_HOME/ostium-webserver.legacy"
    log "旧二进制保留为 ostium-webserver.legacy"
fi
install -m 0755 "$BINARY" "$NEW_HOME/ostium-webserver"
log "已安装 $NEW_HOME/ostium-webserver"

if [ -n "$STATIC_TGZ" ]; then
    [ -f "$STATIC_TGZ" ] || die "找不到静态包: $STATIC_TGZ"
    if [ -d "$NEW_HOME/static" ]; then
        mv "$NEW_HOME/static" "$NEW_HOME/static.legacy"
        log "旧静态目录保留为 static.legacy"
    fi
    mkdir -p "$NEW_HOME/static"
    tar -xzf "$STATIC_TGZ" -C "$NEW_HOME/static"
    log "已解包静态资源"
fi

if [ ! -f "$NEW_HOME/static/index.html" ]; then
    die "缺少 $NEW_HOME/static/index.html"
fi

# 应用单元：旧名 landscape-app-*，新名 ostium-app-*。单元内容里的旧路径一起改。
SYSTEMD_DIR="/etc/systemd/system"
APPS="mihomo sing-box tailscale"
APPS_WERE_ACTIVE=""
for app in $APPS; do
    old="$SYSTEMD_DIR/landscape-app-${app}.service"
    new="$SYSTEMD_DIR/ostium-app-${app}.service"
    [ -f "$old" ] || continue
    if systemctl is-active --quiet "landscape-app-${app}.service"; then
        APPS_WERE_ACTIVE="$APPS_WERE_ACTIVE $app"
    fi
    systemctl stop "landscape-app-${app}.service" >/dev/null 2>&1 || true
    systemctl disable "landscape-app-${app}.service" >/dev/null 2>&1 || true
    sed -i "s#/root/.landscape-router#/root/.ostium#g" "$old"
    if [ ! -e "$new" ]; then
        mv "$old" "$new"
        log "应用单元改名 landscape-app-${app}.service -> ostium-app-${app}.service"
    else
        warn "ostium-app-${app}.service 已存在，保留 $old"
    fi
done
systemctl daemon-reload
printf '%s\n' "$APPS_WERE_ACTIVE" >"$STATE_FILE"

cat >"$NEW_UNIT" <<EOF
[Unit]
Description=Ostium
After=network.target

[Service]
Type=simple
User=root
WorkingDirectory=$NEW_HOME
ExecStart=$NEW_HOME/ostium-webserver --config-dir $NEW_HOME --web $NEW_HOME/static
Restart=always
RestartSec=3
LimitNOFILE=1048576
LimitMEMLOCK=infinity
Environment=LANDSCAPE_HOME=$NEW_HOME
Environment=LANDSCAPE_CONF_PATH=$NEW_HOME

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl disable landscape.service >/dev/null 2>&1 || true
systemctl enable ostium.service >/dev/null
systemctl restart ostium.service

for _ in $(seq 1 30); do
    [ "$(systemctl is-active ostium.service 2>/dev/null || true)" = "active" ] && break
    sleep 1
done
if [ "$(systemctl is-active ostium.service 2>/dev/null || true)" != "active" ]; then
    warn "ostium.service 未进入 active；旧单元 $OLD_UNIT 仍保留，执行 --rollback 可整体回退"
    systemctl status ostium.service --no-pager -l >&2 || true
    exit 1
fi

log "ostium.service active"
for app in $APPS_WERE_ACTIVE; do
    systemctl enable --now "ostium-app-${app}.service" >/dev/null 2>&1 || warn "ostium-app-${app}.service 启动失败"
done
log "旧目录/文件未删除；执行 bash migrate_to_ostium.sh --rollback 可整体回退"
