# wip-macos-2 — preserved work from the macOS build worker (2026-11-29)

All Devin machines are being rebuilt; this branch preserves everything not yet
landed that lived only on the macos-2 worker. Nothing here is finished work —
read before reuse.

## Contents

- `crates/bir-app-api/examples/print_path_render.rs` — the print-path render
  harness used for every owner proof picture: renders a frozen sheet through
  the app's own print path (`staticize(prepare_html_for(slug, &filled_document(..), true))`),
  injects the `@page` override, headless-Chrome prints to a 612x936pt PDF.
  Uncommitted on the worker because it is a debug tool; the proof commands in
  docs/proof/n4-owner-drawing/ on try/n4-band-cap-evidence reference it.
  NOTE: written against #495-era APIs — check it compiles before relying on it.
- `agent-recipes/e2e/pen-*.json`, `penalty-mark*.json` — draft e2e recipes for
  the owner proof-2 penalty flow (never run; preparation only).
- `wip-macos-2/v2-shards.sh` — the NSH suite runner (with the CARGO_TARGET_DIR
  fix; without it cargo compiles the nsh tree twice and fills the disk).
- `wip-macos-2/gates-r5.sh` — the full gates harness for buwiz-forms.
- `wip-macos-2/ciworker-state.md` — the machine's full state file: every round
  of the Rule 6 work, disk forensics, cache-corruption saga, owner decisions.

## Machine facts a rebuild must know

- The stuck macOS update on the old machine held ~30 GB: second system volume
  at /System/Volumes/Update/mnt1 (16.6 GB), inflated Preboot (14.5 GB),
  three com.apple.os.update snapshots. Owner decided NOT to delete them.
- Never dedup same-(crate,ext) hashes in cargo deps/ — it corrupts the cache
  (missing build-script outputs). Use `cargo clean -p <crate>` instead.
