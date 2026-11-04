"""The stress harness's rules, checked with made-up reports. Nothing is published."""

import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from ci_publish import prepare as prepare_publication
from download import require_release, verify_download
from merge import merge
from operations import OPERATIONS, TIERS
from publish import upload, validate
from report import percentile, summarize, write
from run import exit_code

TAG = "1.2.3"
REVISION = "a" * 40
BINARY = "b" * 64


def case(key, tier, samples=3, status="passed"):
    results = [
        dict(status="passed", total_ms=float(index + 1))
        if status == "passed"
        else dict(status="failed", reason="did not finish")
        for index in range(samples)
    ]
    return dict(
        command_id=key,
        name=OPERATIONS[key],
        tier=tier,
        status=status,
        reason="" if status == "passed" else "did not finish",
        samples=results,
        stats=summarize(results),
    )


def worker(tier):
    return dict(
        schema_version=1,
        version=TAG,
        source_revision=REVISION,
        binary_sha256=BINARY,
        release_artifact=dict(tag=TAG, source_revision=REVISION, binary_sha256=BINARY),
        samples_per_case=3,
        inventory_count=len(OPERATIONS),
        selected_command_count=len(OPERATIONS),
        tiers=[tier],
        partial=True,
        coverage_complete=True,
        started_at="2026-01-01T00:00:00+00:00",
        finished_at="2026-01-01T00:01:00+00:00",
        environment=dict(platform="Ubuntu", cpu="test", rendering="software"),
        fixtures=[dict(tier=tier, width=10, height=10, marks=1, live_verified=True)],
        cases=[case(key, tier) for key in OPERATIONS],
    )


def complete():
    return merge([worker(tier) for tier in TIERS])


class StressTests(unittest.TestCase):
    def test_merge_requires_every_tier_once_from_one_binary(self):
        self.assertEqual(complete()["tiers"], list(TIERS))
        with self.assertRaisesRegex(ValueError, "four tier"):
            merge([worker("small")])
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            merge([worker("small")] * 4)
        other = [worker(tier) for tier in TIERS]
        other[2]["binary_sha256"] = "c" * 64
        with self.assertRaisesRegex(ValueError, "identity differs"):
            merge(other)

    def test_a_complete_report_passes_validation(self):
        validate(complete(), TAG, REVISION, OPERATIONS)

    def test_publication_rejects_missing_duplicate_mismatched_and_partial_reports(self):
        missing = complete()
        missing["cases"].pop()
        with self.assertRaisesRegex(ValueError, "coverage"):
            validate(missing, TAG, REVISION, OPERATIONS)
        duplicate = complete()
        duplicate["cases"].append(copy.deepcopy(duplicate["cases"][0]))
        with self.assertRaisesRegex(ValueError, "coverage"):
            validate(duplicate, TAG, REVISION, OPERATIONS)
        with self.assertRaisesRegex(ValueError, "mismatch"):
            validate(complete(), "9.9.9", REVISION, OPERATIONS)
        forged = complete()
        forged["release_artifact"]["binary_sha256"] = "d" * 64
        with self.assertRaisesRegex(ValueError, "verified same-tag"):
            validate(forged, TAG, REVISION, OPERATIONS)
        partial = complete()
        partial["partial"] = True
        with self.assertRaisesRegex(ValueError, "Partial"):
            validate(partial, TAG, REVISION, OPERATIONS)
        unverified = complete()
        unverified["fixtures"][0]["live_verified"] = False
        with self.assertRaisesRegex(ValueError, "picture size"):
            validate(unverified, TAG, REVISION, OPERATIONS)

    def test_a_passing_case_needs_all_its_samples(self):
        report = complete()
        report["cases"][0]["samples"].pop()
        with self.assertRaisesRegex(ValueError, "successful samples"):
            validate(report, TAG, REVISION, OPERATIONS)

    def test_reports_keep_failures_visible(self):
        report = complete()
        report["cases"][0] = case(report["cases"][0]["command_id"], "small", status="failed")
        validate(report, TAG, REVISION, OPERATIONS)
        with tempfile.TemporaryDirectory() as temp:
            write(report, Path(temp))
            text = (Path(temp) / "performance.md").read_text()
            self.assertIn("## Failures", text)
            self.assertIn("did not finish", text)
            self.assertIn("failed", (Path(temp) / "performance.csv").read_text())
            self.assertIn("median_ms", (Path(temp) / "performance.csv").read_text())

    def test_completed_runs_never_fail_on_measurement_outcomes(self):
        report = worker("small")
        report["cases"][0] = case("redraw", "small", status="failed")
        self.assertEqual(exit_code(report), 0)
        report["coverage_complete"] = False
        self.assertEqual(exit_code(report), 1)

    def test_statistics_use_successful_samples_and_nearest_rank_percentiles(self):
        stats = summarize(
            [
                dict(status="passed", total_ms=1.0),
                dict(status="failed", reason="x"),
                dict(status="passed", total_ms=3.0),
            ]
        )
        self.assertEqual(stats, dict(median=2.0, p95=3.0, maximum=3.0))
        self.assertIsNone(summarize([dict(status="failed", reason="x")]))
        self.assertEqual(percentile([1, 2, 3, 4], 0.5), 2)

    def write_workers(self, directory, reports):
        for tier, report in reports.items():
            folder = directory / ("performance-linux-x86_64-" + tier)
            folder.mkdir(parents=True)
            (folder / "performance.json").write_text(
                report if isinstance(report, str) else json.dumps(report)
            )
            (folder / "runner.log").write_text("worker log")

    def test_ci_publishes_a_full_report_with_all_diagnostics(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self.write_workers(root / "in", {tier: worker(tier) for tier in TIERS})
            files = prepare_publication(root / "in", root / "out", TAG, REVISION, OPERATIONS)
            self.assertEqual(len(files), 4)
            result = json.loads((root / "out/performance.json").read_text())
            self.assertTrue(result["coverage_complete"])
            with zipfile.ZipFile(root / "out/performance-diagnostics.zip") as bundle:
                self.assertIn("workers/performance-linux-x86_64-small/runner.log", bundle.namelist())

    def test_ci_marks_interrupted_runs_as_incomplete_instead_of_measured(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self.write_workers(root / "in", {"small": worker("small"), "high": "{not json"})
            prepare_publication(root / "in", root / "out", TAG, REVISION, OPERATIONS)
            result = json.loads((root / "out/performance.json").read_text())
            self.assertEqual(result["report_kind"], "incomplete_diagnostics")
            self.assertFalse(result["coverage_complete"])
            self.assertIn("Incomplete run", (root / "out/performance.md").read_text())

    def test_missing_release_binary_fails_before_any_download(self):
        release = dict(tagName=TAG, isDraft=False, assets=[])
        with patch("download.subprocess.check_output", return_value=json.dumps(release)):
            with self.assertRaisesRegex(ValueError, "Missing same-tag release binary"):
                require_release("owner/repo", TAG, "x86_64-unknown-linux-gnu")

    def test_upload_refuses_missing_reports(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaisesRegex(ValueError, "missing"):
                upload("owner/repo", TAG, [Path(temp) / "absent.md"])

    def test_release_archive_checksum_failure_prevents_extraction(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / "a.tar.gz"
            archive.write_bytes(b"not the promised bytes")
            checksum = root / "a.tar.gz.sha256"
            checksum.write_text(hashlib.sha256(b"something else").hexdigest() + "  a.tar.gz\n")
            with self.assertRaisesRegex(ValueError, "checksum"):
                verify_download(archive, checksum, TAG, REVISION, root / "out", "x86_64-unknown-linux-gnu")
            self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
