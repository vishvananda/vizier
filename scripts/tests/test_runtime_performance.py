import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from scripts.runtime_performance import enrich_report, parse_args, parse_time_counters, time_command


TIME_OUTPUT = """\
real 0.57
user 0.46
sys 0.11
            17338368  maximum resident set size
                  53  page faults
                   7  voluntary context switches
                 602  involuntary context switches
          2620123580  instructions retired
          1169229647  cycles elapsed
             9461760  peak memory footprint
"""


class RuntimePerformanceTests(unittest.TestCase):
    def test_gnu_counters_convert_rss_without_fabricating_hardware_measurements(self) -> None:
        counters = parse_time_counters(
            "real 0.57\nuser 0.46\nsys 0.11\n16932 maximum resident set size KiB\n"
            "53 page faults\n7 voluntary context switches\n602 involuntary context switches\n",
            "linux",
        )
        self.assertEqual(counters["maximum_resident_set_size_bytes"], 16932 * 1024)
        self.assertEqual(counters["user_seconds"], 0.46)
        self.assertEqual(counters["page_faults"], 53)
        for name in ("instructions_retired", "cycles_elapsed", "instructions_per_cycle",
                     "peak_memory_footprint_bytes"):
            self.assertNotIn(name, counters)
            self.assertIn(name, counters["unavailable_measurements"])

    def test_time_flags_are_platform_specific(self) -> None:
        path = Path("/tmp/counters")
        command = ("harness", "--enforce-budgets")
        self.assertEqual(time_command(path, command, "darwin"),
                         ("/usr/bin/time", "-l", "-p", "-o", str(path), *command))
        linux = time_command(path, command, "linux")
        self.assertEqual(linux[1], "-f")
        self.assertIn("%M maximum resident set size KiB", linux[2])
        self.assertEqual(linux[3:], ("-o", str(path), *command))
        with self.assertRaises(ValueError):
            time_command(path, command, "unknown")

    def test_missing_process_measurements_still_fail(self) -> None:
        for output in ("real 1\nuser 1\nsys 0\n", "1024 maximum resident set size KiB\n"):
            with self.subTest(output=output), self.assertRaises(ValueError):
                parse_time_counters(output, "linux")
        with self.assertRaises(ValueError):
            parse_time_counters("real 1\nuser 1\nsys 0\n1024 maximum resident set size\n")

    def test_real_host_time_runs_process_and_preserves_failure(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            counters = Path(directory) / "time.txt"
            result = subprocess.run(time_command(counters, (sys.executable, "-c", "pass")),
                                    env={**os.environ, "LC_ALL": "C"}, check=True)
            self.assertEqual(result.returncode, 0)
            measured = parse_time_counters(counters.read_text(), sys.platform)
            self.assertGreater(measured["maximum_resident_set_size_bytes"], 0)
            result = subprocess.run(time_command(counters, (sys.executable, "-c", "raise SystemExit(7)")),
                                    env={**os.environ, "LC_ALL": "C"})
            self.assertEqual(result.returncode, 7)

    def test_source_provenance_uses_candidate_not_executor_checkout(self) -> None:
        candidate = Path("/candidate")
        options = parse_args(("--source-root", str(candidate)))
        self.assertEqual(options.source_root, candidate)
        with patch("scripts.runtime_performance.command_output", return_value="candidate") as output, \
             patch("scripts.runtime_performance.sha256_file", return_value="binary"), \
             patch("scripts.runtime_performance.sys.platform", "darwin"):
            report = {"artifact": {}}
            enrich_report(report, candidate / "harness", TIME_OUTPUT, candidate)
        self.assertTrue(all(call.args[1] == candidate for call in output.call_args_list))
        self.assertEqual(report["source"]["revision"], "candidate")

    def test_parses_darwin_hardware_and_memory_counters(self) -> None:
        counters = parse_time_counters(TIME_OUTPUT)

        self.assertEqual(counters["instructions_retired"], 2_620_123_580)
        self.assertEqual(counters["maximum_resident_set_size_bytes"], 17_338_368)
        self.assertEqual(counters["peak_memory_footprint_bytes"], 9_461_760)
        self.assertAlmostEqual(counters["instructions_per_cycle"], 2.2408, places=3)

    def test_rejects_nonpositive_sample_counts(self) -> None:
        with self.assertRaises(SystemExit):
            parse_args(("--query-samples", "0"))

    def test_parses_conditional_characteristics_workload(self) -> None:
        options = parse_args(("--workload", "l200-conditions", "--query-samples", "3"))
        self.assertEqual(options.workload, "l200-conditions")
        self.assertEqual(options.query_samples, 3)

    def test_candidate_cardpack_is_scoped_to_native_payment_workloads(self) -> None:
        options = parse_args(("--workload", "p32", "--payment-cardpack", "target/candidate.vzc"))
        self.assertEqual(str(options.payment_cardpack), "target/candidate.vzc")
        with self.assertRaises(SystemExit):
            parse_args(("--workload", "o2", "--payment-cardpack", "target/candidate.vzc"))


if __name__ == "__main__":
    unittest.main()
