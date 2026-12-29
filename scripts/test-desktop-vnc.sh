#!/usr/bin/env bash
# Run only on an isolated Linux runner. Never use an existing desktop.
set -euo pipefail
root=$(mktemp -d)
export DISPLAY=:93
export ANYTERM_TEST_VNC_PORT=5993
unset ANYTERM_TEST_VNC_PASSWORD ANYTERM_TEST_VNC_CERT
server=''
monitor=''
config_pid=''
input_pid=''
cleanup() {
  if [[ -n "$input_pid" ]]; then kill "$input_pid" 2>/dev/null || true; fi
  if [[ -n "$config_pid" ]]; then kill "$config_pid" 2>/dev/null || true; fi
  if [[ -n "$monitor" ]]; then kill "$monitor" 2>/dev/null || true; fi
  if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; fi
  wait || true
  if [[ -e "$root/input" ]]; then unlink "$root/input"; fi
  rmdir "$root"
}
trap cleanup EXIT
if [[ -e /tmp/.X93-lock || -S /tmp/.X11-unix/X93 ]]; then
  echo "Display $DISPLAY is in use" >&2
  exit 1
fi
Xtigervnc "$DISPLAY" -geometry 1280x800 -SecurityTypes None -localhost yes \
  -rfbport "$ANYTERM_TEST_VNC_PORT" -nolisten tcp -ac -noreset &
server=$!
for _ in {1..100}; do
  kill -0 "$server"
  if xrandr --current >/dev/null 2>&1; then break; fi
  sleep 0.1
done
kill -0 "$server"
xrandr --current >/dev/null
xsetroot -solid '#324767'
tigervncconfig -nowin &
config_pid=$!
xterm -geometry 80x20+10+10 -T AnyTermTestInput -e sh -c \
  'read -r value && printf "%s" "$value" >"$1"' sh "$root/input" &
input_pid=$!
# xterm publishes its title before the window is mapped. X rejects focus until it is viewable.
timeout 10 xdotool search --sync --onlyvisible --name '^AnyTermTestInput$' windowfocus --sync

# Build before timing the interaction. The input collector accepts one line and exits.
run_test() {
  cargo test --manifest-path src-tauri/Cargo.toml --locked --lib "desktop::tests::$1" -- --exact --ignored
}
run_test real_tigervnc
(
  for _ in $(seq 1 $(( (30 + ${ANYTERM_TEST_DESKTOP_SECONDS:-1}) * 10 ))); do
    if [[ -s "$root/input" ]]; then break; fi
    sleep 0.1
  done
  [[ "$(cat "$root/input")" == abc ]]
  position=$(xdotool getmouselocation --shell)
  grep -qx X=75 <<<"$position"
  grep -qx Y=75 <<<"$position"
  [[ "$(timeout 3 xclip -selection clipboard -o)" == from-client ]]
  printf from-server | xclip -selection clipboard -i >/dev/null 2>&1
  sleep 0.2
  xrandr -s 1024x768
) &
monitor=$!
run_test real_desktop_interaction
wait "$monitor"
monitor=''
