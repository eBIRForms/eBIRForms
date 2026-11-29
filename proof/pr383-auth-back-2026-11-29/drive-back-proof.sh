#!/usr/bin/env bash
# Drive the PR #381/383 Android system-Back proof through gpui-agent-cli semantic actions.
# Args: LABEL DEVPORT TOKENFILE EMAIL
set -u
label="$1" devport="$2" tokenfile="$3" email="$4"
root="$(cd "$(dirname "$0")" && pwd)"
adb="$(cat "$root/run/adb")" serial="$(cat "$root/run/serial")" host=com.longbridge.nsh.host
dir=files/nsh/dev.goldcoders.bir
export GPUI_AGENT_TOKEN="$(cat "$tokenfile")"
addr=127.0.0.1:17421
log="$root/logs/drive-$label.log" results="$root/results-$label.tsv"
: > "$log"; : > "$results"

ga() { local cmd="$1"; shift; gpui-agent "$cmd" --addr "$addr" --reply-timeout-ms 10000 "$@"; }
run_ga() { echo "+ gpui-agent $*" >> "$log"; ga "$@" >> "$log" 2>&1; }
running() { [ -n "$("$adb" -s "$serial" shell pidof "$host" 2>/dev/null | tr -d '\r' | tr -d ' ')" ]; }
visible() { ga wait-until --id "$1" --timeout-ms 1200 >/dev/null 2>&1; }
shot() { "$adb" -s "$serial" exec-out screencap -p > "$root/shots/$label-$1.png" 2>/dev/null; }
snap() { ga snapshot > "$root/run/$label-$1.snapshot.json" 2>/dev/null || true; }
result() { printf '%s\t%s\n' "$1" "$2" | tee -a "$results" >> "$log"; }

write_tokens() {
  printf %s "$GPUI_AGENT_TOKEN" | "$adb" -s "$serial" shell -T "run-as $host sh -c 'umask 077 && mkdir -p $dir && cat > $dir/agent-token.new && mv $dir/agent-token.new $dir/agent-token'" >/dev/null 2>&1 || true
  printf %s "$GPUI_AGENT_TOKEN" | "$adb" -s "$serial" shell -T "run-as $host sh -c 'umask 077 && cat > files/gpui-agent-token.new && mv files/gpui-agent-token.new files/gpui-agent-token'" >/dev/null 2>&1 || true
}
relaunch() {
  write_tokens
  "$adb" -s "$serial" shell am start -S -n "$host/com.longbridge.nsh.DevActivity" --es url "ws://127.0.0.1:$devport/ws" --es GPUI_AGENT 1 --es GPUI_AGENT_ADDR "$addr" >/dev/null 2>&1 || true
  run_ga wait --timeout-ms 30000
}
start_rec() {
  rm -f "/tmp/$label-$1.mp4"
  "$adb" -s "$serial" shell "rm -f /sdcard/$label-$1.mp4; screenrecord --time-limit 30 /sdcard/$label-$1.mp4" >/dev/null 2>&1 &
  echo $! > "/tmp/$label-$1.recpid"
  sleep 1
}
stop_rec() {
  rp=$(cat "/tmp/$label-$1.recpid" 2>/dev/null || echo)
  sp=$("$adb" -s "$serial" shell pidof screenrecord 2>/dev/null | tr -d '\r' | awk '{print $1}')
  [ -n "$sp" ] && "$adb" -s "$serial" shell kill -2 "$sp" >/dev/null 2>&1 || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$rp" 2>/dev/null || break; sleep 0.4; done
  kill "$rp" 2>/dev/null || true; wait "$rp" 2>/dev/null || true
  "$adb" -s "$serial" pull "/sdcard/$label-$1.mp4" "$root/video/$label-$1.mp4" >/dev/null 2>&1 || true
  "$adb" -s "$serial" shell rm -f "/sdcard/$label-$1.mp4" >/dev/null 2>&1 || true
}
observed_state() {
  if ! running; then echo exited; return; fi
  for id in gate-start gate-email-page gate-code-page setup-card setup-pin-card setup-key-card; do
    if visible "$id"; then echo "$id"; return; fi
  done
  echo other-or-unchanged
}
back_case() {
  name="$1"
  shot "$name-before"; snap "$name-before"
  start_rec "$name"
  ga system back >> "$log" 2>&1 || echo "system back command returned nonzero" >> "$log"
  sleep 2
  stop_rec "$name"
  shot "$name-after"; snap "$name-after"
  result "$name" "$(observed_state)"
}
latest_code() {
  grep "sign-in code for $email:" "$root/logs/mock-account.log" 2>/dev/null | tail -1 | sed -E 's/.*: ([0-9]+)$/\1/'
}
open_email_page() {
  if visible gate-email-page; then return 0; fi
  if visible gate-start; then run_ga press gate-start-continue; fi
  ga wait-until --id gate-email-page --timeout-ms 8000 >/dev/null 2>&1
}
start_signin() {
  open_email_page || return 1
  printf %s "$email" | ga set-value --stdin gate-email >> "$log" 2>&1 || true
  run_ga press gate-continue
  ga wait-until --id gate-code-page --timeout-ms 15000 >> "$log" 2>&1
}
complete_signin() {
  if visible setup-card; then return 0; fi
  if ! visible gate-code-page; then start_signin || return 1; fi
  code="$(latest_code)"
  echo "latest code observed in mock log: ${code:+yes}" >> "$log"
  [ -n "$code" ] || return 1
  printf %s "$code" | ga type --stdin gate-code-boxes >> "$log" 2>&1 || return 1
  ga wait-until --id setup-card --timeout-ms 25000 >> "$log" 2>&1
}
ensure_running_gate() {
  if ! running; then relaunch; fi
  if ! visible gate-start && ! visible gate-email-page && ! visible gate-code-page && ! visible setup-card && ! visible setup-pin-card && ! visible setup-key-card; then
    sleep 2
  fi
}
ensure_choice() {
  ensure_running_gate
  if visible setup-card; then return 0; fi
  if visible setup-key-card; then ga system back >/dev/null 2>&1 || true; sleep 1; fi
  if visible setup-pin-card; then run_ga press setup-back >/dev/null 2>&1 || true; sleep 1; fi
  if visible setup-card; then return 0; fi
  complete_signin
}
key_node() {
  python3 - "$1" <<'PY'
import json,sys
try: data=json.load(open(sys.argv[1]))
except Exception: sys.exit(0)
def find(x):
    if isinstance(x,dict):
        if x.get('id')=='setup-key' or x.get('testID')=='setup-key':
            print(json.dumps(x,sort_keys=True)); return True
        return any(find(v) for v in x.values())
    if isinstance(x,list): return any(find(v) for v in x)
    return False
find(data)
PY
}

