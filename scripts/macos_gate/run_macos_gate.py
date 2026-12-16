#!/usr/bin/env python3
"""Run the macOS native print gate.

Mirrors ``scripts/windows_gate/run_windows_gate.py``:
1. Verifies the pinned 124-sample corpus (44 blank sheets + 80 filled-v2 inputs)
   against ``scripts/windows_gate/corpus-pin.json``.
2. Builds ``nsh/src/bin/macos-print-gate.rs`` and runs sharded generator processes
   that produce each sample's native ``bir-sheet`` PDF and print it through the
   production macOS PDFKit ``NSPrintSaveJob`` path (with the production media-box
   shift), checking page count and A4 geometry.
3. Merges the shard manifests with ``scripts/windows_gate/merge_manifests.py``.
4. Renders both native and PDFKit PDFs at 600 dpi -> 150 dpi via pinned pdfium
   (``PDFIUM_LIB``).
5. Compares both sides and enforces all fail-closed thresholds and wrong-page /
   wrong-form controls via ``scripts/windows_gate/compare_gate.py``.
"""

import argparse
import json
import os
import subprocess
import sys
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WINDOWS_GATE_DIR = ROOT / "scripts" / "windows_gate"
MACOS_GATE_DIR = Path(__file__).resolve().parent

sys.path.insert(0, str(WINDOWS_GATE_DIR))
import run_windows_gate  # noqa: E402


def resolve_harness_binary(root, env=None):
    """Return the built macos-print-gate binary path, honoring CARGO_TARGET_DIR."""
    env = os.environ if env is None else env
    target_dir = env.get("CARGO_TARGET_DIR")
    base = Path(target_dir) if target_dir else (Path(root) / "nsh" / "target")
    return base / "debug" / ("macos-print-gate.exe" if os.name == "nt" else "macos-print-gate")


def build_shard_plan(stems, jobs, run_id=None, started=None):
    """Partition sorted stems across ``jobs`` shards in deterministic round-robin order."""
    jobs = max(1, int(jobs))
    shards = [stems[index::jobs] for index in range(jobs)]
    return {
        "run_id": run_id or uuid.uuid4().hex,
        "started": (time.time() - 1) if started is None else started,
        "shards": {str(index): shard for index, shard in enumerate(shards) if shard},
    }


def run(command, cwd=None, env=None):
    print("+", " ".join(str(part) for part in command), flush=True)
    subprocess.run([str(part) for part in command], cwd=cwd, env=env, check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out_dir")
    parser.add_argument("filled_input_dir")
    parser.add_argument("--jobs", type=int, default=min(4, os.cpu_count() or 1))
    args = parser.parse_args()

    out = Path(args.out_dir).resolve()
    inputs = Path(args.filled_input_dir).resolve()
    jobs = max(1, args.jobs)
    out.mkdir(parents=True, exist_ok=True)

    blank, filled, corpus_errors = run_windows_gate.check_corpus(ROOT, inputs)
    if corpus_errors:
        for error in corpus_errors:
            print(f"macos gate corpus: {error}", file=sys.stderr)
        return 1
    stems = sorted(blank + filled)
    expected_path = out / "macos-gate-expected.json"
    expected_path.write_text(json.dumps({"stems": stems}, indent=2), encoding="utf-8")

    for stale in sorted(out.glob("windows-gate-manifest-shard*.json")) + [
        out / "windows-gate-manifest.json"
    ]:
        if stale.exists():
            print(f"removing {stale.name} from an earlier run", flush=True)
            stale.unlink()

    plan = build_shard_plan(stems, jobs)
    (out / "windows-gate-shard-plan.json").write_text(
        json.dumps(plan, indent=2), encoding="utf-8"
    )

    cargo = os.environ.get("CARGO", "cargo")
    run(
        [
            cargo,
            "build",
            "--locked",
            "--manifest-path",
            str(ROOT / "nsh" / "Cargo.toml"),
            "--bin",
            "macos-print-gate",
        ],
        cwd=ROOT,
    )
    exe = resolve_harness_binary(ROOT)

    processes = []
    for index, shard in plan["shards"].items():
        env = os.environ.copy()
        env["MACOS_GATE_ONLY"] = ",".join(shard)
        env["MACOS_GATE_MANIFEST"] = f"windows-gate-manifest-shard{index}.json"
        log = open(out / f"macos-gate-shard{index}.log", "w", encoding="utf-8")
        proc = subprocess.Popen(
            [str(exe), str(out), str(inputs)],
            cwd=ROOT,
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
        processes.append((index, proc, log))

    failed = []
    for index, proc, log in processes:
        code = proc.wait()
        log.close()
        if code != 0:
            failed.append((index, code))
    if failed:
        print(f"macos-print-gate shard failures: {failed}", file=sys.stderr)
        return 1

    run([sys.executable, str(WINDOWS_GATE_DIR / "merge_manifests.py"), str(out)], cwd=ROOT)
    run([sys.executable, str(MACOS_GATE_DIR / "render_pdfium.py"), str(out)], cwd=ROOT)
    run(
        [
            sys.executable,
            str(WINDOWS_GATE_DIR / "compare_gate.py"),
            str(out),
            "--expect",
            str(expected_path),
            "--prefix",
            "macos-gate",
            "--title",
            "macOS native print gate report",
        ],
        cwd=ROOT,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
