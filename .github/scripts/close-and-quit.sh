#!/usr/bin/env bash
# Each command given launches the application as a person would, under the X server and the
# session bus the caller opened: its window opens, its close button hides it and leaves the process
# running (« Close to tray » is on by default, tray icon or not), `--action quit` from a second
# launch ends it with 0, and its terminal shows nothing but its log's `INFO` and `WARN` lines (a
# release writes its log there from `info`, D35) and Xvfb's own pair about DRI3. The window is
# found by the application's name (`scripts/names.mjs`).
set -euo pipefail
name=$(node scripts/names.mjs display-name)

openbox > /dev/null 2>&1 &

# Waits for `condition` (a command) for 60 s at most.
until_true() {
  for _ in $(seq 1 120); do
    if eval "$1"; then return 0; fi
    sleep 0.5
  done
  echo "::error::$2"
  return 1
}

for launch in "$@"; do
  profile=$(mktemp -d)
  terminal=$(mktemp)
  echo "== $launch"
  $launch --profile "$profile" > /dev/null 2> "$terminal" &
  pid=$!
  until_true "wmctrl -l 2> /dev/null | grep -qF '$name'" "$launch opened no window"
  wmctrl -c "$name"
  until_true "! wmctrl -l 2> /dev/null | grep -qF '$name'" "$launch kept its window after the close button"
  if ! kill -0 "$pid" 2> /dev/null; then
    echo "::error::$launch ended at the close button"
    exit 1
  fi
  $launch --profile "$profile" --action quit
  until_true "! kill -0 $pid 2> /dev/null" "$launch did not quit"
  wait "$pid" || { echo "::error::$launch quit with $?"; exit 1; }
  faults=$(grep -v -E '^libEGL warning: .*DRI3|^[0-9-]+ [0-9:.]+ (INFO|WARN) +\[' "$terminal" || true)
  if [ -n "$faults" ]; then
    echo "::error::$launch wrote an error, or a line that is not its log, in the terminal"
    cat "$terminal"
    exit 1
  fi
  echo "opened, hidden by its close button, quit with 0, no fault in the terminal"
done
