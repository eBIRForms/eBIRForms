#!/usr/bin/env python3
"""Fail when this run's Blacksmith-labelled jobs are still queued ten minutes after the run started."""
import json
import os
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime

QUEUED_STATES = {"queued", "pending", "waiting"}
QUEUE_LIMIT_SECONDS = 10 * 60


def api_json(url: str, token: str):
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "X-GitHub-Api-Version": "2022-11-28",
        },
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.loads(response.read().decode("utf-8"))


def main() -> int:
    token = os.environ.get("GH_TOKEN", "")
    repo = os.environ.get("GH_REPO", "")
    run_id = os.environ.get("RUN_ID", "")
    if not token or not repo or not run_id:
        print("::error::GH_TOKEN, GH_REPO and RUN_ID are required", file=sys.stderr)
        return 2
    api = os.environ.get("GITHUB_API_URL", "https://api.github.com").rstrip("/")
    try:
        run = api_json(f"{api}/repos/{repo}/actions/runs/{run_id}", token)
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as error:
        print(f"::error::could not read workflow run {run_id}: {error}", file=sys.stderr)
        return 2

    try:
        created = datetime.fromisoformat(run["created_at"].replace("Z", "+00:00")).timestamp()
    except (KeyError, ValueError):
        created = time.time()
    deadline = created + QUEUE_LIMIT_SECONDS
    while time.time() < deadline:
        time.sleep(min(30, max(1, int(deadline - time.time()))))

    jobs = []
    page = 1
    while True:
        try:
            payload = api_json(f"{api}/repos/{repo}/actions/runs/{run_id}/jobs?per_page=100&page={page}", token)
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as error:
            print(f"::error::could not read jobs for workflow run {run_id}: {error}", file=sys.stderr)
            return 2
        batch = payload.get("jobs", [])
        jobs.extend(batch)
        if len(batch) < 100:
            break
        page += 1

    offenders = []
    for job in jobs:
        labels = job.get("labels") or []
        if job.get("status") in QUEUED_STATES and any(str(label).startswith("blacksmith-") for label in labels):
            offenders.append(job)

    if offenders:
        for job in offenders:
            print(
                f"::error::{job.get('name', 'unnamed job')} has been queued for over ten minutes "
                f"on labels {', '.join(job.get('labels') or [])}",
                file=sys.stderr,
            )
        return 1
    print("No Blacksmith-labelled job is still queued after ten minutes.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
