#!/usr/bin/env bash
# Shared helpers for the PR #674 Android proof. No machine-specific absolute paths belong here.
PROOF_ROOT="${PROOF_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
ADB="${ADB:-$HOME/Android/Sdk/platform-tools/adb}"
SERIAL="${SERIAL:-emulator-5554}"
HOST=com.longbridge.nsh.host
ADDR="${GPUI_AGENT_REMOTE:-127.0.0.1:17421}"
DEVPORT="${DEVPORT:-8861}"
TOKENFILE="${TOKENFILE:-$PROOF_ROOT/run/token-pr674}"
if [ -f "$TOKENFILE" ]; then export GPUI_AGENT_TOKEN="$(cat "$TOKENFILE")"; fi
mkdir -p "$PROOF_ROOT/shots" "$PROOF_ROOT/video" "$PROOF_ROOT/run" "$PROOF_ROOT/logs"

ga(){
  local cmd="$1"; shift
  gpui-agent "$cmd" --addr "$ADDR" --reply-timeout-ms 10000 "$@"
}

tunnels(){
  "$ADB" -s "$SERIAL" reverse "tcp:$DEVPORT" "tcp:$DEVPORT" >/dev/null 2>&1 || true
  "$ADB" -s "$SERIAL" reverse tcp:3008 tcp:3008 >/dev/null 2>&1 || true
  "$ADB" -s "$SERIAL" forward tcp:17421 tcp:17421 >/dev/null 2>&1 || true
  "$ADB" -s "$SERIAL" forward tcp:17422 tcp:17422 >/dev/null 2>&1 || true
}

shot(){
  "$ADB" -s "$SERIAL" exec-out screencap -p > "$PROOF_ROOT/shots/$1.png" 2>/dev/null
}

snap(){
  gpui-agent snapshot --addr "$ADDR" > "$PROOF_ROOT/run/$1.snapshot.json" 2>/dev/null || true
}

record_start(){
  local name="$1"
  record_stop "$name" >/dev/null 2>&1 || true
  "$ADB" -s "$SERIAL" shell "rm -f /sdcard/$name.mp4; screenrecord --time-limit 180 /sdcard/$name.mp4" >/dev/null 2>&1 &
  echo $! > "$PROOF_ROOT/run/$name.record.pid"
  sleep 1
}

record_stop(){
  local name="$1" sp
  sp=$("$ADB" -s "$SERIAL" shell pidof screenrecord 2>/dev/null | tr -d '\r' | awk '{print $1}')
  [ -n "$sp" ] && "$ADB" -s "$SERIAL" shell kill -2 "$sp" >/dev/null 2>&1 || true
  sleep 1
  if [ -f "$PROOF_ROOT/run/$name.record.pid" ]; then
    kill "$(cat "$PROOF_ROOT/run/$name.record.pid")" 2>/dev/null || true
    wait "$(cat "$PROOF_ROOT/run/$name.record.pid")" 2>/dev/null || true
    rm -f "$PROOF_ROOT/run/$name.record.pid"
  fi
  "$ADB" -s "$SERIAL" pull "/sdcard/$name.mp4" "$PROOF_ROOT/video/$name.mp4" >/dev/null 2>&1 || true
  "$ADB" -s "$SERIAL" shell rm -f "/sdcard/$name.mp4" >/dev/null 2>&1 || true
}

textbox_under(){
  gpui-agent snapshot --addr "$ADDR" 2>/dev/null | python3 -c 'import sys,json
x=json.load(sys.stdin)
want=sys.argv[1]
def deep(z):
    if isinstance(z,dict):
        if z.get("role")=="textbox": return z.get("id")
        for v in z.values():
            r=deep(v)
            if r:return r
    if isinstance(z,list):
        for v in z:
            r=deep(v)
            if r:return r
def find(y):
    if isinstance(y,dict):
        if y.get("id")==want:return deep(y)
        for v in y.values():
            r=find(v)
            if r:return r
    if isinstance(y,list):
        for v in y:
            r=find(v)
            if r:return r
print(find(x) or "")' "$1"
}

node_json(){
  python3 - "$1" "$2" <<'PY'
import json,sys
try:x=json.load(open(sys.argv[1]))
except Exception:raise SystemExit(1)
want=sys.argv[2]
def find(y):
 if isinstance(y,dict):
  if y.get('id')==want:
   print(json.dumps(y,sort_keys=True)); return True
  return any(find(v) for v in y.values())
 if isinstance(y,list):return any(find(v) for v in y)
 return False
raise SystemExit(0 if find(x) else 1)
PY
}

write_tokens(){
  printf %s "$GPUI_AGENT_TOKEN" | "$ADB" -s "$SERIAL" shell -T "run-as $HOST sh -c 'umask 077 && mkdir -p files/nsh/dev.goldcoders.bir && cat > files/nsh/dev.goldcoders.bir/agent-token.new && mv files/nsh/dev.goldcoders.bir/agent-token.new files/nsh/dev.goldcoders.bir/agent-token'" >/dev/null 2>&1
  printf %s "$GPUI_AGENT_TOKEN" | "$ADB" -s "$SERIAL" shell -T "run-as $HOST sh -c 'umask 077 && cat > files/gpui-agent-token.new && mv files/gpui-agent-token.new files/gpui-agent-token'" >/dev/null 2>&1
}

relaunch(){
  write_tokens
  "$ADB" -s "$SERIAL" shell am start -S -n "$HOST/com.longbridge.nsh.DevActivity" --es url "ws://127.0.0.1:$DEVPORT/ws" --es GPUI_AGENT 1 --es GPUI_AGENT_ADDR "$ADDR" >/dev/null 2>&1
  sleep 3
  tunnels
  ga wait --timeout-ms 25000 >/dev/null 2>&1
}
