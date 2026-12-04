#!/usr/bin/env bash
out=$HOME/proofs/1079-move-lock-ios/row2/head-iphone-run1
udid=E007B413-C409-4BF2-ABBC-D4B04B4276EE
start=0; last=-99
for i in $(seq 1 3000); do
 dir=$(ls -td $HOME/BuwizNsh/agents/e2e-ios-* 2>/dev/null | head -1 || true)
 rf=""; [ -n "$dir" ] && rf=$(find "$dir/rooms" -name bir_data.db 2>/dev/null | head -1 || true)
 [ -n "$rf" ] && size=$(stat -f%z "$rf" 2>/dev/null || echo 0) || size=0
 now=$(date +%s)
 if [ "$size" -gt 4096 ]; then
  [ "$start" = 0 ] && start=$now && echo "$(date -u +%FT%TZ) growth-first size=$size file=$rf" >> "$out/supplement-copywatch.log"
  el=$((now-start))
  if [ $((el-last)) -ge 2 ] && [ "$el" -le 80 ]; then
   xcrun simctl io "$udid" screenshot "$out/supplement-$(printf %02d "$el")s.png" >/dev/null 2>&1 || true
   echo "$(date -u +%FT%TZ) supplement-${el}s size=$size" >> "$out/supplement-copywatch.log"
   last=$el
  fi
  [ "$el" -gt 82 ] && exit 0
 fi
 sleep 0.05
done
