#!/usr/bin/env bash
# R-2d04028a: 发布前 carrier 测试历史闸。
#
# 载波历史会把 veth/admin down 的测试观察事件写进 history.json。发布前必须不可逆清理并重启，
# 不能让测试历史随正式版本上线，也不能在文档里声称内核 carrier_changes 已归零。
# 本脚本只读远端 history.json：非空或读不到就拒绝（退出 1）并给出清理重启命令；
# 清理后部署链里的重启会把服务内存状态复位，下一次轮询写出空历史。
#
# 模式：
#   --mode restart     完整部署会重启 ostium -> 文件不存在也放行（重启即空）
#   --mode no-restart  只换静态、不重启 -> 必须有空历史文件，文件不存在直接拒绝
set -uo pipefail

HOST="10.0.0.220"
PASSWORD="123456"
MODE="restart"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --host) HOST="${2:-}"; shift 2 ;;
        --password) PASSWORD="${2:-}"; shift 2 ;;
        --mode) MODE="${2:-}"; shift 2 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

if [[ "${MODE}" != "restart" && "${MODE}" != "no-restart" ]]; then
    echo "[link-history] --mode 只接受 restart / no-restart" >&2
    exit 2
fi

SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=8 -o ServerAliveInterval=5 -o ServerAliveCountMax=2 -o ConnectionAttempts=1"
REMOTE='f=/root/.ostium/link-diagnostics/history.json; if [ -f "$f" ]; then printf "OSTIUM_LINK_HISTORY_EXISTS\n"; cat "$f"; else printf "OSTIUM_LINK_HISTORY_ABSENT\n"; fi'

export SSHPASS="${PASSWORD}"
OUT="$(timeout -k 5 20 sshpass -e ssh ${SSH_OPTS} "root@${HOST}" "${REMOTE}" 2>/dev/null)" || {
    echo "[link-history] 读不到远端 carrier 历史（ssh 或 timeout 失败）" >&2
    exit 1
}
OUT="${OUT//$'\r'/}"

CLEAN_HINT="ssh root@${HOST} 'rm -f /root/.ostium/link-diagnostics/history.json && systemctl restart ostium'"
FIRST="${OUT%%$'\n'*}"
case "${FIRST}" in
    OSTIUM_LINK_HISTORY_ABSENT)
        if [[ "${MODE}" == "restart" ]]; then
            echo "[link-history] 远端 history.json 不存在；发布流程随后重启 ostium，按空历史放行"
            exit 0
        fi
        echo "[link-history] 远端 history.json 不存在：只换静态不重启，无法证明测试历史已清理" >&2
        echo "[link-history] 先在 220 清理并重启：${CLEAN_HINT}" >&2
        exit 1
        ;;
    OSTIUM_LINK_HISTORY_EXISTS) ;;
    *)
        echo "[link-history] 远端返回无法识别（未拿到 history.json 状态）" >&2
        exit 1
        ;;
esac

BODY="${OUT#*$'\n'}"
if [[ "${OUT}" != *$'\n'* ]]; then BODY=""; fi
COUNT="$(
    printf '%s' "${BODY}" | python3 -c '
import json, sys
try:
    doc = json.load(sys.stdin)
except Exception as exc:
    print("invalid:" + str(exc).splitlines()[0])
    raise SystemExit(2)
if not isinstance(doc, dict):
    print("invalid:顶层不是对象")
    raise SystemExit(2)
if "events" not in doc:
    events = []
else:
    events = doc["events"]
if not isinstance(events, list):
    print("invalid:events 字段不是数组")
    raise SystemExit(2)
last_poll_at = doc.get("last_poll_at")
if not isinstance(last_poll_at, int) or last_poll_at <= 0:
    print("invalid:last_poll_at 缺失或非正整数（不像服务写出的历史文件）")
    raise SystemExit(2)
if not isinstance(doc.get("tracked"), dict):
    print("invalid:tracked 字段缺失或不是对象")
    raise SystemExit(2)
print(len(events))
raise SystemExit(0 if len(events) == 0 else 1)
'
)"
rc=$?
if [[ ${rc} -eq 0 ]]; then
    echo "[link-history] 远端 carrier 历史为空（events=0），放行"
    exit 0
fi
if [[ "${COUNT}" == invalid:* ]]; then
    echo "[link-history] 远端 carrier 历史文件无法解析（${COUNT}）；发布前必须不可逆清理并重启" >&2
else
    echo "[link-history] 远端 carrier 历史仍有 ${COUNT:-?} 条事件；发布前必须不可逆清理并重启" >&2
fi
echo "[link-history] 在 220 上执行：${CLEAN_HINT}" >&2
exit 1
