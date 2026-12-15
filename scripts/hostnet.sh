#!/usr/bin/env bash
#
# landscape-hostnet —— 让 Ostium 独占宿主网络栈，并提供可回滚的恢复。
#
# 用法:
#   sudo ./scripts/hostnet.sh status                     # 查看宿主侧网络管理现状
#   sudo ./scripts/hostnet.sh takeover [--ifaces en..]    # 接管（摘掉宿主网络管理器 + 清地址）
#   sudo ./scripts/hostnet.sh restore                     # 回滚到接管前
#   sudo ./scripts/hostnet.sh guard                       # 验收：接管后是否真的被 Ostium 接住
#   sudo ./scripts/hostnet.sh mgmt [--mgmt-ports '22']    # 建/补 WAN 侧管理口保活映射（SSH + 8443 面板）
#
# 说明:
#   - 只修改本机文件与 systemd 单元状态，不依赖网络下载。
#   - 所有改动都记录在 STATE_DIR 中，restore 只回滚“自己改过的”东西，重复执行安全。
#   - 如果目标网卡正是当前 ssh 会话所走的网卡，takeover/restore 会自动脱离到 systemd 单元里执行，
#     避免清地址时把自己的连接打断（执行后可用 status 或 state 文件确认结果）。
#
set -euo pipefail

STATE_DIR="/var/lib/landscape-hostnet"
STATE_FILE="${STATE_DIR}/state"
BACKUP_DIR="${STATE_DIR}/backup"
GUARD_DELAY="${GUARD_DELAY:-180}"

NM_CONF="/etc/NetworkManager/conf.d/99-landscape-hostnet.conf"
RESOLVED_DROPIN_DIR="/etc/systemd/resolved.conf.d"
RESOLVED_DROPIN="${RESOLVED_DROPIN_DIR}/99-landscape-hostnet.conf"
IFUPDOWN_CONF="/etc/network/interfaces"

log()  { printf '[hostnet] %s\n' "$*"; }
warn() { printf '[hostnet][warn] %s\n' "$*" >&2; }
die()  { printf '[hostnet][error] %s\n' "$*" >&2; exit 1; }

need_root() { [ "$(id -u)" -eq 0 ] || die "请用 root 运行"; }

state_has() { [ -f "$STATE_FILE" ] && grep -q "^$1=" "$STATE_FILE"; }
state_get() { [ -f "$STATE_FILE" ] || return 1; sed -n "s/^$1=//p" "$STATE_FILE" | head -1; }
state_put() {
    mkdir -p "$STATE_DIR"
    if state_has "$1"; then
        sed -i "s|^$1=.*|$1=$2|" "$STATE_FILE"
    else
        printf '%s=%s\n' "$1" "$2" >>"$STATE_FILE"
    fi
}

# ---------- 目标网卡 ----------
detect_ifaces() {
    if [ -n "${IFACES:-}" ]; then
        printf '%s\n' $IFACES
        return
    fi
    # 默认：所有名称形如 en*/eth* 的物理网卡（不含 lo / br- / veth / docker / tun）
    for path in /sys/class/net/*; do
        name="$(basename "$path")"
        case "$name" in
            lo|br-*|veth*|docker*|tun*|tap*|dummy*|bond*|ifb*) continue ;;
        esac
        case "$name" in
            en*|eth*) printf '%s\n' "$name" ;;
        esac
    done
}

iface_of_ssh() {
    local ip iface
    ip="$(printf '%s' "${SSH_CLIENT:-}" | awk '{print $1}')"
    [ -n "$ip" ] || return 1
    iface="$(ip route get "$ip" 2>/dev/null | sed -n 's/.* dev \([^ ]*\).*/\1/p' | head -1)"
    [ -n "$iface" ] || return 1
    printf '%s' "$iface"
}