ensure_running_gate
run_ga wait --timeout-ms 45000 || { result launch no-agent; exit 1; }
shot initial; snap initial

# Reach the sign-in email page and test Back there (case a as written).
open_email_page || { result a-email-page-back unreachable; exit 1; }
shot email-page; snap email-page
back_case a-email-page-back

# If that press did not leave the app it should reveal the flow's first page; capture it and return to email.
if running && visible gate-start; then result a-extra-first-page-after-email-back gate-start; fi
if ! running; then relaunch; fi
open_email_page || { result email-return unreachable; exit 1; }

# Start the loopback mock sign-in and test code-page Back (case b).
printf %s "$email" | ga set-value --stdin gate-email >> "$log" 2>&1 || true
run_ga press gate-continue
if ! ga wait-until --id gate-code-page --timeout-ms 18000 >> "$log" 2>&1; then
  result b-code-page-back blocked-no-code-page
  result signin blocked-no-code-page
  exit 2
fi
shot code-page; snap code-page
back_case b-code-page-back

# Complete sign-in, then run the three first-run setup cases.
if running; then complete_signin || { result signin incomplete; exit 3; }
else result signin app-exited-before-signin; exit 3; fi
shot setup-choice; snap setup-choice

run_ga press setup-helpdesk
ga wait-until --id setup-pin-card --timeout-ms 8000 >> "$log" 2>&1 || { result c-pin-page-back unreachable; exit 4; }
back_case c-pin-page-back

ensure_choice || { result setup-choice-recovery failed; exit 5; }
run_ga press setup-helpdesk
ga wait-until --id setup-pin-card --timeout-ms 8000 >> "$log" 2>&1 || { result d-recovery-key-back no-pin; exit 4; }
printf 1234 | ga type --stdin setup-admin-pin >> "$log" 2>&1 || true
run_ga press setup-pin-submit
if ga wait-until --id setup-key-card --timeout-ms 8000 >> "$log" 2>&1; then
  snap key-first
  key_node "$root/run/$label-key-first.snapshot.json" > "$root/run/$label-key-first.node" || true
  back_case d-recovery-key-back
  if running && visible setup-pin-card; then
    printf 5678 | ga set-value --stdin setup-admin-pin >> "$log" 2>&1 || true
    run_ga press setup-pin-submit
    ga wait-until --id setup-key-card --timeout-ms 8000 >> "$log" 2>&1 || true
    snap key-second
    key_node "$root/run/$label-key-second.snapshot.json" > "$root/run/$label-key-second.node" || true
    if cmp -s "$root/run/$label-key-first.node" "$root/run/$label-key-second.node" && [ -s "$root/run/$label-key-first.node" ]; then
      result d-corrected-pin-same-key yes
    else
      result d-corrected-pin-same-key no-or-unreadable
    fi
  else
    result d-corrected-pin-same-key not-on-pin-after-back
  fi
else
  result d-recovery-key-back key-unreachable
fi

ensure_choice || { result e-choice-page-back choice-unreachable; exit 6; }
back_case e-choice-page-back

result driver finished
