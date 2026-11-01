#!/usr/bin/env bash
# Live-test harness for zeshij: zellij runs inside a dedicated tmux server, with its own
# sockets, cache (permissions, resurrection data), config, logs and zoxide database, so tests
# never see or touch the user's real sessions, config or zoxide entries.
#
#   scripts/zt.sh fixtures                        create test dirs, git repo, zeshij.toml, zoxide db
#   scripts/zt.sh start <session> [cols] [rows]   start zellij <session> in tmux (zeshij on Alt s)
#   scripts/zt.sh attach <session> [cols] [rows]  same, attaching an existing or exited session
#   scripts/zt.sh screen                          print the visible screen
#   scripts/zt.sh keys <tmux-keys>...             send keys (tmux send-keys syntax)
#   scripts/zt.sh wait <regex> [timeout_s]        wait until the screen matches <regex>
#   scripts/zt.sh grant [timeout_s]               accept the permission prompt if it shows up
#   scripts/zt.sh pipe <session> <payload>        zellij pipe --plugin zeshij, stdin from /dev/null
#   scripts/zt.sh cli <args>...                   the zeshij binary outside Zellij, in tmux session c
#                                                 (cwd $ZT_CWD, default $ZT/work); raw terminal bytes
#                                                 in $ZT/cli.raw, then a line ZT-CLI-RC=<exit code>
#   scripts/zt.sh zj <zellij-args>...             run the zellij CLI in the test environment
#   scripts/zt.sh log [lines]                     tail the zellij log (plugin stderr)
#   scripts/zt.sh stop <session>...               kill and delete sessions, stop tmux
#
# Environment: ZT (base dir), ZT_TMUX (tmux socket name), ZT_WASM (plugin file), ZT_CLI (binary,
# default target/debug/zeshij, built first), ZT_TARGET (tmux session of screen, keys, wait and
# grant: h, where start runs zellij, or c, where cli runs).
set -euo pipefail

# Short base path on purpose: unix socket paths are limited to 108 bytes.
ZT="${ZT:-$HOME/.claude/tmp/zt}"
export ZELLIJ_SOCKET_DIR="$ZT/sock" XDG_CACHE_HOME="$ZT/cache" ZELLIJ_CONFIG_DIR="$ZT/config" \
  TMPDIR="$ZT/tmp" _ZO_DATA_DIR="$ZT/zoxide"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ZT_WASM="${ZT_WASM:-$ROOT/target/wasm32-wasip1/release/zeshij.wasm}"
TM=(tmux -L "${ZT_TMUX:-zeshij-test}")
T="${ZT_TARGET:-h}"
ISOLATED=(-e "ZELLIJ_SOCKET_DIR=$ZELLIJ_SOCKET_DIR" -e "XDG_CACHE_HOME=$XDG_CACHE_HOME"
  -e "ZELLIJ_CONFIG_DIR=$ZELLIJ_CONFIG_DIR" -e "TMPDIR=$TMPDIR" -e "_ZO_DATA_DIR=$_ZO_DATA_DIR")
LOG="$TMPDIR/zellij-$(id -u)/zellij-log/zellij.log"
FIX="$ZT/fixtures"

write_config() {
  # Without layout_dir Zellij also reads the user's ~/.config/zellij/layouts.
  mkdir -p "$ZELLIJ_CONFIG_DIR/layouts"
  cat >"$ZELLIJ_CONFIG_DIR/layouts/zt-lay.kdl" <<'KDL'
layout {
    tab name="lay-one" {
        pane command="sh" {
            args "-c" "echo ZT-LAYOUT-OK; pwd; exec sleep 100000"
        }
    }
    tab name="lay-two" {
        pane
    }
}
KDL
  cat >"$ZELLIJ_CONFIG_DIR/config.kdl" <<KDL
show_startup_tips false
show_release_notes false
layout_dir "$ZELLIJ_CONFIG_DIR/layouts"
// Default 60 s (background_jobs.rs): short-lived test sessions would never become EXITED.
serialization_interval 1
plugins {
    zeshij location="file:$ZT_WASM" {
        config "$FIX/zeshij.toml"
    }
}
keybinds {
    // As in the user's config: ctrl+n reaches zeshij (new session), not the resize mode.
    unbind "Ctrl n"
    shared_except "locked" {
        bind "Alt s" { LaunchOrFocusPlugin "zeshij" { floating true; move_to_focused_tab true; }; }
        bind "Alt b" { MessagePlugin "zeshij" { payload "last"; }; }
    }
}
KDL
}

cmd="${1:-}"
shift || true
case "$cmd" in
fixtures)
  mkdir -p "$FIX" "$_ZO_DATA_DIR" "$ZT/work/alpha/src" "$ZT/work/beta" "$ZT/work/gamma/sub" "$ZT/work/space dir"
  git -C "$ZT/work/alpha" init -q -b main 2>/dev/null || true
  cat >"$FIX/zeshij.toml" <<TOML
blacklist = ["^scratch$"]

[default_session]
preview_command = "ls -1 {}"

