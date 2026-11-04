#!/usr/bin/env python3
"""Measure the released program on each picture tier. Slow or failing results are data."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import select
import shutil
import subprocess
import time

from operations import OPERATIONS, PICTURE_OPERATIONS, TIERS
from report import summarize, write

ROOT = Path(__file__).resolve().parents[2]


def exit_code(report):
    """Measurement outcomes are data; only an unfinished harness run is an error."""
    return 0 if report.get("coverage_complete") else 1


def cpu_name():
    text = Path("/proc/cpuinfo").read_text() if Path("/proc/cpuinfo").exists() else ""
    return next(
        (
            line.split(":", 1)[1].strip()
            for line in text.splitlines()
            if line.startswith("model name")
        ),
        platform.processor() or "unknown",
    )


def private_environment(work):
    """Never let a measurement reach the real desktop."""
    env = dict(os.environ)
    for key in ("WAYLAND_DISPLAY", "XDG_SESSION_TYPE", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(key, None)
    env.update(
        LIBGL_ALWAYS_SOFTWARE="1",
        HOME=str(work),
        XDG_CONFIG_HOME=str(work / "config"),
        XDG_CACHE_HOME=str(work / "cache"),
    )
    return env


class PrivateDisplay:
    def __init__(self, work):
        self.log = (work / "xvfb.log").open("w")
        read, write_end = os.pipe()
        self.server = subprocess.Popen(
            ["Xvfb", "-displayfd", str(write_end), "-screen", "0", "1400x900x24", "-ac", "-noreset"],
            pass_fds=(write_end,),
            stdout=self.log,
            stderr=self.log,
        )
        os.close(write_end)
        if not select.select([read], [], [], 20)[0]:
            self.close()
            raise RuntimeError("Private Xvfb did not start")
        self.display = ":" + os.read(read, 32).decode().strip()
        os.close(read)

    def close(self):
        self.server.terminate()
        self.server.wait(timeout=5)
        self.log.close()


def sample_picture_operations(binary, tier, env, timeout):
    """One process run: returns the fixture and one timing for each picture operation."""
    output = subprocess.check_output(
        [str(binary), "--benchmark", tier], env=env, text=True, timeout=timeout
    )
    return json.loads(output)


def sample_open_window(binary, env, work, display, timeout):
    picture = work / "window.png"
    if picture.exists():
        picture.unlink()
    started = time.monotonic()
    with (work / "app.log").open("a") as log:
        subprocess.run(
            [str(binary), "--screenshot", str(picture)],
            env=dict(env, DISPLAY=display),
            stdout=log,
            stderr=log,
            timeout=timeout,
            check=True,
        )
    elapsed = (time.monotonic() - started) * 1000
    if not picture.is_file() or not picture.stat().st_size:
        raise RuntimeError("No window picture was delivered")
    return elapsed


def measure_tier(binary, tier, samples, env, work, display, timeout):
    """Returns the fixture and cases. Every operation always gets a case."""
    fixture = None
    collected = {key: [] for key in OPERATIONS}
    for _ in range(samples):
        try:
            result = sample_picture_operations(binary, tier, env, timeout)
            fixture = dict(
                tier=tier,
                width=result["width"],
                height=result["height"],
                marks=result["marks"],
                live_verified=True,
            )
            for key in PICTURE_OPERATIONS:
                collected[key].append(dict(status="passed", total_ms=result["timings"][key]))
        except (subprocess.SubprocessError, OSError, ValueError, KeyError) as error:
            for key in PICTURE_OPERATIONS:
                collected[key].append(dict(status="failed", reason=str(error)))
        try:
            elapsed = sample_open_window(binary, env, work, display, timeout)
            collected["open_window"].append(dict(status="passed", total_ms=elapsed))
        except (subprocess.SubprocessError, OSError, RuntimeError) as error:
            collected["open_window"].append(dict(status="failed", reason=str(error)))
    cases = []
    for key, name in OPERATIONS.items():
        results = collected[key]
        failures = [s["reason"] for s in results if s["status"] != "passed"]
        cases.append(
            dict(
                command_id=key,
                name=name,
                tier=tier,
                status="failed" if failures else "passed",
                reason=failures[0] if failures else "",
                samples=results,
                stats=summarize(results),
            )
        )
    return fixture or dict(tier=tier, width=0, height=0, marks=0, live_verified=False), cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=ROOT / "target/stress-results")
    parser.add_argument("--tiers", nargs="+", choices=TIERS, default=list(TIERS))
    parser.add_argument("--samples", type=int, default=3)
    parser.add_argument("--timeout", type=float, default=90)
    parser.add_argument("--source-revision", default=None)
    parser.add_argument(
        "--artifact", type=Path, help="Verified release provenance from download.py"
    )
    args = parser.parse_args()
    if not 1 <= args.samples <= 100 or args.timeout <= 0:
        parser.error("positive timeout and 1..100 samples required")
    binary = args.binary.resolve()
    output = args.output.resolve()
    work = output / "work" / "-".join(args.tiers)
    work.mkdir(parents=True, exist_ok=True)
    if args.artifact:
        artifact = json.loads(args.artifact.read_text())
        binary_sha = artifact["binary_sha256"]
    else:
        # A concurrent build replaces the local executable, so measure a frozen copy.
        frozen = work / "shotcraft"
        shutil.copy2(binary, frozen)
        binary = frozen
        artifact = None
        binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()

    env = private_environment(work)
    version = subprocess.check_output([str(binary), "--version"], env=env, text=True).split()[-1]
    started = datetime.now(timezone.utc).isoformat()
    display = PrivateDisplay(work)
    fixtures, cases = [], []
    try:
        for tier in args.tiers:
            fixture, tier_cases = measure_tier(
                binary, tier, args.samples, env, work, display.display, args.timeout
            )
            fixtures.append(fixture)
            cases.extend(tier_cases)
    finally:
        display.close()

    report = dict(
        schema_version=1,
        version=version,
        source_revision=args.source_revision,
        binary_sha256=binary_sha,
        release_artifact=artifact,
        samples_per_case=args.samples,
        inventory_count=len(OPERATIONS),
        selected_command_count=len(OPERATIONS),
        tiers=list(args.tiers),
        partial=list(args.tiers) != list(TIERS),
        coverage_complete=len(cases) == len(OPERATIONS) * len(args.tiers),
        started_at=started,
        finished_at=datetime.now(timezone.utc).isoformat(),
        environment=dict(
            platform=platform.platform(),
            cpu=cpu_name(),
            rendering="Mesa software rendering in a private Xvfb display",
        ),
        fixtures=fixtures,
        cases=cases,
    )
    write(report, output)
    raise SystemExit(exit_code(report))


if __name__ == "__main__":
    main()
