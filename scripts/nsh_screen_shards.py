#!/usr/bin/env python3
"""Assign nsh screen-test files to shards by the measured times in nsh_screen_test_times.json.

Reads one file path per line on stdin and writes the paths for SHARD (default 0). Unknown files use the table's
fallback time; ties and unknown files are ordered by ordinal path, so the cut is deterministic.
"""

from __future__ import annotations

import json
import math
import os
import sys
from pathlib import Path

TABLE_NAME = "scripts/nsh_screen_test_times.json"


def clean(path: str) -> str:
    return path.strip().removeprefix("./").replace("\\", "/")


def table_error(message: object) -> ValueError:
    return ValueError(f"{TABLE_NAME}: {message}")


def positive(value: object, name: str) -> float:
    try:
        number = float(value)
    except (TypeError, ValueError) as error:
        raise table_error(f"{name} is not a number") from error
    if not math.isfinite(number) or number <= 0:
        raise table_error(f"{name} is not a positive finite number")
    return number


def table() -> dict:
    path = Path(__file__).with_name("nsh_screen_test_times.json")
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, TypeError, ValueError, json.JSONDecodeError) as error:
        raise table_error(error) from error


def weights(files: list[str], platform: str) -> dict[str, float]:
    data = table()
    if not isinstance(data, dict) or not isinstance(data.get("files"), dict) or not data["files"]:
        raise table_error("missing a nonempty files table")
    if "fallback_seconds" not in data:
        raise table_error("missing fallback_seconds")
    measured = data["files"]
    fallback = positive(data["fallback_seconds"], "fallback_seconds")
    key = "windows" if platform.lower().startswith("win") else "linux"
    for file_name, times in measured.items():
        if not isinstance(times, dict):
            raise table_error(f"{file_name} is not a platform table")
        for platform_name, value in times.items():
            positive(value, f"{file_name} {platform_name}")
    result = {}
    for name in files:
        times = measured.get(name, {})
        value = times.get(key)
        if value is None:
            value = times.get("linux")
        if value is None:
            value = times.get("windows")
        result[name] = positive(value if value is not None else fallback, name)
    return result


def fixed_lead_cost(data: dict, platform: str) -> float:
    override = os.environ.get("LEAD_COST_SECONDS")
    if override:
        try:
            value = float(override)
        except ValueError as error:
            raise ValueError("LEAD_COST_SECONDS is not a number") from error
        if not math.isfinite(value) or value < 0:
            raise ValueError("LEAD_COST_SECONDS is not a finite nonnegative number")
        return value
    key = "windows" if platform.lower().startswith("win") else "linux"
    return positive(data.get("measured_overhead", {}).get(key, {}).get("lead_steps_seconds", 0),
                    f"{key} lead_steps_seconds")


def assign(files: list[str], count: int, platform: str, lead: int = 0) -> list[list[str]]:
    files = sorted((clean(name) for name in files if clean(name)))
    if count < 1:
        raise ValueError("shard count must be positive")
    if not 0 <= lead < count:
        raise ValueError(f"lead shard must be between 0 and {count - 1}")
    cost = weights(files, platform)
    data = table()
    lead_cost = fixed_lead_cost(data, platform)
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
        shards = assign(sys.stdin.read().splitlines(), count, platform, 0)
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
