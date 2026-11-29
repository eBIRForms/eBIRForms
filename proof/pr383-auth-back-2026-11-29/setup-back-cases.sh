#!/usr/bin/env bash
# Capture the three first-run setup system-Back cases after sign-in is at the setup choice.
# Args: LABEL DEVPORT TOKENFILE DBNAME
set -u
label="$1" devport="$2" tokenfile="$3" dbname="$4"
root="$(cd "$(dirname "$0")" && pwd)"; adb="$(cat "$root/run/adb")" serial="$(cat "$root/run/serial")" host=com.longbridge.nsh.host
export GPUI_AGENT_TOKEN="$(cat "$tokenfile")"; addr=127.0.0.1:17421
log="$root/logs/setup-cases-$label.log"; : >"$log"
ga(){ local c="$1"; shift; gpui-agent "$c" --addr "$addr" --reply-timeout-ms 10000 "$@"; }
tunnels(){ $adb -s $serial reverse tcp:$devport tcp:$devport >/dev/null 2>&1; $adb -s $serial reverse tcp:3008 tcp:3008 >/dev/null 2>&1; $adb -s $serial forward tcp:17421 tcp:17421 >/dev/null 2>&1; $adb -s $serial forward tcp:17422 tcp:17422 >/dev/null 2>&1; }
write_tokens(){
  printf %s "$GPUI_AGENT_TOKEN" | $adb -s $serial shell -T "run-as $host sh -c 'umask 077 && mkdir -p files/nsh/dev.goldcoders.bir && cat > files/nsh/dev.goldcoders.bir/agent-token.new && mv files/nsh/dev.goldcoders.bir/agent-token.new files/nsh/dev.goldcoders.bir/agent-token'" >/dev/null 2>&1
  printf %s "$GPUI_AGENT_TOKEN" | $adb -s $serial shell -T "run-as $host sh -c 'umask 077 && cat > files/gpui-agent-token.new && mv files/gpui-agent-token.new files/gpui-agent-token'" >/dev/null 2>&1
}
relaunch(){ write_tokens; $adb -s $serial shell am start -S -n "$host/com.longbridge.nsh.DevActivity" --es url "ws://127.0.0.1:$devport/ws" --es GPUI_AGENT 1 --es GPUI_AGENT_ADDR "$addr" >/dev/null 2>&1; sleep 3; tunnels; ga wait --timeout-ms 25000 >>"$log" 2>&1; }
textbox_under(){
  gpui-agent snapshot --addr "$addr" 2>/dev/null | python3 -c 'import sys,json
x=json.load(sys.stdin); want=sys.argv[1]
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
reset_scratch(){
  $adb -s $serial shell am force-stop "$host" >/dev/null 2>&1
  $adb -s $serial shell -T "run-as $host sh -c 'rm -f files/nsh/dev.goldcoders.bir/test-data/$dbname*'" >/dev/null 2>&1
  relaunch
}
enter_pin(){
  local node=$(textbox_under setup-admin-pin)
  [ -n "$node" ] || return 1
  for d in 1 2 3 4; do ga key "$node" "$d" >>"$log" 2>&1; sleep .12; done
}
key_node(){
  python3 - "$1" "$2" <<'PY'
import json,sys
try:x=json.load(open(sys.argv[1]))
except Exception:raise SystemExit(1)
def find(y):
 if isinstance(y,dict):
  if y.get('id')=='setup-key':open(sys.argv[2],'w').write(json.dumps(y,sort_keys=True));return True
  return any(find(v) for v in y.values())
 if isinstance(y,list):return any(find(v) for v in y)
 return False
raise SystemExit(0 if find(x) else 1)
PY
}
tunnels; ga wait --timeout-ms 30000 >>"$log" 2>&1 || exit 1
ga wait-until --id setup-card --timeout-ms 20000 >>"$log" 2>&1 || exit 1
# c: PIN page Back.
ga press setup-helpdesk >>"$log" 2>&1 || exit 2
ga wait-until --id setup-pin-card --timeout-ms 8000 >>"$log" 2>&1 || exit 2
ga system keyboard-hide >/dev/null 2>&1 || true
"$root/capture-back.sh" "$label" c-pin-page-back "$devport" "$tokenfile" >>"$log" 2>&1
# Return to the setup choice if needed.
tunnels
if ! timeout 3 ga wait-until --id setup-card --timeout-ms 900 >/dev/null 2>&1; then relaunch; ga wait-until --id setup-card --timeout-ms 20000 >>"$log" 2>&1 || exit 3; fi
# d: reach recovery key, capture Back, and when still on PIN test corrected PIN/same key.
ga press setup-helpdesk >>"$log" 2>&1 || exit 3
ga wait-until --id setup-pin-card --timeout-ms 8000 >>"$log" 2>&1 || exit 3
enter_pin || exit 3
ga press setup-pin-submit >>"$log" 2>&1 || true
ga wait-until --id setup-key-card --timeout-ms 10000 >>"$log" 2>&1 || exit 3
gpui-agent snapshot --addr "$addr" > "$root/run/$label-key-first.snapshot.json" 2>/dev/null || true
key_node "$root/run/$label-key-first.snapshot.json" "$root/run/$label-key-first.node" || true
ga system keyboard-hide >/dev/null 2>&1 || true
"$root/capture-back.sh" "$label" d-recovery-key-back "$devport" "$tokenfile" >>"$log" 2>&1
if timeout 3 ga wait-until --id setup-pin-card --timeout-ms 900 >/dev/null 2>&1; then
  node=$(textbox_under setup-admin-pin)
  for k in Backspace Backspace Backspace Backspace 5 6 7 8; do ga key "$node" "$k" >>"$log" 2>&1; sleep .1; done
  ga press setup-pin-submit >>"$log" 2>&1 || true
  ga wait-until --id setup-key-card --timeout-ms 8000 >>"$log" 2>&1 || true
  gpui-agent snapshot --addr "$addr" > "$root/run/$label-key-second.snapshot.json" 2>/dev/null || true
  key_node "$root/run/$label-key-second.snapshot.json" "$root/run/$label-key-second.node" || true
  if cmp -s "$root/run/$label-key-first.node" "$root/run/$label-key-second.node" && [ -s "$root/run/$label-key-first.node" ]; then echo 'd-corrected-pin-same-key	yes' | tee -a "$root/results-$label.tsv"; else echo 'd-corrected-pin-same-key	no-or-unreadable' | tee -a "$root/results-$label.tsv"; fi
else
  echo 'd-corrected-pin-same-key	not-applicable-left-app' | tee -a "$root/results-$label.tsv"
fi
# e: a fresh setup choice, then Back. The loopback cloud session may persist; only first-run setup scratch state is reset.
reset_scratch
if ! timeout 5 ga wait-until --id setup-card --timeout-ms 3000 >/dev/null 2>&1; then
  echo 'e-choice-page-back	choice-unreachable-after-reset' | tee -a "$root/results-$label.tsv"; exit 4
fi
"$root/capture-back.sh" "$label" e-choice-page-back "$devport" "$tokenfile" >>"$log" 2>&1
echo complete
