#!/usr/bin/env bash
# Sign in through the loopback mock with gpui-agent semantic actions; ends at first-run setup choice.
# Args: DEVPORT TOKENFILE EMAIL LABEL
set -u
devport="$1" tokenfile="$2" email="$3" label="$4"
root="$(cd "$(dirname "$0")" && pwd)"; adb="$(cat "$root/run/adb")" serial="$(cat "$root/run/serial")"
export GPUI_AGENT_TOKEN="$(cat "$tokenfile")"; addr=127.0.0.1:17421
log="$root/logs/signin-$label.log"; : > "$log"
ga(){ local c="$1"; shift; gpui-agent "$c" --addr "$addr" --reply-timeout-ms 10000 "$@"; }
tunnels(){ $adb -s $serial reverse tcp:$devport tcp:$devport >/dev/null 2>&1; $adb -s $serial reverse tcp:3008 tcp:3008 >/dev/null 2>&1; $adb -s $serial forward tcp:17421 tcp:17421 >/dev/null 2>&1; $adb -s $serial forward tcp:17422 tcp:17422 >/dev/null 2>&1; }
textbox_under(){
  gpui-agent snapshot --addr "$addr" 2>/dev/null | python3 -c 'import sys,json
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
tunnels
ga wait --timeout-ms 30000 >>"$log" 2>&1 || exit 1
if ! ga wait-until --id gate-email-page --timeout-ms 1000 >/dev/null 2>&1; then
  ga press gate-start-continue >>"$log" 2>&1 || exit 1
fi
ga wait-until --id gate-email-page --timeout-ms 8000 >>"$log" 2>&1 || exit 1
printf %s "$email" | ga set-value --stdin gate-email >>"$log" 2>&1
ga press gate-continue >>"$log" 2>&1 || exit 1
ga wait-until --id gate-code-page --timeout-ms 18000 >>"$log" 2>&1 || exit 1
sleep 1
code=$(grep "sign-in code for $email:" "$root/logs/mock-account.log" 2>/dev/null | tail -1 | sed -E 's/.*: ([0-9]+)$/\1/')
[ -n "$code" ] || { echo no-code >>"$log"; exit 2; }
node=$(textbox_under gate-code-boxes)
[ -n "$node" ] || { echo no-otp-node >>"$log"; exit 2; }
for ((i=0;i<${#code};i++)); do ga key "$node" "${code:i:1}" >>"$log" 2>&1; sleep .12; done
ga wait-until --id setup-card --timeout-ms 25000 >>"$log" 2>&1 || exit 3
echo signed-in
