"""A generation-to-validation handoff never bypasses input or corpus checks."""
from dataclasses import replace
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest import mock

from mtg_compliance import corpus
from mtg_compliance.syntax import Limits

ROOT = Path(__file__).resolve().parents[2]
RELATIVE = Path("cases/foundation/01-life/bolt-damages-player.mtg")


class PreparedCasesTests(unittest.TestCase):
    def setUp(self):
        self.directory = self.enterContext(tempfile.TemporaryDirectory())
        self.root = Path(self.directory) / "compliance"
        self.input = self.root / RELATIVE
        self.input.parent.mkdir(parents=True)
        for suffix in (".mtg", ".check"):
            shutil.copyfile((ROOT / RELATIVE).with_suffix(suffix), self.input.with_suffix(suffix))
        self.limits = Limits()
        self.cases = corpus._load_cases(self.root, self.limits)
        self.prepared = corpus.PreparedCases(
            self.root, self.limits, {case.input_path: case for case in self.cases.values()})

    def test_handoff_does_not_depend_on_the_bounded_parse_cache(self):
        with mock.patch.object(corpus, "_parse_case", side_effect=AssertionError("reparsed")):
            actual = corpus._load_cases(self.root, self.limits, self.prepared)
        self.assertEqual(actual, self.cases)
        self.assertIs(next(iter(actual.values())), next(iter(self.cases.values())))

    def test_changed_input_or_expectation_is_parsed_again(self):
        for path, before, after in ((self.input, "life = 20", "life = 21"),
                                    (self.input.with_suffix(".check"), "life = 17", "life = 18")):
            with self.subTest(path=path):
                original = path.read_text()
                path.write_text(original.replace(before, after))
                with mock.patch.object(corpus, "_parse_case", wraps=corpus._parse_case) as parse:
                    actual = corpus._load_cases(self.root, self.limits, self.prepared)
                self.assertEqual(parse.call_count, 1)
                self.assertNotEqual(actual, self.cases)
                path.write_text(original)

    def test_new_limits_and_new_root_cannot_reuse_prior_validation(self):
        with self.assertRaisesRegex(corpus.CorpusError, "statement count"):
            corpus._load_cases(self.root, replace(self.limits, statements=0), self.prepared)
        moved = Path(self.directory) / "moved"
        shutil.copytree(self.root, moved)
        with mock.patch.object(corpus, "_parse_case", wraps=corpus._parse_case) as parse:
            actual = corpus._load_cases(moved, self.limits, self.prepared)
        self.assertEqual(parse.call_count, 1)
        case = next(iter(actual.values()))
        self.assertEqual(case.input_document.statements[0].span.source, str(moved / RELATIVE))

    def test_handoff_still_checks_missing_malformed_or_unpaired_inputs(self):
        expected = self.input.with_suffix(".check")
        original = expected.read_bytes()
        expected.unlink()
        with self.assertRaisesRegex(corpus.CorpusError, "missing expected"):
            corpus._load_cases(self.root, self.limits, self.prepared)
        expected.write_bytes(b"this is not an expectation;")
        with self.assertRaises(corpus.CorpusError):
            corpus._load_cases(self.root, self.limits, self.prepared)
        expected.write_bytes(original)
        extra = self.input.with_name("orphan.check")
        extra.write_bytes(original)
        with self.assertRaisesRegex(corpus.CorpusError, "has no input"):
            corpus._load_cases(self.root, self.limits, self.prepared)
        extra.unlink()
        extra = self.input.with_suffix(".out")
        extra.write_bytes(original)
        with self.assertRaisesRegex(corpus.CorpusError, "legacy"):
            corpus._load_cases(self.root, self.limits, self.prepared)

    def test_new_files_are_not_hidden_by_the_handoff(self):
        fresh = self.input.with_name("new.mtg")
        fresh.write_text(self.input.read_text().replace(
            "foundation.life.bolt_damages_player", "foundation.life.fresh"))
        shutil.copyfile(self.input.with_suffix(".check"), fresh.with_suffix(".check"))
        actual = corpus._load_cases(self.root, self.limits, self.prepared)
        self.assertEqual(len(actual), 2)
        fresh.write_text(self.input.read_text())
        with self.assertRaisesRegex(corpus.CorpusError, "duplicate case id"):
            corpus._load_cases(self.root, self.limits, self.prepared)


if __name__ == "__main__":
    unittest.main()