# 若目标网卡包含当前 ssh 承载网卡，则以独立 systemd 单元运行自身，避免连接被打断
maybe_detach() {
    local cmd="$1"; shift
    [ "${DETACHED:-0}" = "1" ] && return 0

    local carrier iface hit=0
    carrier="$(iface_of_ssh || true)"
    if [ -n "$carrier" ]; then
        for iface in $TARGET_IFACES; do
            [ "$iface" = "$carrier" ] && hit=1
        done
    fi
    [ "$hit" = "1" ] || return 0

    local unit
    unit="landscape-hostnet-${cmd}-$(date +%s)"
    log "目标网卡包含 ssh 承载网卡($carrier)，改由 systemd 单元 ${unit} 后台执行"
    systemd-run --unit="$unit" --collect --no-block \
        --property=Type=oneshot \
        --setenv=DETACHED=1 \
        --setenv=IFACES="$TARGET_IFACES" \
        /usr/bin/env bash "$(readlink -f "$0")" "$cmd" --no-detach >/dev/null
    log "已提交：systemctl status ${unit}  /  journalctl -u ${unit} -n 50"
    log "等待约 20~40 秒后重连，或运行: sudo $0 status"
    exit 0
}

# ---------- 各项接管/回滚 ----------
nm_conf_content() {
    local list="" iface
    for iface in $TARGET_IFACES; do list="${list}interface-name:${iface};"; done
    cat <<EOF
# 由 landscape-hostnet 生成：这些网卡交给 Ostium 管理，NetworkManager 不再插手
[keyfile]
unmanaged-devices=${list}
EOF
}

takeover_nm() {
    systemctl is-active --quiet NetworkManager || return 0
    state_put NM_TOUCHED 1
    mkdir -p "$(dirname "$NM_CONF")" "$BACKUP_DIR"
    [ -f "$NM_CONF" ] && cp -a "$NM_CONF" "${BACKUP_DIR}/nm-conf.pre-existing"
    nm_conf_content >"$NM_CONF"
    local iface
    for iface in $TARGET_IFACES; do
        command -v nmcli >/dev/null 2>&1 && nmcli device set "$iface" managed no >/dev/null 2>&1 || true
    done
    systemctl reload NetworkManager 2>/dev/null || systemctl restart NetworkManager
    log "NetworkManager: 已将 ${TARGET_IFACES} 设为 unmanaged"
}

