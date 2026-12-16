#!/usr/bin/env python3
"""Run the Windows native print gate.

Inputs are a job output directory and the directory holding the filled-v2
``*.print-input.json`` samples. ``PDFIUM_DLL`` must name the pdfium shared
library. The Rust generator writes native PDFs and exact banded 600-dpi rasters;
this driver then renders the same PDFs through pdfium and compares both sides
normalized to 150 dpi.

The corpus is pinned in corpus-pin.json: exactly the 44 blank sheets and the 80
filled inputs named there, each with its SHA-256. A missing, extra or changed input
stops the gate before anything is generated, and the comparison fails unless every
pinned sample is in the report.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
import uuid
from pathlib import Path

CORPUS_PIN = Path(__file__).resolve().with_name("corpus-pin.json")
INPUT_SUFFIX = ".print-input.json"


def input_sha256(path):
    """SHA-256 of an input as committed: a Windows checkout's CRLF line endings count as LF."""
    return hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def filled_stem(path):
    """The stem the generator gives a filled input: its "stem" field, else its file name."""
    value = json.loads(path.read_text(encoding="utf-8"))
    return value.get("stem") or path.name[: -len(INPUT_SUFFIX)]


def check_corpus(root, inputs, pin_path=CORPUS_PIN):
    """Return (blank stems, filled stems, errors) for the pinned corpus."""
    pin = json.loads(Path(pin_path).read_text(encoding="utf-8"))
    errors = []
    blank = sorted(path.stem for path in (Path(root) / "sheets").glob("*.json"))
    pinned_blank = sorted(pin["blank_stems"])
    if blank != pinned_blank:
        errors.append(
            f"blank sheets differ from the pin: missing {sorted(set(pinned_blank) - set(blank))}, extra {sorted(set(blank) - set(pinned_blank))}"
        )
    files = {path.name: path for path in Path(inputs).glob("*" + INPUT_SUFFIX)}
    pinned = pin["filled_inputs"]
    missing = sorted(set(pinned) - set(files))
    extra = sorted(set(files) - set(pinned))
    if missing or extra:
        errors.append(f"filled inputs differ from the pin: missing {missing}, extra {extra}")
    changed = sorted(name for name in set(pinned) & set(files) if input_sha256(files[name]) != pinned[name])
    if changed:
        errors.append(f"filled inputs changed since they were pinned: {changed}")
    filled = sorted(filled_stem(files[name]) for name in set(pinned) & set(files))
    if len(set(filled)) != len(filled):
        errors.append("two filled inputs share a stem")
    return blank, filled, errors


def run(command, cwd=None, env=None):
    print("+", " ".join(str(part) for part in command), flush=True)
    subprocess.run([str(part) for part in command], cwd=cwd, env=env, check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out_dir")
    parser.add_argument("filled_input_dir")
    parser.add_argument("--jobs", type=int, default=min(8, os.cpu_count() or 1))
    args = parser.parse_args()

    root = Path(__file__).resolve().parents[2]
    out = Path(args.out_dir).resolve()
    inputs = Path(args.filled_input_dir).resolve()
    scripts = Path(__file__).resolve().parent
    jobs = max(1, args.jobs)
    out.mkdir(parents=True, exist_ok=True)

    blank, filled, corpus_errors = check_corpus(root, inputs)
    if corpus_errors:
        for error in corpus_errors:
            print(f"windows gate corpus: {error}", file=sys.stderr)
        return 1
    stems = sorted(blank + filled)
    expected_path = out / "windows-gate-expected.json"
    expected_path.write_text(json.dumps({"stems": stems}, indent=2), encoding="utf-8")

    # Only this run's shard manifests may be merged: remove any left by an earlier run
    # and record which stems each shard of this run is given.
    for stale in sorted(out.glob("windows-gate-manifest-shard*.json")) + [out / "windows-gate-manifest.json"]:
        if stale.exists():
            print(f"removing {stale.name} from an earlier run", flush=True)
            stale.unlink()
    shards = [stems[index::jobs] for index in range(jobs)]
    plan = {
        "run_id": uuid.uuid4().hex,
        "started": time.time() - 1,
        "shards": {str(index): shard for index, shard in enumerate(shards) if shard},
    }
    (out / "windows-gate-shard-plan.json").write_text(json.dumps(plan, indent=2), encoding="utf-8")

    cargo = os.environ.get("CARGO", "cargo")
    run([cargo, "build", "--locked", "-p", "bir-sheet", "--example", "windows_gate_harness"], cwd=root)
    exe = root / "target" / "debug" / "examples" / ("windows_gate_harness.exe" if os.name == "nt" else "windows_gate_harness")


    processes = []
    for index, shard in enumerate(shards):
        if not shard:
            continue
        env = os.environ.copy()
        env["WINDOWS_GATE_ONLY"] = ",".join(shard)
        env["WINDOWS_GATE_MANIFEST"] = f"windows-gate-manifest-shard{index}.json"
        log = open(out / f"windows-gate-shard{index}.log", "w", encoding="utf-8")
        processes.append((index, subprocess.Popen([str(exe), str(out), str(inputs)], cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT), log))
    failures = []
    for index, process, log in processes:
        code = process.wait()
        log.close()
        if code:
            failures.append((index, code))
    if failures:
        raise RuntimeError(f"generator shards failed: {failures}")

    run([sys.executable, scripts / "merge_manifests.py", out])
    run([sys.executable, scripts / "pdfium600_batch.py", out])
    try:
        run([sys.executable, scripts / "compare_gate.py", out, "--expect", expected_path])
    except subprocess.CalledProcessError as error:
        print(f"windows gate comparison failed with exit {error.returncode}", file=sys.stderr)
        return error.returncode or 1
    print(f"gate report: {out / 'windows-gate-report.md'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
