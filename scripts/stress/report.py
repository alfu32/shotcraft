"""Publish the same complete coverage ledger as JSON, CSV and readable Markdown."""

import csv
import io
import json
import math
import statistics
from collections import Counter


def percentile(values, p):
    values = sorted(values)
    return values[max(0, math.ceil(len(values) * p) - 1)] if values else None


def summarize(samples):
    values = [s["total_ms"] for s in samples if s["status"] == "passed"]
    if not values:
        return None
    return dict(
        median=statistics.median(values),
        p95=percentile(values, 0.95),
        maximum=max(values),
    )


def render(report):
    counts = Counter(r["status"] for r in report["cases"])
    lines = [
        f"# Shotcraft performance — {report['version']}",
        "",
        *(
            [f"[Workflow and diagnostic artifacts]({report['workflow_url']})", ""]
            if report.get("workflow_url")
            else []
        ),
        f"Source revision: `{report.get('source_revision', 'unknown')}` · Binary SHA-256: `{report['binary_sha256']}`",
        "",
        f"Environment: {report['environment']['platform']} · {report['environment']['cpu']} · {report['environment']['rendering']}",
        f"Samples per operation and tier: **{report['samples_per_case']}** · Started: {report['started_at']}",
        "",
        f"Coverage: **{len(report['cases'])} cases** — "
        + ", ".join(f"{v} {k}" for k, v in sorted(counts.items())),
        "",
        "## What is measured",
        "",
        *[note + "\n" for note in report.get("qualification_notes", [])],
        "The released program's own drawing work on a made-up picture of each size with the "
        "listed number of marks, plus starting the app in a private software-rendered display. "
        "These are observations, not portable guarantees; compare only runs on similar machines.",
        "",
        "## Picture tiers",
        "",
        "| Tier | Width | Height | Marks |",
        "| --- | ---: | ---: | ---: |",
    ]
    for f in report["fixtures"]:
        lines.append(f"| {f['tier']} | {f['width']:,} | {f['height']:,} | {f['marks']:,} |")
    lines += [
        "",
        "## Median time in milliseconds",
        "",
        "| Operation | " + " | ".join(report["tiers"]) + " |",
        "| --- | " + " | ".join("---:" for _ in report["tiers"]) + " |",
    ]
    lookup = {(r["command_id"], r["tier"]): r for r in report["cases"]}
    names = {r["command_id"]: r["name"] for r in report["cases"]}
    for key in sorted(names):
        values = []
        for tier in report["tiers"]:
            r = lookup.get((key, tier))
            if r is None:
                values.append("**MISSING**")
            elif r["status"] == "passed" and r["stats"]:
                values.append(f"{r['stats']['median']:.3f}")
            else:
                values.append(r["status"])
        lines.append(f"| {names[key]} (`{key}`) | " + " | ".join(values) + " |")
    failures = [r for r in report["cases"] if r["status"] != "passed"]
    if failures:
        lines += ["", "## Failures", ""]
        for r in failures:
            lines.append(
                f"- `{r['command_id']}` / {r['tier']}: {r.get('reason', '').replace(chr(10), ' ')[:1200]}"
            )
    return "\n".join(lines) + "\n"


def write(report, directory):
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "performance.json").write_text(
        json.dumps(report, indent=2, allow_nan=False) + "\n"
    )
    (directory / "performance.md").write_text(render(report))
    stream = io.StringIO(newline="")
    columns = ["command_id", "name", "tier", "status", "reason", "samples", "median_ms", "p95_ms", "maximum_ms"]
    writer = csv.DictWriter(stream, columns, lineterminator="\n")
    writer.writeheader()
    for case in report["cases"]:
        row = {key: case.get(key, "") for key in columns[:5]}
        row["samples"] = len(case["samples"])
        if case.get("stats"):
            for stat, value in case["stats"].items():
                row[f"{stat}_ms"] = f"{value:.6f}"
        writer.writerow(row)
    (directory / "performance.csv").write_text(stream.getvalue())
