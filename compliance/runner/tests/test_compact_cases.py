"""Compact preparation keeps the ordinary parser, policy and handoff checks."""
from dataclasses import replace
import multiprocessing
import shutil
import unittest
from unittest import mock

import test_prepared_cases
from mtg_compliance import corpus
from mtg_compliance.case_preparation import PreparedCaseRecord, _read_case, prepare_cases
from mtg_compliance.syntax import Limits


class CompactCasesTests(test_prepared_cases.PreparedCasesTests):
    def setUp(self):
        super().setUp()
        self.original = next(iter(self.cases.values()))
        compact = _read_case((self.root, self.input, self.limits))
        self.assertIsInstance(compact, PreparedCaseRecord)
        self.cases = {compact.case_id: compact}
        self.prepared = corpus.PreparedCases(self.root, self.limits, {self.input: compact})
        self.compact = compact

    def test_every_policy_matches_the_ordinary_typed_rewrite(self):
        for checkpoint in ("none", "final"):
            for replay in ("none", "final"):
                policy = corpus.ExecutionPolicy(checkpoint=checkpoint, replay=replay)
                expected = corpus.apply_execution_policy(self.original, policy, self.limits)
                with mock.patch.object(corpus, "_parse_case", side_effect=AssertionError("reparsed")):
                    actual = corpus.apply_execution_policy(self.compact, policy, self.limits)
                self.assertEqual(actual.source, expected.source)
                self.assertEqual(actual.input_header, expected.input_header)
                self.assertEqual(actual.expected_document, expected.expected_document)
                self.assertEqual((actual.tags, actual.covers), (expected.tags, expected.covers))
                self.assertFalse(hasattr(actual, "input_document"))

    def test_chained_policies_and_new_limits_use_the_current_input(self):
        actual, expected = self.compact, self.original
        for policy in (corpus.ExecutionPolicy(checkpoint="final"),
                       corpus.ExecutionPolicy(replay="final"),
                       corpus.ExecutionPolicy(checkpoint="final", replay="final")):
            actual = corpus.apply_execution_policy(actual, policy, self.limits)
            expected = corpus.apply_execution_policy(expected, policy, self.limits)
            self.assertEqual(actual.source, expected.source)
        with self.assertRaisesRegex(corpus.CorpusError, "statement count"):
            corpus.apply_execution_policy(self.compact, corpus.ExecutionPolicy(checkpoint="final"),
                                          replace(self.limits, statements=0))

    def test_policy_bound_failures_are_deferred_until_that_policy_is_selected(self):
        limits = replace(self.limits, input_bytes=len(self.original.source))
        compact = _read_case((self.root, self.input, limits))
        self.assertIsInstance(compact, PreparedCaseRecord)
        self.assertIs(corpus.apply_execution_policy(compact, corpus.ExecutionPolicy(), limits), compact)
        policy = corpus.ExecutionPolicy(checkpoint="final", replay="final")
        with self.assertRaises(corpus.CorpusError) as expected:
            corpus.apply_execution_policy(self.original, policy, limits)
        with self.assertRaises(corpus.CorpusError) as actual:
            corpus.apply_execution_policy(compact, policy, limits)
        self.assertEqual(str(actual.exception), str(expected.exception))

    def test_rewrite_unicode_errors_remain_deferred_and_keep_their_type(self):
        for escaped in (r"e\u0301", r"\ud800"):
            with self.subTest(escaped=escaped):
                self.input.write_text(self.original.source.decode().replace(
                    'rules = "', f'rules = "{escaped}', 1))
                compact, = prepare_cases(self.root, [self.input], self.limits, 2)
                self.assertIsInstance(compact, PreparedCaseRecord)
                plain = corpus._load_cases(self.root, self.limits)[self.original.case_id]
                policy = corpus.ExecutionPolicy(replay="final")
                with self.assertRaises((corpus.CorpusError, UnicodeError)) as expected:
                    corpus.apply_execution_policy(plain, policy, self.limits)
                with self.assertRaises(type(expected.exception)) as actual:
                    corpus.apply_execution_policy(compact, policy, self.limits)
                self.assertEqual(str(actual.exception), str(expected.exception))

    def test_real_pool_preserves_cases_failure_order_and_child_cleanup(self):
        source = self.input.read_text()
        paths = []
        for index in range(256):
            path = self.input.with_name(f"{index:03}.mtg")
            path.write_text(source.replace(self.original.case_id, f"foundation.life.copy_{index}"))
            shutil.copyfile(self.input.with_suffix(".check"), path.with_suffix(".check"))
            paths.append(path)
        prior_children = {child.pid for child in multiprocessing.active_children()}
        cases = corpus._load_cases(self.root, self.limits, compact_workers=2)
        self.assertEqual(len(cases), 257)
        self.assertTrue(all(isinstance(case, PreparedCaseRecord) for case in cases.values()))
        ordinary = corpus._load_cases(self.root, self.limits)
        policy = corpus.ExecutionPolicy(checkpoint="final", replay="final")
        for case_id, case in cases.items():
            self.assertEqual(case.input_header, ordinary[case_id].input_header)
            self.assertEqual(corpus.apply_execution_policy(case, policy, self.limits).source,
                             corpus.apply_execution_policy(ordinary[case_id], policy, self.limits).source)
        paths[1].write_text(paths[0].read_text())
        paths[-1].with_suffix(".check").unlink()
        with self.assertRaisesRegex(corpus.CorpusError, "duplicate case id"):
            corpus._load_cases(self.root, self.limits, compact_workers=2)
        self.assertEqual({child.pid for child in multiprocessing.active_children()}, prior_children)


if __name__ == "__main__":
    unittest.main()
