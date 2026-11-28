#!/usr/bin/env bash
set -u
wrap(){ ${NSH2404:-/path/to/nsh2404.sh} "$@"; }
run(){
  name="$1"; shift
  echo "=== $name START $(date -u +%H:%M:%S)"
  wrap "$@" >"/tmp/679-$name.log" 2>&1
  rc=$?
  echo "=== $name RC $rc $(date -u +%H:%M:%S)"
  tail -20 "/tmp/679-$name.log"
  [ "$rc" -eq 0 ] || exit "$rc"
}
run nshrust cargo test --manifest-path Cargo.toml --no-fail-fast
for s in 0 1 2; do
  echo "=== nshshard$s START $(date -u +%H:%M:%S)"
  wrap env SHARD="$s" SHARDS=3 bash ../scripts/nsh_screen_tests.sh >"/tmp/679-nshshard$s.log" 2>&1
  rc=$?
  echo "=== nshshard$s RC $rc $(date -u +%H:%M:%S)"
  tail -20 "/tmp/679-nshshard$s.log"
  [ "$rc" -eq 0 ] || exit "$rc"
done
echo ALL_NSH_TEST_GATES_RC0
