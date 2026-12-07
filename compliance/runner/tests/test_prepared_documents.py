"""Prepared TOML still binds current paths/text and returns private values."""
import multiprocessing
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from mtg_compliance import corpus
from mtg_compliance.document_preparation import prepare_documents


class PreparedDocumentsTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.outputs = {
            "good.conf": '[[cards]]\nname = "Æther Guide"\ncases = ["one"]\n',
            "bad.conf": 'not a TOML assignment;',
            "tracker.md": 'not TOML, and must not be parsed',
        }
        for name, text in self.outputs.items():
            (self.root / name).write_text(text)
        prior = {child.pid for child in multiprocessing.active_children()}
        self.prepared = prepare_documents(self.root, self.outputs, 2)
        self.assertEqual({child.pid for child in multiprocessing.active_children()}, prior)
        self.assertEqual(set(self.prepared), {self.root / "good.conf", self.root / "bad.conf"})

    def test_matching_text_avoids_reparse_and_keeps_returned_values_private(self):
        path = self.root / "good.conf"
        with mock.patch.object(corpus, "_parse_toml", side_effect=AssertionError("reparsed")):
            first = corpus._load_toml(path, self.prepared)
            first["cards"][0]["cases"].append("changed")
            second = corpus._load_toml(path, self.prepared)
        self.assertEqual(second, corpus._load_toml(path))
        self.assertEqual(second["cards"][0]["cases"], ["one"])

    def test_changed_text_uses_current_parser_and_rejects_malformed_content(self):
        path = self.root / "good.conf"
        path.write_text('[[cards]]\nname = "Changed"\n')
        with mock.patch.object(corpus, "_parse_toml", wraps=corpus._parse_toml) as parse:
            self.assertEqual(corpus._load_toml(path, self.prepared)["cards"][0]["name"], "Changed")
        parse.assert_called_once()
        path.write_text('broken = [')
        with self.assertRaises(corpus.CorpusError) as plain:
            corpus._load_toml(path)
        with self.assertRaises(corpus.CorpusError) as prepared:
            corpus._load_toml(path, self.prepared)
        self.assertEqual(str(plain.exception), str(prepared.exception))

    def test_missing_files_and_other_paths_cannot_use_prepared_values(self):
        path = self.root / "good.conf"
        other = self.root / "copy.conf"
        other.write_text(path.read_text())
        with mock.patch.object(corpus, "_parse_toml", wraps=corpus._parse_toml) as parse:
            corpus._load_toml(other, self.prepared)
        parse.assert_called_once()
        path.unlink()
        with self.assertRaisesRegex(corpus.CorpusError, "cannot read"):
            corpus._load_toml(path, self.prepared)

    def test_unused_invalid_documents_are_deferred_and_preserve_diagnostics(self):
        path = self.root / "bad.conf"
        self.assertIsNotNone(self.prepared[path].error)
        with self.assertRaises(corpus.CorpusError) as plain:
            corpus._load_toml(path)
        with mock.patch.object(corpus, "_parse_toml", side_effect=AssertionError("reparsed")):
            with self.assertRaises(corpus.CorpusError) as prepared:
                corpus._load_toml(path, self.prepared)
        self.assertEqual(str(plain.exception), str(prepared.exception))
        path.write_text('repaired = true')
        self.assertEqual(corpus._load_toml(path, self.prepared), {"repaired": True})


if __name__ == "__main__":
    unittest.main()