[[session]]
name = "zt-config"
path = "$ZT/work/beta"
startup_command = "echo ZT-STARTUP-OK"
windows = ["zt-git"]
alias = "zc"

[[session]]
name = "zt-auto"
path = "$ZT/work/gamma"
alias = "za"
alias_auto_connect = true

[[session]]
name = "zt-laysess"
path = "$ZT/work/alpha"
layout = "zt-lay"
startup_command = "echo ZT-NOT-USED"

[[session]]
name = "zt-badlay"
path = "$ZT/work/beta"
layout = "zt-nope"

[[session]]
name = "zt-builtin"
path = "$ZT/work/gamma"
layout = "compact"

# Never created: zeshij refuses layouts where Zellij would move the cwd (/data -> plugin folder).
[[session]]
name = "zt-dataproj"
path = "/data/zt-nope"
layout = "zt-lay"

[[window]]
name = "zt-git"
startup_script = "echo ZT-WINDOW-OK"

[[wildcard]]
pattern = "$ZT/work/gamma/**"
startup_command = "echo ZT-WILDCARD-OK"

# The floating pane is ~78 columns wide in a 160-column terminal (sesh minimum: 100).
[tui]
preview_min_width = 70
TOML
  for d in alpha alpha/src beta gamma/sub "space dir"; do zoxide add "$ZT/work/$d"; done
  echo "fixtures in $ZT"
  ;;
start | attach)
  mkdir -p "$ZELLIJ_SOCKET_DIR" "$XDG_CACHE_HOME" "$ZELLIJ_CONFIG_DIR" "$TMPDIR" "$_ZO_DATA_DIR"
  write_config
  if [ "$cmd" = start ]; then z=(zellij -s "$1"); else z=(zellij attach "$1"); fi
  "${TM[@]}" new-session -d -s h -x "${2:-160}" -y "${3:-45}" "${ISOLATED[@]}" "${z[@]}"
  ;;
cli)
  mkdir -p "$ZELLIJ_SOCKET_DIR" "$XDG_CACHE_HOME" "$ZELLIJ_CONFIG_DIR" "$TMPDIR" "$_ZO_DATA_DIR"
  write_config
  cwd="${ZT_CWD:-$ZT/work}"
  # tmux starts a missing directory's pane in $HOME: mkdir and connect . would act there.
  [ -d "$cwd" ] || { echo "zt.sh cli: no directory $cwd (run: scripts/zt.sh fixtures)" >&2; exit 1; }
  [ -n "${ZT_CLI:-}" ] || cargo build -q -p zeshij-cli --manifest-path "$ROOT/Cargo.toml"
  # Killing the server's last session makes tmux exit while the next new-session connects.
  "${TM[@]}" has-session -t keep 2>/dev/null || "${TM[@]}" new-session -d -s keep sleep 100000
  "${TM[@]}" kill-session -t c 2>/dev/null || true
  : >"$ZT/cli.raw"
  # An idle pane first, so pipe-pane records the binary's very first byte.
  "${TM[@]}" new-session -d -s c -x "${ZT_COLS:-160}" -y "${ZT_ROWS:-45}" -c "$cwd" \
    "${ISOLATED[@]}" sleep 100000
  "${TM[@]}" pipe-pane -o -t c "cat >>'$ZT/cli.raw'"
  # Outside Zellij: whatever started the tmux server, no ZELLIJ* variable reaches the binary.
  "${TM[@]}" respawn-pane -k -t c -c "$cwd" env -u ZELLIJ -u ZELLIJ_SESSION_NAME -u ZELLIJ_PANE_ID \
    sh -c '"$0" "$@"; echo "ZT-CLI-RC=$?"; exec sleep 100000' "${ZT_CLI:-$ROOT/target/debug/zeshij}" "$@"
  ;;
screen) "${TM[@]}" capture-pane -p -t "$T" ;;
keys) "${TM[@]}" send-keys -t "$T" "$@" ;;
wait)
  end=$((SECONDS + ${2:-10}))
  until "${TM[@]}" capture-pane -p -t "$T" | grep -qE -- "$1"; do
    if ((SECONDS >= end)); then
      echo "TIMEOUT waiting for: $1" >&2
      "${TM[@]}" capture-pane -p -t "$T" >&2
      exit 1
    fi
    sleep 0.2
  done
  ;;
grant)
  end=$((SECONDS + ${1:-3}))
  while ((SECONDS < end)); do
    if "${TM[@]}" capture-pane -p -t "$T" | grep -qiE 'allow\?|\(y/n\)'; then
      "${TM[@]}" send-keys -t "$T" y
      echo "granted"
      exit 0
    fi
    sleep 0.2
  done
  echo "no permission prompt"
  ;;
pipe) timeout 10 zellij -s "$1" pipe --plugin zeshij -- "$2" </dev/null ;;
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
  echo "usage: scripts/zt.sh fixtures|start|attach|cli|screen|keys|wait|grant|pipe|zj|log|stop" >&2
  exit 2
  ;;
esac
