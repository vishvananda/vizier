from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from mtg_compliance.cli import main


class CantripCommandTests(unittest.TestCase):
    def test_expected_difference_is_replayed_and_fails_closed_on_a_change(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            case = root / "difference.cantrip"
            original = b"[Actions]\n"
            expected_diagnostic = "line 1: known mismatch"
            reason = "The engines use different timing windows."
            expectations = root / "expected.json"
            expectations.write_text(json.dumps({case.name: {
                "sha256": hashlib.sha256(original).hexdigest(),
                "diagnostic": expected_diagnostic,
                "reason": reason,
            }}), encoding="utf-8")
            report = root / "report.json"
            args = ["test-cantrip", str(case), "--adapter", "dummy-adapter", "--allow-skips",
                    "--expected-differences", str(expectations), "--json-report", str(report)]

            examples = [
                (original, "FAIL", expected_diagnostic, "XFAIL", 0),
                (original, "PASS", None, "XPASS", 1),
                (original, "FAIL", "different failure", "FAIL", 1),
                (original, "SKIP", "unsupported", "FAIL", 1),
                (original + b"# changed\n", "FAIL", expected_diagnostic, "FAIL", 1),
            ]
            for content, observed, diagnostic, status, result in examples:
                with self.subTest(content=content, observed=observed, diagnostic=diagnostic):
                    case.write_bytes(content)

                    def adapter(command, **kwargs):
                        if command[1] == "--prepare-base":
                            return subprocess.CompletedProcess(command, 0, "", "")
                        record = {"path": str(case), "status": observed, "diagnostic": diagnostic}
                        return subprocess.CompletedProcess(command, 0, json.dumps(record), "")

                    with patch("mtg_compliance.cantrip.subprocess.run", side_effect=adapter), redirect_stdout(io.StringIO()):
                        self.assertEqual(main(args), result)
                    data = json.loads(report.read_text(encoding="utf-8"))
                    self.assertEqual(data["counts"], {status: 1})
                    self.assertEqual(data["results"][0]["observed_status"], observed)
                    self.assertEqual(data["results"][0]["observed_diagnostic"], diagnostic)
                    self.assertEqual(data["results"][0]["expected_difference"], reason)

    def test_manifest_and_paths_deduplicate_and_skips_fail_by_default(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            supported = root / "01 example.cantrip"
            unsupported = root / "02 example.cantrip"
            supported.touch()
            unsupported.touch()
            manifest = root / "selected.txt"
            manifest.write_text(f"{supported.name}\n{unsupported.name}\n")
            report = root / "report.json"
            args = [
                "test-cantrip", str(supported), "--manifest", str(manifest),
                "--adapter", "dummy-adapter", "--jobs", "2", "--json-report", str(report),
            ]

            def adapter(command, **kwargs):
                if command[1] == "--prepare-base":
                    Path(command[2]).touch()
                    return subprocess.CompletedProcess(command, 0, "", "")
                self.assertTrue(Path(kwargs["env"]["VIZIER_COMPLIANCE_PREPARED_BASE"]).is_file())
                self.assertEqual(len(command), 3)
                path = Path(command[2])
                skipped = path == unsupported.resolve()
                record = {
                    "path": str(path), "status": "SKIP" if skipped else "PASS",
                    "diagnostic": "unsupported interaction" if skipped else None,
                }
                return subprocess.CompletedProcess(command, 3 if skipped else 0, json.dumps(record), "")

            with patch("mtg_compliance.cantrip.subprocess.run", side_effect=adapter), redirect_stdout(io.StringIO()):
                self.assertEqual(main(args), 1)
                self.assertEqual(main([*args, "--allow-skips"]), 0)
            payload = json.loads(report.read_text())
            self.assertEqual(payload["boundary"], "player-view")
            self.assertEqual(payload["counts"], {"PASS": 1, "SKIP": 1})
            self.assertEqual(payload["results"][1]["diagnostic"], "unsupported interaction")

    def test_missing_adapter_case_is_an_error_even_with_skips_allowed(self):
        with TemporaryDirectory() as directory:
            case = Path(directory) / "absent.cantrip"
            case.touch()
            response = subprocess.CompletedProcess(["dummy-adapter"], 0, "", "")
            with (
                patch("mtg_compliance.cantrip.subprocess.run", return_value=response),
                redirect_stderr(io.StringIO()) as stderr,
            ):
                status = main(["test-cantrip", str(case), "--adapter", "dummy-adapter", "--allow-skips"])
            self.assertEqual(status, 3)
            self.assertIn("omitted 1 results", stderr.getvalue())
