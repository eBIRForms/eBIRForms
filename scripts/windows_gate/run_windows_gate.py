#!/usr/bin/env python3
"""Run the Windows native print gate.

Inputs are a job output directory and the directory holding the filled-v2
``*.print-input.json`` samples. ``PDFIUM_DLL`` must name the pdfium shared
library. The Rust generator writes native PDFs and exact banded 600-dpi rasters;
this driver then renders the same PDFs through pdfium and compares both sides
normalized to 150 dpi.
"""

import argparse
import os
import subprocess
import sys
from pathlib import Path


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

    cargo = os.environ.get("CARGO", "cargo")
    run([cargo, "build", "--locked", "-p", "bir-sheet", "--example", "windows_gate_harness"], cwd=root)
    exe = root / "target" / "debug" / "examples" / ("windows_gate_harness.exe" if os.name == "nt" else "windows_gate_harness")

    blank = sorted(path.stem for path in (root / "sheets").glob("*.json"))
    filled = sorted(path.name.replace(".print-input.json", "") for path in inputs.glob("*.print-input.json"))
    stems = sorted(blank + filled)
    shards = [stems[index::jobs] for index in range(jobs)]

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
        run([sys.executable, scripts / "compare_gate.py", out])
    except subprocess.CalledProcessError as error:
        print(f"windows gate comparison failed with exit {error.returncode}", file=sys.stderr)
        return error.returncode or 1
    print(f"gate report: {out / 'windows-gate-report.md'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
