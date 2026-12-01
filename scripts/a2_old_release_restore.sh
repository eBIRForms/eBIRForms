#!/usr/bin/env bash
# The A2 rehearsal's undo by a previous release's own code (accounts-and-lock PLAN, "A2 rehearsal", The run 4):
# each pre-rooms safety zip the rehearsal kept is restored by that release's own Import path
# (`import::stage_database_zip`, which runs its `check_restorable_database`, then `StagedDatabase::install`), the
# restored file's raw SHA-256 is compared with the one the claim recorded, and the release then opens it.
#
# This is the "test built from the tag, with no UI" the plan allows where no UI driver works. bir_module's
# `restore_staged_database` wraps the same two calls with its safety copy and connection swap.
#
# Usage: scripts/a2_old_release_restore.sh <tag> <zips folder> <work folder>
#   <zips folder>: what `A2_REHEARSAL_ZIPS` named for `cargo test -p bir-core --lib a2_rehearsal -- --ignored`.
#   <work folder>: where the tag's tree is unpacked (on the build volume, never the system disk).
# The tag's own Cargo.lock is used (--locked). Set CARGO_TARGET_DIR to a build folder on the same volume.
set -euo pipefail
# #521: an empty folder name is never a typo the rehearsal may run with — the zips
# folder names where the safety zips live and the work folder where the tag is
# unpacked; an empty one would cd into nowhere or unpack into the wrong place.
for arg in "${1:-}" "${2:-}" "${3:-}"; do
  if [ -z "$arg" ]; then
    echo "usage: scripts/a2_old_release_restore.sh <tag> <zips folder> <work folder> — empty folder name refused" >&2
    exit 2
  fi
done
tag="$1" zips="$(cd "$2" && pwd)" work="$3"
repo="$(cd "$(dirname "$0")/.." && pwd)"
src="$work/$tag"
rm -rf "$src"
mkdir -p "$src"
git -C "$repo" archive "$tag" | tar -x -C "$src"
mkdir -p "$src/crates/bir-core/tests"
cat >"$src/crates/bir-core/tests/a2_restore.rs" <<'RS'
//! A2's safety zips, restored by this release's own Import code.
use sha2::{Digest, Sha256};

#[test]
fn this_release_restores_each_a2_safety_zip() {
    let dir = std::path::PathBuf::from(std::env::var("A2_ZIPS").expect("A2_ZIPS names the zips"));
    let mut zips: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "zip"))
        .collect();
    zips.sort();
    assert!(!zips.is_empty(), "no zips in {}", dir.display());
    for zip in zips {
        let raw = std::fs::read_to_string(zip.with_extension("sha256")).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let live = folder.path().join("bir_data.db");
        // The live database the import replaces, as on a person's device.
        drop(bir_core::db::Database::open(&live).unwrap());
        let staged = bir_core::import::stage_database_zip(&zip, &live)
            .unwrap_or_else(|error| panic!("{}: refused: {error}", zip.display()));
        staged.install().unwrap();
        let restored = hex::encode(Sha256::digest(std::fs::read(&live).unwrap()));
        assert_eq!(restored, raw.trim(), "{}: not byte for byte", zip.display());
        // #521: the undo check compares the data table by table, not only one hash of the
        // whole file. The pair — the zip's original and the restored file — is copied out
        // for scripts/a2_table_digests.py, which the script runs on every pair after this.
        if let Ok(pairs) = std::env::var("A2_UNDO_PAIRS") {
            let pair = std::path::PathBuf::from(pairs).join(zip.file_stem().unwrap());
            std::fs::create_dir_all(&pair).unwrap();
            let mut original = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
            std::io::copy(
                &mut original.by_name("bir_data.db").unwrap(),
                &mut std::fs::File::create(pair.join("original.db")).unwrap(),
            )
            .unwrap();
            std::fs::copy(&live, pair.join("restored.db")).unwrap();
        }
        let db = bir_core::db::Database::open(&live).unwrap();
        println!(
            "A2 restore: {} by bir-core {}: raw SHA-256 equal ({}), opens with {} profiles",
            zip.file_name().unwrap().to_string_lossy(),
            env!("CARGO_PKG_VERSION"),
            &restored[..12],
            db.list_profiles().unwrap().len()
        );
    }
}
RS
cd "$src"
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1
unset BIR_SFTP_LIVE BIR_DATABASE_PATH
pairs="$work/a2-undo-pairs"
rm -rf "$pairs"
mkdir -p "$pairs"
A2_ZIPS="$zips" A2_UNDO_PAIRS="$pairs" cargo test --locked -p bir-core --test a2_restore -- --nocapture

# #521 (4): the undo check compares the data table by table, not only one hash of the
# whole file — a byte hash fails on SQLite's own header writes even when every row is
# exactly what was there before. a2_table_digests.py reads an ordered digest per table;
# the restored file's tables must equal the zip original's, table for table.
python3 - "$pairs" "$repo" <<'PY'
import json
import subprocess
import sys

pairs, repo = sys.argv[1], sys.argv[2]
failed = []
for pair in sorted(__import__("os").listdir(pairs)):
    digests = {}
    for side in ("original", "restored"):
        out = subprocess.run(
            ["python3", f"{repo}/scripts/a2_table_digests.py", f"{pairs}/{pair}/{side}.db"],
            capture_output=True, text=True,
        )
        if out.returncode != 0:
            print(f"{pair}/{side}: digest tool failed: {out.stderr.strip()}", file=sys.stderr)
            sys.exit(1)
        digests[side] = json.loads(out.stdout)["tables"]
    if digests["original"] != digests["restored"]:
        missing = sorted(set(digests["original"]) ^ set(digests["restored"]))
        different = sorted(t for t in digests["original"] if t in digests["restored"] and digests["original"][t] != digests["restored"][t])
        print(f"{pair}: tables differ — only on one side: {missing}; different content: {different}", file=sys.stderr)
        failed.append(pair)
    else:
        print(f"{pair}: every table equal ({len(digests['original'])} tables)")
if failed:
    sys.exit(1)
PY
