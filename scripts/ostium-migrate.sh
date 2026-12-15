#!/usr/bin/env bash
set -euo pipefail

SERVICE="${OSTIUM_SERVICE:-ostium.service}"
START_SERVICE="${OSTIUM_START_SERVICE:-1}"
HOME_DIR="${OSTIUM_HOME:-/root/.ostium}"
BIN="${OSTIUM_BIN:-/usr/lib/ostium/ostium-webserver}"
FORMAT="ostium-migration-v1"

log() { printf '%s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

need_root() {
    [ "$(id -u)" -eq 0 ] || die "run as root"
}

bundle_version() {
    if [ -x "$BIN" ]; then
        "$BIN" --version 2>/dev/null | awk '{print $NF}' | head -n1
    fi
}

usage() {
    cat <<'EOF'
Usage:
  ostium-migrate export [--output FILE] [--with-token] [--offline]
  ostium-migrate import BUNDLE [--force]
  ostium-migrate verify BUNDLE

Export uses the SQLite online backup API by default, so ostium.service
keeps running and the database is a consistent snapshot. --offline stops the
service and copies the files directly. Import stops the service, backs up the
current database, restores the bundle, and starts the service. Host-network
takeover state is intentionally not copied; run ostium-hostnet takeover on
the new machine.
EOF
}

sqlite_backup() {
    local src="$1" dst="$2"
    python3 - "$src" "$dst" <<'PY'
import sqlite3, sys
src_path, dst_path = sys.argv[1], sys.argv[2]
src = sqlite3.connect(f"file:{src_path}?mode=ro", uri=True)
dst = sqlite3.connect(dst_path)
try:
    src.backup(dst)
finally:
    dst.close()
    src.close()
PY
}

export_bundle() {
    local output="" with_token=0 offline=0
    while [ $# -gt 0 ]; do
        case "$1" in
            --output) output="${2:?}"; shift 2 ;;
            --with-token) with_token=1; shift ;;
            --offline) offline=1; shift ;;
            *) die "unknown export option: $1" ;;
        esac
    done
    [ -f "$HOME_DIR/ostium_db.sqlite" ] || die "database not found under $HOME_DIR"
    [ -f "$HOME_DIR/ostium_init.lock" ] || die "ostium_init.lock not found; refusing to export a bundle that would wipe config on import"

    local stamp; stamp="$(date +%Y%m%d-%H%M%S)"
    [ -n "$output" ] || output="/root/ostium-migration-$stamp.tar.gz"
    local stage; stage="$(mktemp -d)"
    local payload="$stage/payload"
    mkdir -p "$payload/metric" "$payload/geo"

    local service_stopped=0
    cleanup() {
        rm -rf "${stage:-}"
        if [ "${service_stopped:-0}" = "1" ]; then
            systemctl start "$SERVICE" >/dev/null 2>&1 || true
        fi
    }
    trap cleanup EXIT
    trap 'cleanup; exit 1' HUP INT TERM

    if [ "$offline" = "1" ]; then
        if systemctl is-active --quiet "$SERVICE"; then
            log "stopping $SERVICE for an offline snapshot"
            systemctl stop "$SERVICE"
            service_stopped=1
        fi
        cp -a "$HOME_DIR/ostium_db.sqlite" "$payload/"
        for suffix in -wal -shm; do
            [ -f "$HOME_DIR/ostium_db.sqlite$suffix" ] && cp -a "$HOME_DIR/ostium_db.sqlite$suffix" "$payload/"
        done
    else
        command -v python3 >/dev/null || die "python3 is required for an online snapshot; use --offline"
        sqlite_backup "$HOME_DIR/ostium_db.sqlite" "$payload/ostium_db.sqlite"
    fi

    cp -a "$HOME_DIR/ostium_init.lock" "$payload/"
    [ -f "$HOME_DIR/ostium_init.toml" ] && cp -a "$HOME_DIR/ostium_init.toml" "$payload/"
    if [ "$with_token" = "1" ] && [ -f "$HOME_DIR/ostium_api_token" ]; then
        cp -a "$HOME_DIR/ostium_api_token" "$payload/"
    fi
    if [ -d "$HOME_DIR/metric" ]; then
        local db base
        for db in "$HOME_DIR/metric"/*.sqlite; do
            [ -f "$db" ] || continue
            base="$(basename "$db")"
            if [ "$offline" = "1" ]; then
                cp -a "$db" "$payload/metric/"
            else
                sqlite_backup "$db" "$payload/metric/$base"
            fi
        done
    fi
    if [ -d "$HOME_DIR/geo/cache" ]; then
        cp -a "$HOME_DIR/geo/cache" "$payload/geo/"
    fi

    {
        printf 'FORMAT=%s\n' "$FORMAT"
        printf 'CREATED=%s\n' "$(date -Iseconds)"
        printf 'HOSTNAME=%s\n' "$(hostname)"
        printf 'OSTIUM_VERSION=%s\n' "$(bundle_version || true)"
        printf 'SOURCE_HOME=%s\n' "$HOME_DIR"
        printf 'INCLUDES_TOKEN=%s\n' "$with_token"
        printf 'INTERFACES=%s\n' "$(ip -o link show 2>/dev/null | awk -F': ' '{print $2}' | paste -sd, - || true)"
    } >"$stage/manifest.env"

    ( cd "$payload" && find . -type f ! -name 'SHA256SUMS' -print0 | sort -z | xargs -0 -r sha256sum ) >"$stage/SHA256SUMS"
    tar -C "$stage" -czf "$output" manifest.env SHA256SUMS payload
    log "bundle: $output"
    log "size: $(du -h "$output" | awk '{print $1}')"
    log "manifest:"
    sed 's/^/  /' "$stage/manifest.env"
}

stop_service() {
    if systemctl is-active --quiet "$SERVICE"; then
        log "stopping $SERVICE"
        systemctl stop "$SERVICE"
    fi
}

import_bundle() {
    local bundle="" force=0
    while [ $# -gt 0 ]; do
        case "$1" in
            --force) force=1; shift ;;
            *) bundle="$1"; shift ;;
        esac
    done
    [ -n "$bundle" ] || die "missing bundle path"
    [ -f "$bundle" ] || die "bundle not found: $bundle"
    verify_bundle "$bundle"

    local stage; stage="$(mktemp -d)"
    trap 'rm -rf "${stage:-}"' EXIT
    tar -C "$stage" -xzf "$bundle"
    [ -f "$stage/payload/ostium_db.sqlite" ] || die "bundle has no database"
    [ -f "$stage/payload/ostium_init.lock" ] || die "bundle has no ostium_init.lock; import would wipe the configuration"

    local current bundle_ver
    current="$(bundle_version || true)"
    bundle_ver="$(sed -n 's/^OSTIUM_VERSION=//p' "$stage/manifest.env" | head -n1)"
    if [ -n "$current" ] && [ -n "$bundle_ver" ]; then
        if [ "$(printf '%s\n%s\n' "$current" "$bundle_ver" | sort -V | head -n1)" != "$current" ]; then
            log "warning: bundle version $bundle_ver is newer than this binary $current"
        fi
    fi

    if [ -f "$HOME_DIR/ostium_db.sqlite" ] && [ "$force" != "1" ]; then
        die "$HOME_DIR already has a database; pass --force to replace it (a backup is made first)"
    fi

    stop_service
    local stamp; stamp="$(date +%Y%m%d-%H%M%S)"
    local backup="/root/ostium-pre-migrate-$stamp.tar.gz"
    if [ -f "$HOME_DIR/ostium_db.sqlite" ]; then
        if [ -f "$HOME_DIR/ostium_init.toml" ]; then
            tar -C "$HOME_DIR" -czf "$backup" ostium_db.sqlite ostium_init.lock \
                ostium_init.toml 2>/dev/null || true
        else
            tar -C "$HOME_DIR" -czf "$backup" ostium_db.sqlite ostium_init.lock \
                2>/dev/null || true
        fi
        log "backup: $backup"
    fi

    mkdir -p "$HOME_DIR/metric"
    cp -a "$stage/payload/ostium_db.sqlite" "$HOME_DIR/"
    rm -f "$HOME_DIR/ostium_db.sqlite-wal" "$HOME_DIR/ostium_db.sqlite-shm"
    cp -a "$stage/payload/ostium_init.lock" "$HOME_DIR/"
    [ -f "$stage/payload/ostium_init.toml" ] && cp -a "$stage/payload/ostium_init.toml" "$HOME_DIR/"
    if [ -f "$stage/payload/ostium_api_token" ]; then
        cp -a "$stage/payload/ostium_api_token" "$HOME_DIR/"
    fi
    if [ -d "$stage/payload/metric" ]; then
        cp -a "$stage/payload/metric/." "$HOME_DIR/metric/"
    fi
    if [ -d "$stage/payload/geo/cache" ]; then
        mkdir -p "$HOME_DIR/geo/cache"
        cp -a "$stage/payload/geo/cache/." "$HOME_DIR/geo/cache/"
    fi

    chown -R root:root "$HOME_DIR"
    chmod 600 "$HOME_DIR/ostium_db.sqlite" 2>/dev/null || true
    [ -f "$HOME_DIR/ostium_api_token" ] && chmod 400 "$HOME_DIR/ostium_api_token"
    if [ "$START_SERVICE" = "1" ]; then
        systemctl start "$SERVICE"
        sleep 2
        if ! systemctl is-active --quiet "$SERVICE"; then
            die "ostium.service failed to start; inspect journalctl -u $SERVICE and restore $backup if needed"
        fi
        log "imported; service is active"
    else
        log "imported; service start skipped (OSTIUM_START_SERVICE=0)"
    fi
    log "host network state was not imported. On the new machine run: ostium-hostnet takeover --ifaces '<wan> <lan>'"
}

verify_bundle() {
    local bundle="$1"
    [ -f "$bundle" ] || die "bundle not found: $bundle"
    local list; list="$(mktemp)"
    tar -tzf "$bundle" >"$list"
    if grep -Eq '^(/|\.\./|payload/\.\./)' "$list"; then
        rm -f "$list"
        die "bundle contains unsafe paths"
    fi
    if ! grep -x 'payload/ostium_db.sqlite' "$list" >/dev/null; then
        rm -f "$list"
        die "bundle has no payload/ostium_db.sqlite"
    fi
    if ! grep -x 'payload/ostium_init.lock' "$list" >/dev/null; then
        rm -f "$list"
        die "bundle has no payload/ostium_init.lock"
    fi
    if ! grep -x 'manifest.env' "$list" >/dev/null; then
        rm -f "$list"
        die "bundle has no manifest.env"
    fi
    rm -f "$list"
    log "verified: $bundle"
}

need_root
cmd="${1:-}"; shift || true
case "$cmd" in
    export) export_bundle "$@" ;;
    import) import_bundle "$@" ;;
    verify) [ $# -eq 1 ] || die "usage: ostium-migrate verify BUNDLE"; verify_bundle "$1" ;;
    ""|-h|--help|help) usage ;;
    *) die "unknown command: $cmd" ;;
esac
