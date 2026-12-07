from dataclasses import replace
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace
import sys
import threading
import unittest
from unittest.mock import patch

from mtg_compliance.check_format import deserialize_check
from mtg_compliance.corpus import Suite
from mtg_compliance.executor import ExecutionConfig, _BatchProcess
from mtg_compliance.paired_executor import run_paired_suite
from mtg_compliance.protocol import ResultFrame
from mtg_compliance.syntax import Limits
from test_executor import synthetic, FAKE


class PairedExecutorTests(unittest.TestCase):
    def setUp(self):
        legal = synthetic("fake.legal")
        illegal = synthetic("fake.illegal")
        illegal = replace(illegal, expected_source=b"illegal;\n",
                          expected_document=deserialize_check(b"illegal;\n", "illegal.check"))
        self.corpus = SimpleNamespace(cases={c.case_id: c for c in (legal, illegal)}, limits=Limits(),
            manifest={"adapter_protocol": 2, "rules_release": "mcr-2026-08-07",
                      "oracle_release": "oracle-2026-08-22",
                      "limits": {"diagnostic_bytes": 1024, "header_bytes": 4096,
                                 "metadata_bytes": 65536, "observation_bytes": 1048576}})
        self.suite = Suite("paired", "foundation", Path("paired.conf"), tuple(self.corpus.cases))
        self.config = ExecutionConfig((sys.executable, str(FAKE)), 1, "batch", 2, recycle_cases=2)

    def test_real_frames_keep_both_results_and_cpu_clocks_through_recycling(self):
        native, recipient = run_paired_suite(self.corpus, self.suite, self.config)
        for results in (native, recipient):
            self.assertEqual({r.case_id for r in results}, set(self.corpus.cases))
            self.assertTrue(all(r.passed for r in results))
            self.assertEqual({r.clock for r in results}, {"process-cpu"})
            self.assertEqual(sorted(r.result_code for r in results), [0, 1])

    def test_crash_restarts_for_other_boundary_and_subsequent_case(self):
        crash = synthetic("fake.crash")
        self.corpus.cases[crash.case_id] = crash
        suite = replace(self.suite, case_ids=(crash.case_id, "fake.legal"))
        for results in run_paired_suite(self.corpus, suite, self.config):
            by_id = {r.case_id: r for r in results}
            self.assertFalse(by_id[crash.case_id].passed)
            self.assertTrue(by_id["fake.legal"].passed)

    def test_abort_joins_reader_when_a_late_result_fills_the_mailbox(self):
        eof_seen = threading.Event()

        class ClosedAdapterOutput(BytesIO):
            def read(self, *args):
                eof_seen.set()
                return super().read(*args)

        worker = _BatchProcess(self.corpus, self.config)
        worker.process = SimpleNamespace(
            stdin=BytesIO(), stdout=ClosedAdapterOutput(), poll=lambda: 0,
        )
        worker.frames.put_nowait(ResultFrame(0, 1, b""))
        worker.reader = threading.Thread(target=worker._read_frames, daemon=True)
        worker.reader.start()
        self.assertTrue(eof_seen.wait(1))
        stopped = threading.Event()

        def abort():
            worker.abort()
            stopped.set()

        shutdown = threading.Thread(target=abort, daemon=True)
        shutdown.start()
        try:
            self.assertTrue(stopped.wait(1), "abort hung joining the batch reader")
        finally:
            # On regression, unblock the reader so the test itself cannot hang.
            worker.frames.get_nowait()
            shutdown.join(1)

    def test_unnegotiated_adapters_retain_separate_boundary_commands(self):
        with patch("mtg_compliance.paired_executor.adapter_capabilities", return_value={}), \
                patch("mtg_compliance.paired_executor.run_suite", side_effect=[["native"], ["recipient"]]) as run:
            self.assertEqual(run_paired_suite(self.corpus, self.suite, self.config),
                             (["native"], ["recipient"]))
        self.assertEqual(run.call_args_list[0].args[2].command, self.config.command)
        self.assertEqual(run.call_args_list[1].args[2].command, (*self.config.command, "--player-view"))
