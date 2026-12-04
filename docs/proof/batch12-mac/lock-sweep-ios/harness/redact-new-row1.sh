#!/usr/bin/env bash
set -euo pipefail
ROOT=$HOME/proofs/lock-sweep-ios
PRIV=$HOME/proofs/lock-sweep-ios-private-unredacted
mkdir -p "$PRIV"
# Black-box the recovery-key line in the real point-tap row-one PNGs. Copy originals privately first.
for img in \
 "$ROOT/row1/iphone-point2/02-lock-sweep-recovery/slice-1-shots/006-key-before.png" \
 "$ROOT/row1/iphone-point2/02-lock-sweep-recovery/slice-2-shots/008-key-after-unlock.png"; do
  [ -f "$img" ] || continue
  rel=${img#$ROOT/}; mkdir -p "$PRIV/$(dirname "$rel")"; cp -n "$img" "$PRIV/$rel" 2>/dev/null || true
  ffmpeg -y -loglevel error -i "$img" -vf "drawbox=x=0:y=1500:w=iw:h=330:color=black:t=fill" -frames:v 1 "$img.tmp.png" && mv "$img.tmp.png" "$img"
done
for img in \
 "$ROOT/row1/ipad-point/02-lock-sweep-recovery/slice-1-shots/006-key-before.png" \
 "$ROOT/row1/ipad-point/02-lock-sweep-recovery/slice-2-shots/008-key-after-unlock.png"; do
  [ -f "$img" ] || continue
  rel=${img#$ROOT/}; mkdir -p "$PRIV/$(dirname "$rel")"; cp -n "$img" "$PRIV/$rel" 2>/dev/null || true
  ffmpeg -y -loglevel error -i "$img" -vf "drawbox=x=0:y=1300:w=iw:h=260:color=black:t=fill" -frames:v 1 "$img.tmp.png" && mv "$img.tmp.png" "$img"
done
# Redact recovery-key-shaped text in proof text artifacts.
python3 - <<'PY'
import pathlib,re
root=pathlib.Path('$HOME/proofs/lock-sweep-ios')
pat=re.compile(r'\b[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}\b')
count=0
for p in root.rglob('*'):
 if p.suffix.lower() not in ('.json','.log','.md','.txt'): continue
 try:s=p.read_text()
 except:continue
 n=pat.sub('REDACTED-RECOVERY-KEY',s)
 if n!=s:p.write_text(n);count+=1
print('text-files-redacted',count)
PY
