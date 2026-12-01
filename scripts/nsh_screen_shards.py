#!/usr/bin/env python3
"""Assign nsh screen-test files to shards by the measured times in nsh_screen_test_times.json.

Reads one file path per line on stdin and writes the paths for SHARD (default 0). Unknown files use the table's
fallback time; ties and unknown files are ordered by ordinal path, so the cut is deterministic.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path


def clean(path: str) -> str:
    return path.strip().removeprefix("./").replace("\\", "/")


def table() -> dict:
    return json.loads((Path(__file__).with_name("nsh_screen_test_times.json")).read_text(encoding="utf-8"))


def weights(files: list[str], platform: str) -> dict[str, float]:
    data = table()
    measured = data["files"]
    fallback = float(data["fallback_seconds"])
    key = "windows" if platform.lower().startswith("win") else "linux"
    return {name: float(measured.get(name, {}).get(key) or measured.get(name, {}).get("linux")
                    or measured.get(name, {}).get("windows") or fallback) for name in files}


def assign(files: list[str], count: int, platform: str, lead: int = 0) -> list[list[str]]:
    files = sorted((clean(name) for name in files if clean(name)))
    if count < 1:
        raise ValueError("shard count must be positive")
    if not 0 <= lead < count:
        raise ValueError(f"lead shard must be between 0 and {count - 1}")
    cost = weights(files, platform)
    data = table()
    key = "windows" if platform.lower().startswith("win") else "linux"
    lead_cost = float(os.environ.get("LEAD_COST_SECONDS") or
                      data.get("measured_overhead", {}).get(key, {}).get("lead_steps_seconds", 0))
    shards: list[list[str]] = [[] for _ in range(count)]
    loads = [0.0] * count
    loads[lead] = lead_cost
    for name in sorted(files, key=lambda item: (-cost[item], item)):
        shard = min(range(count), key=lambda index: (loads[index], index))
        shards[shard].append(name)
        loads[shard] += cost[name]
    # Keep the long-standing invariant that an unfiltered shard runs at least one file. A lead shard with a large
    # fixed cost otherwise receives none; move the cheapest file from the fullest donor, deterministically.
    for empty in range(count):
        if shards[empty] or len(files) < count:
            continue
        donors = (index for index in range(count) if len(shards[index]) > 1)
        donor = max(donors, key=lambda index: (len(shards[index]), -index), default=None)
        if donor is None:
            continue
        name = min(shards[donor], key=lambda item: (cost[item], item))
        shards[donor].remove(name)
        shards[empty].append(name)
        loads[donor] -= cost[name]
        loads[empty] += cost[name]
    return shards


def main() -> int:
    try:
        count = int(os.environ.get("SHARDS", "1"))
        shard = int(os.environ.get("SHARD", "0"))
        platform = os.environ.get("RUNNER_OS") or sys.platform
        lead = int(os.environ.get("LEAD_SHARD_INDEX", "0"))
        shards = assign(sys.stdin.read().splitlines(), count, platform, lead)
        if not 0 <= shard < len(shards):
            raise ValueError(f"shard must be between 0 and {len(shards) - 1}")
        for name in shards[shard]:
            print(name)
        return 0
    except (OSError, TypeError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(f"::error::{error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
