#!/usr/bin/env bash
# Live-test harness for zesh: zellij runs inside a dedicated tmux server, with its own
# sockets, cache (permissions, resurrection data), config and logs, so tests never see or
# touch the user's real sessions.
#
#   scripts/zt.sh start <session> [cols] [rows]   start zellij <session> in tmux
#   scripts/zt.sh screen                          print the visible screen
#   scripts/zt.sh keys <tmux-keys>...             send keys (tmux send-keys syntax)
#   scripts/zt.sh wait <regex> [timeout_s]        wait until the screen matches <regex>
#   scripts/zt.sh zj <zellij-args>...             run the zellij CLI in the test environment
#   scripts/zt.sh log [lines]                     tail the zellij log (plugin stderr)
#   scripts/zt.sh stop <session>...               kill and delete sessions, stop tmux
set -euo pipefail

# Short base path on purpose: unix socket paths are limited to 108 bytes.
ZT="${ZT:-$HOME/.claude/tmp/zt}"
export ZELLIJ_SOCKET_DIR="$ZT/sock" XDG_CACHE_HOME="$ZT/cache" ZELLIJ_CONFIG_DIR="$ZT/config" TMPDIR="$ZT/tmp"
TM=(tmux -L zesh-test)
LOG="$TMPDIR/zellij-$(id -u)/zellij-log/zellij.log"

cmd="${1:-}"
shift || true
case "$cmd" in
start)
  mkdir -p "$ZELLIJ_SOCKET_DIR" "$XDG_CACHE_HOME" "$ZELLIJ_CONFIG_DIR" "$TMPDIR"
  [[ -f "$ZELLIJ_CONFIG_DIR/config.kdl" ]] ||
    printf '%s\n' 'show_startup_tips false' 'show_release_notes false' >"$ZELLIJ_CONFIG_DIR/config.kdl"
  "${TM[@]}" new-session -d -s h -x "${2:-160}" -y "${3:-45}" \
    -e "ZELLIJ_SOCKET_DIR=$ZELLIJ_SOCKET_DIR" -e "XDG_CACHE_HOME=$XDG_CACHE_HOME" \
    -e "ZELLIJ_CONFIG_DIR=$ZELLIJ_CONFIG_DIR" -e "TMPDIR=$TMPDIR" \
    zellij -s "$1"
  ;;
screen) "${TM[@]}" capture-pane -p -t h ;;
keys) "${TM[@]}" send-keys -t h "$@" ;;
wait)
  end=$((SECONDS + ${2:-10}))
  until "${TM[@]}" capture-pane -p -t h | grep -qE -- "$1"; do
    if ((SECONDS >= end)); then
      echo "TIMEOUT waiting for: $1" >&2
      "${TM[@]}" capture-pane -p -t h >&2
      exit 1
    fi
    sleep 0.2
  done
  ;;
zj) zellij "$@" ;;
log) tail -n "${1:-40}" "$LOG" ;;
stop)
  for s in "$@"; do
    zellij kill-session "$s" >/dev/null 2>&1 || true
    zellij delete-session "$s" >/dev/null 2>&1 || true
  done
  "${TM[@]}" kill-server >/dev/null 2>&1 || true
  ;;
*)
  echo "usage: scripts/zt.sh start|screen|keys|wait|zj|log|stop" >&2
  exit 2
  ;;
esac
