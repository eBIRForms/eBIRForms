#!/usr/bin/env python3
"""Run the committed Linux print-fidelity gate.

The gate verifies the pinned Apple oracle checkout, proves the committed blank
inputs against the production PrintState path, generates native PDFs from
committed sheet data, compares pixels with the pure-Rust subpixel harness, and
checks positioned values, blank caption extraction and positioned zero glyphs.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PIN_PATH = Path(__file__).resolve().parent / "oracle-pin.json"


def run(command, cwd=ROOT, check=True, env=None):
    print("+", " ".join(str(part) for part in command), flush=True)
    return subprocess.run(
        [str(part) for part in command],
        cwd=cwd,
        env=env,
        check=check,
    )


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def resolve_media_root(oracle_root, blank_manifest_path):
    oracle_root = Path(oracle_root).resolve()
    direct = oracle_root
    nested = oracle_root / "media" / "1281"
    if (direct / blank_manifest_path).exists():
        return oracle_root, direct
    if (nested / blank_manifest_path).exists():
        return oracle_root, nested
    raise RuntimeError(
        f"{oracle_root} is neither a media/1281 directory nor a checkout containing one"
    )


def verify_oracle(oracle_root, out):
    with open(PIN_PATH, encoding="utf-8") as handle:
        pin = json.load(handle)
    checkout, media = resolve_media_root(
        oracle_root, pin["manifests"]["blank"]["path"]
    )
    result = {
        "pinned_commit": pin["commit"],
        "checkout": str(checkout),
        "media": str(media),
        "commit_match": None,
        "commit_pin_mode": None,
        "files_checked": 0,
    }

    if (checkout / ".git").exists():
        head = subprocess.run(
            ["git", "-C", str(checkout), "rev-parse", "HEAD"],
            check=True,
            text=True,
            stdout=subprocess.PIPE,
        ).stdout.strip()
        result["checkout_commit"] = head
        result["commit_match"] = head == pin["commit"]
        result["commit_pin_mode"] = "commit"
        if head != pin["commit"]:
            raise RuntimeError(
                f"oracle checkout is {head}, not pinned {pin['commit']}"
            )
    else:
        result["checkout_commit"] = None
        result["commit_pin_mode"] = "manifest-sha256"

    manifests = {}
    for kind in ("blank", "filled"):
        entry = pin["manifests"][kind]
        path = media / entry["path"]
        actual = sha256_file(path)
        if actual != entry["sha256"]:
            raise RuntimeError(
                f"{path} SHA-256 is {actual}, expected pinned {entry['sha256']}"
            )
        result["files_checked"] += 1
        with open(path, encoding="utf-8") as handle:
            manifest = json.load(handle)
        manifests[kind] = (media / path.parent, manifest)

    counts = pin.get("expected_counts", {})
    for kind in ("blank", "filled"):
        oracle_dir, manifest = manifests[kind]
        expected_artifacts = counts.get(f"{kind}_artifacts")
        if expected_artifacts is not None and len(manifest["artifacts"]) != expected_artifacts:
            raise RuntimeError(
                f"{kind} oracle has {len(manifest['artifacts'])} artifacts, expected {expected_artifacts}"
            )
        for artifact in manifest["artifacts"]:
            pdf_path = oracle_dir / artifact["pdf_file"]
            actual = sha256_file(pdf_path)
            if actual != artifact["pdf_sha256"]:
                raise RuntimeError(
                    f"{pdf_path} SHA-256 is {actual}, expected manifest {artifact['pdf_sha256']}"
                )
            result["files_checked"] += 1

    for kind in ("blank", "filled"):
        pin_key = f"{kind}_print_inputs"
        pinned_inputs = pin[pin_key]
        if len(pinned_inputs) != counts.get(pin_key, len(pinned_inputs)):
            raise RuntimeError(f"pinned {kind} print-input count does not match the pin file")
        oracle_dir, manifest = manifests[kind]
        manifest_inputs = {}
        for artifact in manifest["artifacts"]:
            input_name = artifact.get("input_file")
            input_hash = artifact.get("input_sha256")
            if not input_name or not input_hash:
                raise RuntimeError(
                    f"{kind} oracle artifact {artifact.get('stem', '<unknown>')} does not pin its print input SHA-256"
                )
            if input_name in manifest_inputs and manifest_inputs[input_name] != input_hash:
                raise RuntimeError(f"{kind} oracle input {input_name} has contradictory manifest hashes")
            manifest_inputs[input_name] = input_hash
        if set(manifest_inputs) != set(pinned_inputs):
            raise RuntimeError(
                f"{kind} oracle manifest print inputs do not match the pinned committed input set"
            )
        for name, expected in pinned_inputs.items():
            if manifest_inputs[name] != expected:
                raise RuntimeError(
                    f"{kind} oracle manifest pins {name} as {manifest_inputs[name]}, expected exact committed input {expected}"
                )
            path = oracle_dir / name
            actual = sha256_file(path)
            if actual != expected:
                raise RuntimeError(f"{path} SHA-256 is {actual}, expected pinned {expected}")
            result["files_checked"] += 1

    with open(out / "oracle-verification.json", "w", encoding="utf-8") as handle:
        json.dump(result, handle, indent=2)
    print(
        f"oracle verified: commit {pin['commit']}, {result['files_checked']} SHA-256 checks",
        flush=True,
    )
    return media, result


def oracle_kind_paths(media):
    with open(PIN_PATH, encoding="utf-8") as handle:
        pin = json.load(handle)
    return {
        kind: media / Path(pin["manifests"][kind]["path"]).parent
        for kind in ("blank", "filled")
    }


def verify_committed_print_inputs(pin, root=ROOT):
    """Refuse input drift before native PDFs are generated.

    The oracle media carries an exact copy of every print input. The committed
    product inputs must be byte-identical to those pinned copies, especially
    the blank inputs the harness reads directly from this repository.
    """
    input_dirs = {
        "blank": Path("scripts/fidelity_gate/blank-print-input"),
        "filled": Path("crates/bir-app-api/tests/v2-print-input"),
    }
    checked = 0
    for kind, relative in input_dirs.items():
        pinned_inputs = pin[f"{kind}_print_inputs"]
        directory = Path(root) / relative
        actual_names = {path.name for path in directory.glob("*.print-input.json")}
        if actual_names != set(pinned_inputs):
            raise RuntimeError(
                f"{directory} contains {len(actual_names)} print inputs, expected the pinned set of {len(pinned_inputs)}"
            )
        for name, expected in pinned_inputs.items():
            path = directory / name
            actual = sha256_file(path)
            if actual != expected:
                raise RuntimeError(
                    f"committed {kind} print input {path} SHA-256 is {actual}, expected pinned {expected}"
                )
            checked += 1
    return checked


def load_json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def write_report(out, pixel, value_reports, blank_captions, blank_zero_glyphs, verification, cargo_statuses):
    def points(value):
        return "n/a" if value is None else f"{value:.3f}"

    samples = pixel.get("samples", [])
    pages = [
        {**page, "stem": sample["stem"], "kind": sample["kind"]}
        for sample in samples
        if sample.get("report")
        for page in sample["report"]["pages"]
    ]
    by_kind = {}
    for kind in ("blank", "filled"):
        rows = [sample for sample in samples if sample["kind"] == kind]
        kind_pages = [page for page in pages if page["kind"] == kind]
        by_kind[kind] = {
            "samples_total": len(rows),
            "samples_pass": sum(sample["pass"] for sample in rows),
            "pages_total": len(kind_pages),
            "pages_pass": sum(page["pass"] for page in kind_pages),
        }
    worst = sorted(
        pages,
        key=lambda page: (page["over16_percent"], page["mean_diff"]),
        reverse=True,
    )[:15]
    failing = [page for page in pages if not page["pass"]]
    failing_samples = []
    for sample in samples:
        if sample["pass"]:
            continue
        report = sample.get("report") or {}
        failing_samples.append(
            {
                "kind": sample["kind"],
                "stem": sample["stem"],
                "error": sample.get("error"),
                "reference_pages": report.get("reference_pages"),
                "native_pages": report.get("native_pages"),
                "page_count_match": report.get("page_count_match"),
            }
        )

    summary = {
        "oracle": verification,
        "cargo": cargo_statuses,
        "pixel": {
            "samples_total": pixel.get("samples_total", 0),
            "samples_pass": pixel.get("samples_pass", 0),
            "pages_total": pixel.get("pages_total", 0),
            "pages_pass": pixel.get("pages_pass", 0),
            "controls_total": pixel.get("controls_total", 0),
            "controls_rejected": pixel.get("controls_rejected", 0),
            "by_kind": by_kind,
            "failing_pages": failing,
            "failing_samples": failing_samples,
            "worst_pages": worst,
        },
        "values": {
            kind: report.get("summary") if report else None
            for kind, report in value_reports.items()
        },
        "blank_captions": blank_captions.get("summary") if blank_captions else None,
        "blank_zero_glyphs": blank_zero_glyphs,
    }
    with open(out / "fidelity-gate-report.json", "w", encoding="utf-8") as handle:
        json.dump(summary, handle, indent=2)

    lines = ["# Linux print fidelity gate report", ""]
    lines.append(f"- oracle commit: `{verification['pinned_commit']}`")
    lines.append(f"- oracle SHA-256 files checked: {verification['files_checked']}")
    lines.append("- pixel renderer: pure-Rust hayro/vello for both oracle and native PDFs")
    lines.append(
        f"- wrong-form controls rejected: {pixel.get('controls_rejected', 0)}/{pixel.get('controls_total', 0)}"
    )
    lines.append(
        "- pixel search: ±3 px at 1/8 px steps; failing pages complete the exhaustive search"
    )
    for name, status in cargo_statuses.items():
        lines.append(f"- {name}: {'pass' if status == 0 else f'fail ({status})'}")
    for kind in ("blank", "filled"):
        item = by_kind[kind]
        lines.append(
            f"- {kind}: samples {item['samples_pass']}/{item['samples_total']}, "
            f"pages {item['pages_pass']}/{item['pages_total']}"
        )
    if blank_captions and blank_captions.get("summary"):
        caption_summary = blank_captions["summary"]
        lines.append(
            "- blank caption extraction: "
            f"{caption_summary['pass']}/{caption_summary['samples']} samples, "
            f"missing tokens {caption_summary['missing_tokens']}, "
            f"extra tokens {caption_summary['extra_tokens']}"
        )
        if caption_summary.get("failing_samples"):
            lines.append(
                "- blank caption extraction failures: "
                + ", ".join(caption_summary["failing_samples"])
            )
    if blank_zero_glyphs:
        zero_totals = blank_zero_glyphs.get("totals", {})
        lines.append(
            "- blank positioned zero glyphs (missing and extra fatal): "
            f"matched {zero_totals.get('matched', 0)}/{zero_totals.get('oracle_zero_glyphs', 0)}, "
            f"missing {zero_totals.get('missing', 0)}, extra {zero_totals.get('extra', 0)}, "
            f"median delta {blank_zero_glyphs.get('median_match_distance', 0.0):.3f} pt"
        )
    for kind in ("blank", "filled"):
        values = value_reports.get(kind)
        if not (values and values.get("summary")):
            continue
        value_summary = values["summary"]
        totals = value_summary["totals"]
        lines.append(
            f"- {kind} values (missing and misplaced fatal, PyMuPDF "
            f"{value_summary.get('extractor', {}).get('pymupdf', 'unknown')}): "
            f"pass {totals['pass']}, misplaced {totals['misplaced']}, "
            f"missing {totals['missing']}, oracle-unmatched {totals['oracle_unmatched']}"
        )
        if value_summary.get("excluded_text_values_total"):
            lines.append(
                f"- {kind} oracle values explicitly excluded by the oracle manifest: "
                f"{value_summary['excluded_text_values_total']} values in "
                f"{len(value_summary['excluded_text_values'])} samples (listed below)"
            )
        for zone in ("base", "strip"):
            zone_summary = value_summary["zones"][zone]
            lines.append(
                f"- misplaced {kind} {zone} median dx/dy: "
                f"{points(zone_summary['median_dx'])} / {points(zone_summary['median_dy'])} pt"
            )

    def md_cell(value):
        return str(value).replace("|", "\\|").replace("\n", " / ")

    misplaced_locations = []
    excluded_values = []
    for kind in ("blank", "filled"):
        values = value_reports.get(kind)
        if not (values and values.get("summary")):
            continue
        summary = values["summary"]
        for row in summary.get("misplaced_locations", []):
            misplaced_locations.append({"kind": kind, **row})
        for sample in summary.get("excluded_text_values", []):
            for value in sample["values"]:
                excluded_values.append(
                    {
                        "kind": kind,
                        "stem": sample["stem"],
                        "slug": sample["slug"],
                        "value": value,
                    }
                )

    lines.extend(
        [
            "",
            "## Misplaced value locations (fatal)",
            "",
            "| kind | form/page | value | dx/dy pt |",
            "|---|---|---|---:|",
        ]
    )
    if misplaced_locations:
        for row in misplaced_locations:
            lines.append(
                f"| {row['kind']} | {row['stem']} p{row.get('oracle_page')} | "
                f"{md_cell(row['value'])} | {points(row.get('dx'))} / {points(row.get('dy'))} |"
            )
    else:
        lines.append("| none | | | |")
    lines.extend(
        [
            "",
            "## Oracle values excluded from positional comparison",
            "",
            "| kind | sample | excluded oracle value |",
            "|---|---|---|",
        ]
    )
    if excluded_values:
        for row in excluded_values:
            lines.append(
                f"| {row['kind']} | {row['stem']} | {md_cell(row['value'])} |"
            )
    else:
        lines.append("| none | | |")

    lines.extend(
        [
            "",
            "## Failing samples",
            "",
            "| sample | reason | oracle/native pages |",
            "|---|---|---:|",
        ]
    )
    if failing_samples:
        for sample in failing_samples:
            reason = sample["error"] or "pixel thresholds"
            pages_text = (
                f"{sample['reference_pages']}/{sample['native_pages']}"
                if sample["reference_pages"] is not None
                else "not compared"
            )
            lines.append(f"| {sample['stem']} | {reason} | {pages_text} |")
    else:
        lines.append("| none | | |")
    lines.extend(
        [
            "",
            "## Failing pages",
            "",
            "| page | over16 % | mean diff | shift px |",
            "|---|---:|---:|---:|",
        ]
    )
    for page in failing:
        lines.append(
            f"| {page['stem']} p{page['page']} | {page['over16_percent']:.3f} | "
            f"{page['mean_diff']:.3f} | ({page['shift_x_px']:+.3f}, {page['shift_y_px']:+.3f}) |"
        )
    lines.extend(
        [
            "",
            "## Worst pages",
            "",
            "| page | over16 % | mean diff | shift px | pass |",
            "|---|---:|---:|---:|---|",
        ]
    )
    for page in worst:
        lines.append(
            f"| {page['stem']} p{page['page']} | {page['over16_percent']:.3f} | "
            f"{page['mean_diff']:.3f} | ({page['shift_x_px']:+.3f}, {page['shift_y_px']:+.3f}) | {'yes' if page['pass'] else 'no'} |"
        )
    (out / "fidelity-gate-report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_build_failure_report(out, step, cargo_statuses):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    report = {
        "failure_kind": "cargo_build",
        "failed_step": step,
        "cargo": cargo_statuses,
    }
    with open(out / "fidelity-gate-report.json", "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2)
    lines = [
        "# Linux print fidelity gate report",
        "",
        "## Cargo build failure",
        "",
        f"- failed step: {step}",
        "- classification: cargo build failure, not an oracle or fixture mismatch",
    ]
    for name, status in cargo_statuses.items():
        lines.append(f"- {name}: {'pass' if status == 0 else f'fail ({status})'}")
    (out / "fidelity-gate-report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def cargo_build_failed(out, step, cargo_statuses):
    write_build_failure_report(out, step, cargo_statuses)
    raise RuntimeError(f"cargo build failed: {step}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out_dir")
    parser.add_argument("oracle_root")
    parser.add_argument("--workers", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    args = parser.parse_args()

    out = Path(args.out_dir).resolve()
    out.mkdir(parents=True, exist_ok=True)
    pin = load_json(PIN_PATH)
    committed_input_checks = verify_committed_print_inputs(pin)
    print(f"committed print inputs verified: {committed_input_checks} SHA-256 checks", flush=True)
    media, verification = verify_oracle(args.oracle_root, out)
    oracle_paths = oracle_kind_paths(media)
    blank_oracle = oracle_paths["blank"]
    filled_oracle = oracle_paths["filled"]

    cargo = os.environ.get("CARGO", "cargo")
    cargo_statuses = {}
    control_build = run(
        [
            cargo,
            "test",
            "--locked",
            "--release",
            "-p",
            "bir-pdf-compare",
            "--lib",
            "--no-run",
        ],
        check=False,
    )
    cargo_statuses["negative-control build"] = control_build.returncode
    if control_build.returncode:
        cargo_build_failed(out, "bir-pdf-compare negative-control tests", cargo_statuses)
    control = run(
        [cargo, "test", "--locked", "--release", "-p", "bir-pdf-compare", "--lib"],
        check=False,
    )
    cargo_statuses["negative controls"] = control.returncode
    if control.returncode:
        raise RuntimeError("bir-pdf-compare negative-control tests failed")

    blank_build = run(
        [
            cargo,
            "test",
            "--locked",
            "-p",
            "bir-app-api",
            "--no-run",
            "blank_print_input_fixtures_match_production_print_state",
        ],
        check=False,
    )
    cargo_statuses["blank production print-state fixture build"] = blank_build.returncode
    if blank_build.returncode:
        cargo_build_failed(out, "blank production PrintState fixture test", cargo_statuses)
    blank_production = run(
        [
            cargo,
            "test",
            "--locked",
            "-p",
            "bir-app-api",
            "blank_print_input_fixtures_match_production_print_state",
        ],
        check=False,
    )
    cargo_statuses["blank production print-state fixtures"] = blank_production.returncode
    if blank_production.returncode:
        raise RuntimeError("blank print-input fixtures do not match the production PrintState path")

    harness_build = run(
        [cargo, "build", "--locked", "--release", "-p", "bir-pdf-compare", "--bins"],
        check=False,
    )
    cargo_statuses["fidelity harness build"] = harness_build.returncode
    if harness_build.returncode:
        cargo_build_failed(out, "fidelity gate harness", cargo_statuses)

    generator = ROOT / "target" / "release" / "fidelity_gate_harness"
    native = out / "native"
    blank_inputs = ROOT / "scripts" / "fidelity_gate" / "blank-print-input"
    run([generator, "blank", blank_inputs, native / "blank"])
    run([generator, "filled", filled_oracle, native / "filled"])

    # The text extractor is pinned too: use an isolated environment
    # instead of whatever PyMuPDF happens to be installed on the host.
    venv = out / "venv"
    run([sys.executable, "-m", "venv", venv])
    venv_python = venv / ("Scripts" if os.name == "nt" else "bin") / "python"
    requirements = ROOT / "scripts" / "fidelity_gate" / "requirements.txt"
    run(
        [
            venv_python,
            "-m",
            "pip",
            "install",
            "--require-hashes",
            "--only-binary=:all:",
            "-r",
            requirements,
        ]
    )
    run([venv_python, ROOT / "scripts" / "fidelity_gate" / "test_compare_values.py"])
    run([venv_python, ROOT / "scripts" / "fidelity_gate" / "test_generate_money_writer_keys.py"])
    run([venv_python, ROOT / "scripts" / "fidelity_gate" / "test_compare_blank_zero_glyphs.py"])
    run([venv_python, ROOT / "scripts" / "fidelity_gate" / "test_oracle_self_compare_contract.py"])
    for kind, oracle_dir in (("blank", blank_oracle), ("filled", filled_oracle)):
        run(
            [
                venv_python,
                ROOT / "scripts" / "fidelity_gate" / "test_oracle_self_compare.py",
                oracle_dir,
                blank_oracle / "manifest.json",
                "--json",
                out / f"{kind}-oracle-self-values.json",
                "--workers",
                args.workers,
                "--cell-scope-dir",
                native / kind,
            ]
        )
    blank_zero_self_json = out / "blank-zero-oracle-self.json"
    run(
        [
            venv_python,
            ROOT / "scripts" / "fidelity_gate" / "compare_blank_zero_glyphs.py",
            blank_oracle,
            blank_oracle,
            "--json",
            blank_zero_self_json,
            "--workers",
            args.workers,
        ]
    )
    run([sys.executable, ROOT / "scripts" / "fidelity_gate" / "test_run_fidelity_gate.py"])
    run(
        [
            sys.executable,
            ROOT / "scripts" / "fidelity_gate" / "test_blank_print_input_fixtures.py",
        ]
    )

    batch = ROOT / "target" / "release" / "fidelity_pixel_batch"
    pixel_json = out / "pixel-report.json"
    pixel_run = run(
        [
            batch,
            media,
            native,
            pixel_json,
            blank_oracle.name,
            filled_oracle.name,
        ],
        check=False,
    )
    cargo_statuses["pixel comparison"] = pixel_run.returncode
    pixel = load_json(pixel_json) if pixel_json.exists() else {"samples": []}

    value_reports = {}
    value_statuses = {}
    for kind, oracle_dir in (("blank", blank_oracle), ("filled", filled_oracle)):
        values_json = out / f"{kind}-values.json"
        values_csv = out / f"{kind}-values.csv"
        values_run = run(
            [
                venv_python,
                ROOT / "scripts" / "fidelity_gate" / "compare_values.py",
                oracle_dir,
                native / kind,
                blank_oracle / "manifest.json",
                "--csv",
                values_csv,
                "--json",
                values_json,
                "--workers",
                args.workers,
                "--cell-scope-dir",
                native / kind,
            ],
            check=False,
        )
        value_statuses[kind] = values_run.returncode
        value_reports[kind] = load_json(values_json) if values_json.exists() else None
    cargo_statuses["blank value comparison"] = value_statuses["blank"]
    cargo_statuses["filled value comparison"] = value_statuses["filled"]

    blank_zero_json = out / "blank-zero-glyphs.json"
    blank_zero_run = run(
        [
            venv_python,
            ROOT / "scripts" / "fidelity_gate" / "compare_blank_zero_glyphs.py",
            blank_oracle,
            native / "blank",
            "--json",
            blank_zero_json,
            "--workers",
            args.workers,
        ],
        check=False,
    )
    cargo_statuses["blank positioned zero glyphs"] = blank_zero_run.returncode
    blank_zero_glyphs = load_json(blank_zero_json) if blank_zero_json.exists() else None

    blank_captions_json = out / "blank-captions.json"
    blank_captions_run = run(
        [
            venv_python,
            ROOT / "scripts" / "fidelity_gate" / "compare_blank_captions.py",
            blank_oracle,
            native / "blank",
            "--json",
            blank_captions_json,
        ],
        check=False,
    )
    cargo_statuses["blank caption extraction"] = blank_captions_run.returncode
    blank_captions = load_json(blank_captions_json) if blank_captions_json.exists() else None

    write_report(out, pixel, value_reports, blank_captions, blank_zero_glyphs, verification, cargo_statuses)
    print(f"gate report: {out / 'fidelity-gate-report.md'}")
    if (
        pixel_run.returncode
        or value_statuses["blank"]
        or value_statuses["filled"]
        or blank_zero_run.returncode
        or blank_captions_run.returncode
    ):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
