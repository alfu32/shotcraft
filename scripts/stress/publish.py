#!/usr/bin/env python3
"""Publish complete honest coverage, including failures, to its exact existing release."""

import argparse
import json
from pathlib import Path
import subprocess

from operations import OPERATIONS, TIERS

ROOT = Path(__file__).resolve().parents[2]


def upload(repo, tag, files):
    if not all(p.is_file() and p.stat().st_size for p in files):
        raise ValueError("Report asset is missing")
    subprocess.run(
        ["gh", "release", "upload", tag, "--repo", repo, "--clobber", *map(str, files)],
        check=True,
    )


def validate(report, tag, revision, inventory):
    if report["version"] != tag or report["source_revision"] != revision:
        raise ValueError("Report tag/source mismatch")
    artifact = report.get("release_artifact")
    if (
        not artifact
        or artifact["tag"] != tag
        or artifact["source_revision"] != revision
        or artifact["binary_sha256"] != report["binary_sha256"]
    ):
        raise ValueError("Report is not from the verified same-tag release binary")
    if report.get("partial") or report["tiers"] != list(TIERS):
        raise ValueError("Partial report cannot replace the release benchmark")
    fixtures = report.get("fixtures", [])
    if (
        len(fixtures) != len(TIERS)
        or {f["tier"] for f in fixtures} != set(report["tiers"])
        or any(not f.get("live_verified") for f in fixtures)
    ):
        raise ValueError("Every tier requires a verified picture size")
    pairs = [(c["command_id"], c["tier"]) for c in report["cases"]]
    expected = {(key, tier) for key in inventory for tier in report["tiers"]}
    if len(pairs) != len(set(pairs)) or set(pairs) != expected:
        raise ValueError("Missing or duplicate operation/tier coverage")
    if any(c["status"] not in ("passed", "failed") for c in report["cases"]):
        raise ValueError("Pending cases cannot be published")
    for c in report["cases"]:
        if c["status"] == "passed" and (
            len(c["samples"]) != report["samples_per_case"]
            or any(s["status"] != "passed" for s in c["samples"])
        ):
            raise ValueError("Passing case lacks complete successful samples")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", required=True)
    p.add_argument("--tag", required=True)
    p.add_argument("--source-revision", required=True)
    p.add_argument("--directory", required=True, type=Path)
    a = p.parse_args()
    report = json.loads((a.directory / "performance.json").read_text())
    validate(report, a.tag, a.source_revision, OPERATIONS)
    files = [
        a.directory / name
        for name in ("performance.md", "performance.csv", "performance.json")
    ]
    upload(a.repo, a.tag, files)


if __name__ == "__main__":
    main()