takeover_networkd() {
    systemctl is-active --quiet systemd-networkd || return 0
    local found=0 f
    mkdir -p "${BACKUP_DIR}/networkd"
    for f in /etc/systemd/network/*.network; do
        [ -e "$f" ] || continue
        mv "$f" "${BACKUP_DIR}/networkd/"
        found=1
    done
    if [ "$found" = "1" ]; then
        # /run 下的配置由生成器从 /etc 产出，随 /etc 一起消失；重启后由 restore 恢复的配置再生成
        rm -f /run/systemd/network/*.network 2>/dev/null || true
        state_put NETWORKD_TOUCHED 1
        systemctl restart systemd-networkd
        log "systemd-networkd: 已移除并备份 /etc/systemd/network 下的配置"
    else
        warn "systemd-networkd 在跑，但 /etc/systemd/network 下没有配置文件，未改动"
    fi
}

takeover_ifupdown() {
    [ -f "$IFUPDOWN_CONF" ] || return 0
    local iface hit=0
    for iface in $TARGET_IFACES; do
        grep -qE "^[[:space:]]*(auto|iface|allow-)[[:space:]]+.*${iface}([[:space:]]|\$)" "$IFUPDOWN_CONF" && hit=1
    done
    [ "$hit" = "1" ] || return 0

    mkdir -p "$BACKUP_DIR"
    cp -a "$IFUPDOWN_CONF" "${BACKUP_DIR}/interfaces"
    # 注释掉目标网卡的 stanza：auto <if> / allow-* <if> / iface <if> ...
    awk -v ifaces="$TARGET_IFACES" '
        BEGIN { n = split(ifaces, a, " "); for (i = 1; i <= n; i++) t[a[i]] = 1 }
        /^[[:space:]]*(auto|allow-[a-z]+)[[:space:]]/ {
            hit = 0; for (i = 2; i <= NF; i++) if (t[$i]) hit = 1
            if (hit) { print "# [landscape-hostnet] " $0; next }
        }
        /^[[:space:]]*iface[[:space:]]/ {
            hit = ($2 in t); if (hit) { inblk = 1; print "# [landscape-hostnet] " $0; next }
            inblk = 0
        }
        { if (inblk) print "# [landscape-hostnet] " $0; else print }
    ' "${BACKUP_DIR}/interfaces" >"$IFUPDOWN_CONF"
    # 关键：仅改文件不够，正在跑的 ifup / dhcp 客户端会把地址再加回来，必须显式 down 掉
    if systemctl is-active --quiet networking 2>/dev/null; then
        state_put NETWORKING_WAS_ACTIVE 1
    fi
    for iface in $TARGET_IFACES; do
        command -v ifdown >/dev/null 2>&1 && ifdown --force "$iface" >/dev/null 2>&1 || true
    done
    systemctl stop networking >/dev/null 2>&1 || true

    state_put IFUPDOWN_TOUCHED 1
    log "ifupdown: 已注释 ${IFUPDOWN_CONF} 中目标网卡配置，并 ifdown / 停止 networking"
}

takeover_dhcpcd() {
    local touched=0
    if systemctl is-active --quiet dhcpcd 2>/dev/null; then
        systemctl disable --now dhcpcd >/dev/null 2>&1 || true
        state_put DHCPCD_WAS_SYSTEMD 1
        touched=1
    fi
    # 非 systemd 管理的 dhcpcd（ifupdown 钩子拉起的）也要停掉，否则会抢回地址
    if pgrep -x dhcpcd >/dev/null 2>&1; then
        pkill -x dhcpcd >/dev/null 2>&1 || true
        touched=1
    fi
    [ "$touched" = "1" ] || return 0
    state_put DHCPCD_TOUCHED 1
    log "dhcpcd: 已停止"
}

takeover_resolved() {
    # Ostium 自带 DNS，需要 53 端口；systemd-resolved 的 stub 会占用它
    if systemctl is-active --quiet systemd-resolved; then
        mkdir -p "$RESOLVED_DROPIN_DIR"
        cat >"$RESOLVED_DROPIN" <<'EOF'
# 由 landscape-hostnet 生成：释放 53 端口给 Ostium DNS
[Resolve]
DNSStubListener=no
EOF
        state_put RESOLVED_TOUCHED 1
        systemctl restart systemd-resolved
        log "systemd-resolved: 已关闭 DNSStubListener（53 端口让给 Ostium）"
    fi

    if [ -f /etc/resolv.conf ]; then
        cp -a /etc/resolv.conf "${BACKUP_DIR}/resolv.conf" 2>/dev/null || true
        state_put RESOLV_CONF_TOUCHED 1
        printf '# 由 landscape-hostnet 生成：指向 Ostium 内置 DNS\nnameserver 127.0.0.1\n' >/etc/resolv.conf
    fi
}

takeover_ufw() {
    command -v ufw >/dev/null 2>&1 || return 0
    ufw status 2>/dev/null | grep -q "Status: active" || return 0
    ufw disable >/dev/null 2>&1 || true
    state_put UFW_TOUCHED 1
    log "ufw: 已关闭（与 Ostium eBPF 规则冲突）"
}

takeover_flush() {
    local iface
    for iface in $TARGET_IFACES; do
        ip -4 addr flush dev "$iface" 2>/dev/null || true
        ip -4 route show default 2>/dev/null | awk -v d="$iface" '$0 ~ ("dev " d " ") {print}' |
            while read -r line; do
                # shellcheck disable=SC2086
                ip -4 route del $line 2>/dev/null || true
            done
    done
    log "已清空 ${TARGET_IFACES} 的 IPv4 地址与默认路由，交由 Ostium 重新下发"
}

# ---------- restore ----------
restore_nm() {
    state_has NM_TOUCHED || return 0
    if [ -f "${BACKUP_DIR}/nm-conf.pre-existing" ]; then
        cp -a "${BACKUP_DIR}/nm-conf.pre-existing" "$NM_CONF"
    else
        rm -f "$NM_CONF"
    fi
    if systemctl list-unit-files NetworkManager.service >/dev/null 2>&1; then
        systemctl is-active --quiet NetworkManager || systemctl start NetworkManager || true
        local iface
        for iface in $TARGET_IFACES; do
            nmcli device set "$iface" managed yes >/dev/null 2>&1 || true
        done
        systemctl reload NetworkManager 2>/dev/null || systemctl restart NetworkManager || true
    fi
    log "NetworkManager: 已恢复托管"
}

restore_networkd() {
    state_has NETWORKD_TOUCHED || return 0
    local f
    for f in "${BACKUP_DIR}/networkd"/*; do
        [ -e "$f" ] || continue
        cp -a "$f" /etc/systemd/network/
    done
    rm -rf "${BACKUP_DIR}/networkd"
    systemctl restart systemd-networkd 2>/dev/null || true
    log "systemd-networkd: 配置已还原"
}

restore_ifupdown() {
    state_has IFUPDOWN_TOUCHED || return 0
    [ -f "${BACKUP_DIR}/interfaces" ] || return 0
    cp -a "${BACKUP_DIR}/interfaces" "$IFUPDOWN_CONF"
    if state_has NETWORKING_WAS_ACTIVE; then
        systemctl start networking >/dev/null 2>&1 || true
        local iface
        for iface in $TARGET_IFACES; do
            command -v ifup >/dev/null 2>&1 && ifup "$iface" >/dev/null 2>&1 || true
        done
    fi
    log "ifupdown: ${IFUPDOWN_CONF} 已还原，networking 已重新拉起"
}

restore_dhcpcd() {
    state_has DHCPCD_TOUCHED || return 0
    if state_has DHCPCD_WAS_SYSTEMD; then
        systemctl enable --now dhcpcd >/dev/null 2>&1 || true
    fi
    log "dhcpcd: 已恢复（由 ifupdown/networking 重新拉起）"
}

restore_resolved() {
    if state_has RESOLVED_TOUCHED; then
        rm -f "$RESOLVED_DROPIN"
        systemctl restart systemd-resolved 2>/dev/null || true
        log "systemd-resolved: 已恢复 DNSStubListener"
    fi
    if state_has RESOLV_CONF_TOUCHED && [ -f "${BACKUP_DIR}/resolv.conf" ]; then
        cp -a "${BACKUP_DIR}/resolv.conf" /etc/resolv.conf
        log "/etc/resolv.conf 已还原"
    fi
}

restore_ufw() {
    state_has UFW_TOUCHED || return 0
    ufw enable >/dev/null 2>&1 || true
    log "ufw: 已重新启用"
}

# ---------- 子命令 ----------
svc_state() {
    local st
    st="$(systemctl is-active "$1" 2>/dev/null || true)"
    printf '%s' "${st:-inactive}"
}

cmd_status() {
    printf 'target ifaces  : %s\n' "$(detect_ifaces | tr '\n' ' ')"
    printf 'state file     : %s %s\n' "$STATE_FILE" "$([ -f "$STATE_FILE" ] && echo '(存在，已接管)' || echo '(不存在，未接管)')"
    [ -f "$STATE_FILE" ] && sed 's/^/  /' "$STATE_FILE"
    printf 'NetworkManager : %s\n' "$(svc_state NetworkManager)"
    printf 'networkd       : %s\n' "$(svc_state systemd-networkd)"
    printf 'resolved       : %s\n' "$(svc_state systemd-resolved)"
    printf 'networking     : %s\n' "$(svc_state networking)"
    printf 'ufw            : %s\n' "$(command -v ufw >/dev/null && (ufw status 2>/dev/null | head -1) || echo '未安装')"
    local iface addr
    for iface in $(detect_ifaces); do
        addr="$(ip -4 -br addr show "$iface" 2>/dev/null || true)"
        printf '%s\n' "${addr:-$iface (无 IPv4/不存在)}"
    done
}

cmd_takeover() {
    need_root
    if [ -f "$STATE_FILE" ]; then
        die "检测到已有接管状态（$STATE_FILE）。如需重做，请先执行: $0 restore"
    fi
    mkdir -p "$STATE_DIR" "$BACKUP_DIR"
    TARGET_IFACES="$(detect_ifaces | tr '\n' ' ')"
    [ -n "${TARGET_IFACES// /}" ] || die "没有找到可用网卡，请用 --ifaces 显式指定"
    maybe_detach takeover

    log "目标网卡: ${TARGET_IFACES}"
    state_put IFACES "$TARGET_IFACES"
    state_put TAKEN_AT "$(date -Iseconds)"

    takeover_nm
    takeover_networkd
    takeover_ifupdown
    takeover_dhcpcd
    takeover_resolved
    takeover_ufw
    takeover_flush

    state_put DONE 1
    log "接管完成。接下来启动 Ostium：systemctl enable --now landscape"

    # 安全网：接管会清掉宿主地址，若 Ostium 在 GUARD_DELAY 秒内没接住网络（无 IPv4 / 443 未监听），
    # 自动回滚到接管前，避免把机器锁在网络外只能进 console。
    if [ "${NO_GUARD:-0}" != "1" ]; then
        systemctl stop landscape-hostnet-guard.timer >/dev/null 2>&1 || true
        systemd-run --on-active="${GUARD_DELAY}" --unit=landscape-hostnet-guard --collect \
            --property=Type=oneshot /usr/bin/env bash "$(readlink -f "$0")" guard --no-guard >/dev/null 2>&1 \
            && log "已排入验收守护：${GUARD_DELAY} 秒后若仍未接住网络将自动回滚" \
            || warn "未能排入验收守护（继续手动执行 $0 guard 检查）"
    fi
}

cmd_restore() {
    need_root
    if [ ! -f "$STATE_FILE" ]; then
        warn "没有接管记录，无需恢复"
        return 0
    fi
    TARGET_IFACES="$(state_get IFACES || true)"
    maybe_detach restore

    restore_nm
    restore_networkd
    restore_ifupdown
    restore_dhcpcd
    restore_resolved
    restore_ufw

    mkdir -p "${BACKUP_DIR}/removed-state"
    mv "$STATE_FILE" "${BACKUP_DIR}/removed-state/state.$(date +%s)"
    log "已恢复宿主网络管理；接管记录已归档到 ${BACKUP_DIR}/removed-state/"
    log "提示：如需宿主重新获取地址，可执行 systemctl restart NetworkManager"
}


# ---------- WAN 侧管理口保活 ----------
#
# WAN 链接管 ens18 后，入口流量被 eBPF 重定向进 LAN，宿主自身的 22/443 在 WAN 侧再也收不到包。
# 唯一还穿得过的是静态 NAT（DNAT 到 LAN 网关地址，也就是宿主自己）。
# 所以给管理口建一条“自身 DNAT”，WAN 链开着也能 SSH / 开面板。
#
#   WAN 22   -> 192.168.5.1:22     (SSH)
#   WAN 8443 -> 192.168.5.1:443   (Ostium 面板)
#
# 注意：eBPF NAT 表按 LAN 端口做 key，同一个 LAN 端口只能挂一个 WAN 端口，
# 所以不要再给 443 建 443->443（会把 8443 顶掉）。
LAND_HOME="${LAND_HOME:-/root/.landscape-router}"
TOKEN_FILE="${LAND_HOME}/landscape_api_token"
MGMT_PORTS="${MGMT_PORTS:-22}"
UI_WAN_PORT="${UI_WAN_PORT:-8443}"
UI_LAN_PORT="${UI_LAN_PORT:-443}"
API_BASE="${API_BASE:-https://127.0.0.1:${UI_LAN_PORT}/api/v1}"

api_get()  { curl -sk --max-time 15 -H "Authorization: Bearer $(cat "$TOKEN_FILE")" "${API_BASE}$1"; }
api_post() {
    curl -sk --max-time 20 -X POST -H "Authorization: Bearer $(cat "$TOKEN_FILE")" \
        -H 'Content-Type: application/json' -d "$1" "${API_BASE}$2"
}

wan_link_id() {
    api_get /services/wan-links 2>/dev/null |
        python3 -c 'import json,sys;d=json.load(sys.stdin).get("data") or [];print(d[0]["id"] if d else "")' 2>/dev/null
}

mapping_names() {
    api_get /nat/static_mappings/v4 2>/dev/null |
        python3 -c 'import json,sys;[print(m.get("name") or "") for m in json.load(sys.stdin).get("data") or []]' 2>/dev/null
}

add_mapping() {
    local name="$1" wan="$2" lan="$3" remark="$4" link="$5" body resp
    body="$(printf '{"name":"%s","enable":true,"remark":"%s","wan_link_id":"%s","mapping_pair_ports":[{"wan_port":%s,"lan_port":%s}],"lan_target":{"t":"address","ipv4":"192.168.5.1"},"l4_protocols":[6]}' \
        "$name" "$remark" "$link" "$wan" "$lan")"
    resp="$(api_post "$body" /nat/static_mappings/v4)"
    case "$resp" in
        *'"id"'*) log "已建立映射 ${wan} -> 192.168.5.1:${lan} (${name})" ; return 0 ;;
        *)        warn "建立映射失败（${name}）：${resp:-无响应}" ; return 1 ;;
    esac
}

cmd_mgmt() {
    need_root
    [ -r "$TOKEN_FILE" ] || die "找不到 API token: $TOKEN_FILE（Ostium 是否已启动过？）"
    has_listener || die "Ostium 未在监听 443，无法配置管理口映射"
    local link names rc=0
    link="$(wan_link_id)"
    [ -n "$link" ] || die "没有 WAN 链路配置（先启动 Ostium 并建好 WAN 链路）"
    names="$(mapping_names)"

    # SSH：WAN 端口 -> 宿主自身
    local p
    for p in $MGMT_PORTS; do
        if printf '%s\n' "$names" | grep -qx "mgmt-wan-${p}"; then
            log "已存在映射 ${p} -> 192.168.5.1:${p}（跳过）"
        else
            add_mapping "mgmt-wan-${p}" "$p" "$p" "WAN ${p} -> LAN ${p} (keep host management reachable)" "$link" || rc=1
        fi
    done

    # 面板：WAN 8443 -> LAN 443
    if printf '%s\n' "$names" | grep -qx "ui-${UI_WAN_PORT}"; then
        log "已存在映射 ${UI_WAN_PORT} -> 192.168.5.1:${UI_LAN_PORT}（跳过）"
    else
        add_mapping "ui-${UI_WAN_PORT}" "$UI_WAN_PORT" "$UI_LAN_PORT" \
            "WAN ${UI_WAN_PORT} -> LAN ${UI_LAN_PORT} (Ostium UI)" "$link" || rc=1
    fi

    log "当前管理入口：ssh root@<WAN IP>:${MGMT_PORTS%% *}，https://<WAN IP>:${UI_WAN_PORT}"
    log "提醒：eBPF NAT 按 LAN 端口做 key，同一 LAN 端口只保留一个 WAN 端口映射"
    return "$rc"
}

# ---------- 验收守护 ----------
has_ipv4() {
    local iface="$1"
    ip -4 -br addr show "$iface" 2>/dev/null | grep -qE '([0-9]{1,3}\.){3}[0-9]{1,3}' || return 1
}

has_listener() {
    ss -lnt 2>/dev/null | grep -q ":${UI_LAN_PORT}" || return 1
}

cmd_guard() {
    need_root
    if [ ! -f "$STATE_FILE" ] || ! state_has DONE; then
        log "未接管或接管未完成，无需验收"
        return 0
    fi
    local iface ok=0
    for iface in $(state_get IFACES); do
        if has_ipv4 "$iface"; then ok=1; fi
    done
    if [ "$ok" = "1" ] && systemctl is-active --quiet landscape && has_listener; then
        log "验收通过：目标网卡已有 IPv4，${UI_LAN_PORT} 正在监听"
        # 顺手把 WAN 侧管理口保活映射补上，否则 WAN 链一开就只能在 PVE console 里救。
        if cmd_mgmt >/dev/null 2>&1; then
            log "管理口保活映射已就绪（WAN 侧可 SSH / 开面板）"
        else
            warn "管理口保活映射未能自动建立，请手动执行: $0 mgmt"
        fi
        return 0
    fi
    warn "验收失败：Ostium 没有接住网络（IPv4=${ok}, service=$(svc_state landscape), listener=$(has_listener && echo yes || echo no)）"
    warn "正在自动回滚到接管前的宿主网络……"
    systemctl stop landscape >/dev/null 2>&1 || true
    DETACHED=1 cmd_restore
    warn "已回滚：宿主网络管理器恢复、地址重新下发。请排查 Ostium 的 WAN/LAN 配置后再重试。"
    return 1
}

# ---------- 参数解析 ----------
CMD="${1:-status}"; shift || true

while [ $# -gt 0 ]; do
    case "$1" in
        --ifaces) IFACES="${2:-}"; shift 2 ;;
        --ifaces=*) IFACES="${1#*=}"; shift ;;
        --mgmt-ports) MGMT_PORTS="${2:-}"; shift 2 ;;
        --mgmt-ports=*) MGMT_PORTS="${1#*=}"; shift ;;
        --no-detach) DETACHED=1; shift ;;
        --no-guard) NO_GUARD=1; shift ;;
        *) die "未知参数: $1" ;;
    esac
done

case "$CMD" in
    status)   cmd_status ;;
    takeover) cmd_takeover ;;
    restore)  cmd_restore ;;
    guard)    cmd_guard ;;
    mgmt)     cmd_mgmt ;;
    -h|--help|help) sed -n '2,22p' "$0" ;;
    *) die "用法: $0 {status|takeover|restore|guard|mgmt} [--ifaces 'ens18 ens19'] [--mgmt-ports '22'] [--no-guard]" ;;
esac
