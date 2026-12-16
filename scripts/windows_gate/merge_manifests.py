"""Merge the shard manifests of one gate run into windows-gate-manifest.json.

run_windows_gate.py writes windows-gate-shard-plan.json before it starts the generator
shards: the run id, the start time and the stems given to each shard. Only the shard
manifests that plan names are read. The merge fails when a shard manifest the plan does
not name is present, when a named one is missing or older than the run, or when a shard's
samples or pages are not exactly the stems it was given.
"""
import json
import re
import sys
from pathlib import Path

SHARD_FILE = re.compile(r"^windows-gate-manifest-shard(?P<index>[0-9]+)\.json$")
PLAN_FILE = "windows-gate-shard-plan.json"


def merge(base):
    plan = json.loads((base / PLAN_FILE).read_text(encoding="utf-8"))
    run_id = plan["run_id"]
    started = float(plan["started"])
    expected = {int(index): sorted(stems) for index, stems in plan["shards"].items()}
    found = {}
    for path in base.iterdir():
        match = SHARD_FILE.match(path.name)
        if match:
            found[int(match.group("index"))] = path

    errors = []
    for index in sorted(set(found) - set(expected)):
        errors.append(f"{found[index].name} is not a shard of run {run_id}")
    samples = []
    pages = []
    for index in sorted(expected):
        path = found.get(index)
        if path is None:
            errors.append(f"shard {index} of run {run_id} wrote no manifest")
            continue
        if path.stat().st_mtime < started:
            errors.append(f"{path.name} is older than run {run_id}")
            continue
        data = json.loads(path.read_text(encoding="utf-8"))
        sample_stems = sorted(sample["stem"] for sample in data["samples"])
        if sample_stems != expected[index]:
            missing = sorted(set(expected[index]) - set(sample_stems))
            extra = sorted(set(sample_stems) - set(expected[index]))
            errors.append(f"{path.name} samples differ from the stems shard {index} was given: missing {missing}, extra {extra}")
            continue
        stray = sorted({page["stem"] for page in data["pages"]} - set(sample_stems))
        if stray:
            errors.append(f"{path.name} has pages for stems it has no sample for: {stray}")
            continue
        samples.extend(data["samples"])
        pages.extend(data["pages"])
    if errors:
        return errors

    # deterministic order: blanks by slug, then filled by stem, matching the unsharded harness shape
    samples.sort(key=lambda sample: (0 if sample["kind"] == "blank" else 1, sample["stem"]))
    pages.sort(key=lambda page: (page["stem"], page["page"]))
    manifest = {"dpi": 600.0, "normalized_dpi": 150.0, "band_rows": 64, "run_id": run_id, "samples": samples, "pages": pages}
    (base / "windows-gate-manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print("merged", len(expected), "shards", len(samples), "samples", len(pages), "pages", "run", run_id)
    return []


def main():
    if len(sys.argv) != 2:
        print("usage: merge_manifests.py GATE_OUT_DIR", file=sys.stderr)
        return 2
    errors = merge(Path(sys.argv[1]))
    for error in errors:
        print("merge_manifests: " + error, file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
