#!/usr/bin/env bash
# Chụp cửa sổ Timbre thật (macOS) ở chế độ minh hoạ: không mở mic, không ghi cài đặt.
#
#   scripts/shoot.sh one <ra.png> [BIEN=gia_tri ...]   chụp một ảnh
#   scripts/shoot.sh all                                chụp cả bộ vào docs/screenshots/
#
# Biến môi trường của chế độ minh hoạ (xem docs/architecture.md): TIMBRE_TAB=voice|mic|soundboard|devices|settings,
# TIMBRE_LANG=vi|en, TIMBRE_THEME=light|dark, TIMBRE_DEMO_UPDATE=1, TIMBRE_DEMO_SCROLL=bottom, TIMBRE_DEMO_STATE=..., TIMBRE_DEMO_CABLE=...,
# TIMBRE_DEMO_NARROW=receiver (mic 48 kHz mà cắt dò được ~7 kHz), TIMBRE_DEMO_DENOISE=strong|overload,
# TIMBRE_DEMO_CLIPS=1 (soundboard có clip giả), TIMBRE_DEMO_REC=recording|done (thu thử)
# Cần quyền "Screen Recording" cho Terminal. Chỉ tắt đúng tiến trình do script mở.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${TIMBRE_BIN:-$ROOT/target/debug/timbre}"
OUT="$ROOT/docs/screenshots"
WAIT="${SHOOT_WAIT:-4}"

shoot_one() {
    local out="$1"
    shift
    env TIMBRE_DEMO=1 "$@" "$BIN" >/dev/null 2>&1 &
    local pid=$!
    # Dọn đúng pid này kể cả khi lỗi giữa chừng.
    trap 'kill "$pid" 2>/dev/null || true' RETURN
    sleep "$WAIT"
    local wid
    wid="$(swift "$ROOT/scripts/window_id.swift" "$pid")"
    mkdir -p "$(dirname "$out")"
    screencapture -x -o -l "$wid" "$out"
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    trap - RETURN
    echo "ok: $out"
}

case "${1:-}" in
one)
    out="$2"
    shift 2
    shoot_one "$out" "$@"
    ;;
all)
    for tab in voice mic devices settings; do
        shoot_one "$OUT/light-$tab.png" TIMBRE_LANG=vi TIMBRE_THEME=light TIMBRE_TAB="$tab"
    done
    for tab in voice mic settings; do
        shoot_one "$OUT/en-$tab.png" TIMBRE_LANG=en TIMBRE_THEME=dark TIMBRE_TAB="$tab"
    done
    shoot_one "$OUT/update-banner.png" TIMBRE_LANG=vi TIMBRE_THEME=dark TIMBRE_TAB=settings TIMBRE_DEMO_UPDATE=1
    shoot_one "$OUT/update-card.png" TIMBRE_LANG=en TIMBRE_THEME=light TIMBRE_TAB=settings TIMBRE_DEMO_SCROLL=bottom
    ;;
*)
    sed -n 2,12p "$0"
    exit 2
    ;;
esac
