#!/usr/bin/env bash
# Capture system Back on the sign-in email and code pages, then optionally complete mock sign-in.
# Args: LABEL DEVPORT TOKENFILE EMAIL complete|stop
set -u
label="$1" devport="$2" tokenfile="$3" email="$4" mode="${5:-stop}"
root="$(cd "$(dirname "$0")" && pwd)"; adb="$(cat "$root/run/adb")" serial="$(cat "$root/run/serial")" host=com.longbridge.nsh.host
export GPUI_AGENT_TOKEN="$(cat "$tokenfile")"; addr=127.0.0.1:17421
log="$root/logs/signin-cases-$label.log"; : >"$log"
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
tunnels; ga wait --timeout-ms 35000 >>"$log" 2>&1 || exit 1
# Email page.
if ! ga wait-until --id gate-email-page --timeout-ms 1000 >/dev/null 2>&1; then ga press gate-start-continue >>"$log" 2>&1 || exit 1; fi
ga wait-until --id gate-email-page --timeout-ms 8000 >>"$log" 2>&1 || exit 1
ga system keyboard-hide >>"$log" 2>&1 || true
"$root/capture-back.sh" "$label" a-email-page-back "$devport" "$tokenfile" >>"$log" 2>&1
# Return to email whether Back stepped to the first page or left the app.
tunnels
if ! timeout 3 ga wait-until --id gate-email-page --timeout-ms 900 >/dev/null 2>&1; then
  if ! timeout 3 ga wait-until --id gate-start --timeout-ms 900 >/dev/null 2>&1; then relaunch; fi
  ga press gate-start-continue >>"$log" 2>&1 || true
  ga wait-until --id gate-email-page --timeout-ms 8000 >>"$log" 2>&1 || exit 2
fi
printf %s "$email" | ga set-value --stdin gate-email >>"$log" 2>&1
ga press gate-continue >>"$log" 2>&1 || exit 2
ga wait-until --id gate-code-page --timeout-ms 18000 >>"$log" 2>&1 || exit 2
ga system keyboard-hide >>"$log" 2>&1 || true
"$root/capture-back.sh" "$label" b-code-page-back "$devport" "$tokenfile" >>"$log" 2>&1
[ "$mode" = complete ] || exit 0
# Complete the sign-in from the email page (the request is kept; use the newest mock code).
tunnels
if ! ga wait-until --id gate-code-page --timeout-ms 1000 >/dev/null 2>&1; then
  ga press gate-continue >>"$log" 2>&1 || true
  ga wait-until --id gate-code-page --timeout-ms 12000 >>"$log" 2>&1 || exit 3
fi
code=$(grep "sign-in code for $email:" "$root/logs/mock-account.log" 2>/dev/null | tail -1 | sed -E 's/.*: ([0-9]+)$/\1/')
node=$(textbox_under gate-code-boxes)
[ -n "$code" ] && [ -n "$node" ] || exit 3
for ((i=0;i<${#code};i++)); do ga key "$node" "${code:i:1}" >>"$log" 2>&1; sleep .12; done
if ! ga wait-until --id setup-card --timeout-ms 12000 >/dev/null 2>&1; then
  ga press gate-resend >>"$log" 2>&1 || true
  sleep 2
  code=$(grep "sign-in code for $email:" "$root/logs/mock-account.log" 2>/dev/null | tail -1 | sed -E 's/.*: ([0-9]+)$/\1/')
  node=$(textbox_under gate-code-boxes)
  for ((i=0;i<${#code};i++)); do ga key "$node" "${code:i:1}" >>"$log" 2>&1; sleep .12; done
fi
ga wait-until --id setup-card --timeout-ms 25000 >>"$log" 2>&1 || exit 3
echo complete
