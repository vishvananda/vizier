from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from mtg_compliance.cli import main
from mtg_compliance.corpus import Suite


class PairedExecutionTests(unittest.TestCase):
    def run_pair(self, outcomes=(True, True), extra=()):
        suite = Suite("all", "comprehensive", Path("/corpus"), ("legal", "illegal"))
        corpus = SimpleNamespace(suite=lambda name: suite)
        with patch("mtg_compliance.cli.check_corpus", return_value=(corpus, [])) as check, \
                patch("mtg_compliance.cli.run_suite", side_effect=[
                    [SimpleNamespace(passed=value)] for value in outcomes
                ]) as run, \
                patch("mtg_compliance.cli.run_paired_suite", return_value=tuple(
                    [SimpleNamespace(passed=value)] for value in outcomes
                )) as paired, \
                patch("mtg_compliance.cli._record_results") as record, \
                redirect_stderr(StringIO()):
            status = main(["test", "all", "--adapter", "adapter", "--jobs", "2",
                           "--json-report", "native.json", "--also-player-view-report",
                           "recipient.json", *extra])
        check.assert_called_once()
        return status, corpus, suite, run, paired, record

    def test_both_boundaries_share_corpus_and_preserve_complete_selection(self):
        status, corpus, suite, run, paired, record = self.run_pair()
        self.assertEqual(status, 0)
        run.assert_not_called()
        paired.assert_called_once()
        self.assertIs(paired.call_args.args[0], corpus)
        self.assertEqual(paired.call_args.args[1].case_ids, suite.case_ids)
        self.assertEqual(paired.call_args.args[2].jobs, 2)
        self.assertEqual(paired.call_args.args[2].command, ("adapter",))
        self.assertEqual([call.args[1:] for call in record.call_args_list],
                         [(Path("native.json"), "native"), (Path("recipient.json"), "player-view")])

    def test_either_boundary_failure_fails_the_run_without_skipping_other_boundary(self):
        for outcomes in ((False, True), (True, False)):
            with self.subTest(outcomes=outcomes):
                status, _, _, run, paired, _ = self.run_pair(outcomes)
                self.assertEqual(status, 1)
                paired.assert_called_once()

    def test_fail_fast_stops_at_first_case_failure(self):
        status, _, _, run, paired, record = self.run_pair((False,), ("--fail-fast",))
        self.assertEqual(status, 1)
        self.assertEqual(run.call_count, 1)
        self.assertEqual(run.call_args.args[1].case_ids, ("legal",))
        self.assertEqual(record.call_args.args[2], "native")

    def test_a_player_view_adapter_command_records_that_boundary(self):
        suite = Suite("all", "comprehensive", Path("/corpus"), ("legal",))
        corpus = SimpleNamespace(suite=lambda name: suite)
        with patch("mtg_compliance.cli.check_corpus", return_value=(corpus, [])), \
                patch("mtg_compliance.cli.run_suite", return_value=[SimpleNamespace(passed=True)]), \
                patch("mtg_compliance.cli._record_results") as record, \
                redirect_stderr(StringIO()):
            status = main(["test", "all", "--adapter", "adapter", "--adapter-arg=--player-view"])
        self.assertEqual(status, 0)
        self.assertEqual(record.call_args.args[2], "player-view")

    def test_rejects_duplicate_reports_and_recipient_first_command(self):
        for extra in (("--json-report", "recipient.json"),
                      ("--adapter-arg=--player-view",)):
            with self.subTest(extra=extra):
                status, _, _, run, paired, record = self.run_pair(extra=extra)
                self.assertEqual(status, 2)
                run.assert_not_called()
                paired.assert_not_called()
                record.assert_not_called()
