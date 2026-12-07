from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from mtg_compliance.cli import _select, _select_increment, main
from mtg_compliance.messages import ExpectedResult
from mtg_compliance.corpus import CorpusError, Suite


class IncrementSelectionTests(unittest.TestCase):
    def setUp(self) -> None:
        root = Path("/corpus")
        self.ids = ("foundation.cost", "set.ATQ.token", "set.ARN.coin")
        self.suite = Suite("all", "comprehensive", root, self.ids)
        self.corpus = SimpleNamespace(
            root=root,
            cases={
                case: SimpleNamespace(input_path=root / f"cases/{case}.mtg", tags=())
                for case in self.ids
            },
            suite=lambda name: self.suite,
        )

    def test_union_deduplicates_in_suite_order_and_keeps_exact_evidence(self) -> None:
        selected = _select_increment(
            self.corpus, self.suite, ["set.*", "set.ATQ.*"], [self.ids[0], self.ids[1]]
        )
        self.assertEqual(selected.case_ids, self.ids)

    def test_literal_fallback_and_path_filters_use_the_existing_selector(self) -> None:
        stderr = StringIO()
        with redirect_stderr(stderr):
            selected = _select_increment(
                self.corpus, self.suite, ["ATQ.token", "cases/set.ARN.*"], []
            )
        self.assertEqual(selected.case_ids, self.ids[1:])
        self.assertIn("Expanded compliance filter", stderr.getvalue())

    def test_each_filter_must_match_even_when_other_evidence_passes(self) -> None:
        for pattern in ("missing", "missing*", "missing?", "missing[abc]"):
            with self.subTest(pattern=pattern), self.assertRaisesRegex(CorpusError, "no cases"):
                _select_increment(self.corpus, self.suite, ["set.*", pattern], [self.ids[0]])

    def test_exact_evidence_never_uses_substring_fallback(self) -> None:
        with self.assertRaisesRegex(CorpusError, "not in suite"):
            _select_increment(self.corpus, self.suite, ["set.*"], ["ATQ.token"])
        with self.assertRaisesRegex(CorpusError, "requires"):
            _select_increment(self.corpus, self.suite, [], [])

    def test_cli_validates_pending_cases_once_and_needs_no_adapter(self) -> None:
        output = StringIO()
        with patch("mtg_compliance.cli.check_corpus", return_value=(self.corpus, [])) as check:
            with redirect_stdout(output):
                result = main([
                    "--root", str(self.corpus.root), "--pending-set-case", self.ids[1],
                    "select", "all", "--case", self.ids[0],
                    "--filter", "set.ATQ.*", "--filter", "set.ARN.*",
                ])
        self.assertEqual(result, 0)
        self.assertEqual(output.getvalue().splitlines(), list(self.ids))
        check.assert_called_once_with(self.corpus.root, frozenset([self.ids[1]]), None)

    def test_positive_selection_uses_typed_expectations_and_preserves_other_filters(self) -> None:
        for index, case in enumerate(self.corpus.cases.values()):
            case.expected_document = SimpleNamespace(result=ExpectedResult.LEGAL if index != 1
                                                    else ExpectedResult.ILLEGAL)
        args = SimpleNamespace(filter=None, case_ids=[], tag=[], legal_only=True, shard=None, repeat=1)
        self.assertEqual(_select(self.corpus, self.suite, args).case_ids, (self.ids[0], self.ids[2]))
        args.case_ids = [self.ids[1], self.ids[2]]
        self.assertEqual(_select(self.corpus, self.suite, args).case_ids, (self.ids[2],))
        args.legal_only = False
        self.assertEqual(_select(self.corpus, self.suite, args).case_ids, (self.ids[1], self.ids[2]))

    def test_cli_cannot_select_cases_from_an_invalid_corpus(self) -> None:
        with patch("mtg_compliance.cli.check_corpus", return_value=(None, ["invalid pending case"])):
            with redirect_stderr(StringIO()):
                self.assertEqual(main(["select", "all", "--filter", "*"]), 2)
