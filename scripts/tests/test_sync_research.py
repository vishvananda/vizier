"""A refresh of single bulk files leaves every other pin alone."""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import sync_research


class PartialRefreshTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.manifest = self.root / "manifest.json"
        self.pins = {
            key: {"sha256": f"old {key}"}
            for key in ("comprehensive_rules", "oracle_grammar_source", *sync_research.BULK_TYPES)
        }
        self.manifest.write_text(json.dumps({"schema_version": 2, "entries": self.pins}))
        self.downloads = []
        published = {"data": [
            {"type": key, "jsonl_download_uri": f"https://example.invalid/{key}"}
            for key in sync_research.BULK_TYPES
        ]}

        def download(url, destination, _accept):
            self.downloads.append(url.rsplit("/", 1)[1])
            return "new", 3

        for name, value in {
            "ROOT": self.root, "SNAPSHOTS": self.root, "MANIFEST": self.manifest,
            "SUMMARY": self.root / "summary.json",
            "HARD_CARD_EVIDENCE": self.root / "evidence.json",
            "download": download,
            "fetch_json": lambda _url: published,
            "load_manifest": lambda: json.loads(self.manifest.read_text()),
            "summarize_catalog": lambda _cards, _rulings: {"oracle_cards": {"rows": 1}},
            "build_hard_card_evidence": lambda _cards, _rulings: {},
        }.items():
            patch = mock.patch.object(sync_research, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def entries(self):
        return json.loads(self.manifest.read_text())["entries"]

    def test_selected_files_move_and_the_others_keep_their_pins(self):
        sync_research.refresh(["default_cards", "rulings"])
        self.assertEqual(sorted(self.downloads), ["default_cards", "rulings"])
        entries = self.entries()
        for key in ("default_cards", "rulings"):
            self.assertEqual(entries[key]["sha256"], "new")
        for key in ("comprehensive_rules", "oracle_grammar_source", "oracle_cards"):
            self.assertEqual(entries[key], self.pins[key])

    def test_an_unknown_file_is_refused_before_any_download(self):
        before = self.manifest.read_bytes()
        with self.assertRaisesRegex(ValueError, "oracle_grammar_source"):
            sync_research.refresh(["default_cards", "oracle_grammar_source"])
        self.assertEqual(self.downloads, [])
        self.assertEqual(self.manifest.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
