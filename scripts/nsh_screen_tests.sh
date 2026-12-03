#!/usr/bin/env bash
# The headless TSX tests of nsh/, one `just test <file>` run per file, as `just nsh-test` does (nsh/verify holds
# real-window verifiers that need the owner's data copy, so it is left out). Run from nsh/. The macOS and Linux jobs of
# .github/workflows/nsh.yml run it; the Windows job has the same rules in PowerShell (docs/CI.md).
#
# SHARD and SHARDS: scripts/nsh_screen_shards.py cuts the sorted list by the measured times in
# scripts/nsh_screen_test_times.json, so every selected file is in exactly one shard. LC_ALL=C makes the sort order
# deterministic before the helper orders the files by cost.
# SCREENS_FILTER (optional, applied before sharding): a glob such as `screens/form/**`, where * also crosses folders,
# or a plain file or folder path such as `screens/form`.
set -euo pipefail

shard="${SHARD:-0}"
shards="${SHARDS:-1}"
filter="${SCREENS_FILTER:-}"

# The unquoted $filter below is a pattern on purpose.
# shellcheck disable=SC2053
wanted() {
  local path="${1#./}"
  case "$filter" in
    '') return 0 ;;
    *[*?[]*) [[ $path == $filter ]] ;;
    *) [[ $path == "${filter%/}" || $path == "${filter%/}"/* ]] ;;
  esac
}

files=()
while IFS= read -r file; do
  if wanted "$file"; then files+=("$file"); fi
done < <(find . -mindepth 1 \( -path ./verify -o -name node_modules -o -name target -o -name '.*' \) -prune -o \( -name '*.test.ts' -o -name '*.test.tsx' \) -print | LC_ALL=C sort)

if [ "${#files[@]}" -eq 0 ]; then
  echo "::error::no test files${filter:+ match $filter}"
  exit 1
fi

if ! shard_list=$(printf '%s\n' "${files[@]}" | python3 ../scripts/nsh_screen_shards.py); then
  echo "::error::could not cut the screen-test shards"
  exit 1
fi
mine=()
if [ -n "$shard_list" ]; then
  while IFS= read -r file; do
    mine+=("$file")
  done <<< "$shard_list"
fi

failed=()
ran=0
if [ "${#mine[@]}" -gt 0 ]; then
  for file in "${mine[@]}"; do
    ran=$((ran + 1))
    just test "$file" || failed+=("$file")
  done
fi
echo "shard $shard of $shards ran $ran of ${#files[@]} test files${filter:+ matching $filter}"
if [ "$ran" -eq 0 ]; then
  # Without a filter every shard has files; with one, a short list can leave a shard empty.
  [ -n "$filter" ] || { echo "::error::this shard found no test files"; exit 1; }
fi
if [ "${#failed[@]}" -gt 0 ]; then
  echo "failed in:"
  printf '  %s\n' "${failed[@]}"
  exit 1
fi
