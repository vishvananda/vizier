import importlib.util
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("run_compliance_packet", ROOT / "scripts/run-compliance-packet.py")
runner = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(runner)


class PacketFixtureSelectionTests(unittest.TestCase):
    def test_skip_private_rust_cases_when_running_a_whole_packet(self):
        packet = {
            "id": "test",
            "cases": [["foundation.printed", "printed.mtg"], ["foundation.archived", "archived.mtg"]],
            "unit_tests": [["foundation.archived", "private.rs"]],
        }
        authored, _, selected = runner.select_packet(packet, [])
        self.assertEqual(authored, {"foundation.printed": "printed.mtg"})
        self.assertEqual(selected, {"foundation.printed"})
        with self.assertRaisesRegex(runner.CorpusError, r"moved to Rust tests: foundation.archived \(private.rs\)"):
            runner.select_packet(packet, ["foundation.archived"])

    def test_retained_original_does_not_hide_printed_replacement(self):
        packet = {
            "id": "test",
            "cases": [["foundation.printed", "printed.mtg"]],
            "retained_tests": [["foundation.printed", "retained.rs"]],
        }
        for requested in ([], ["foundation.printed"]):
            with self.subTest(requested=requested):
                authored, _, selected = runner.select_packet(packet, requested)
                self.assertEqual(authored, {"foundation.printed": "printed.mtg"})
                self.assertEqual(selected, {"foundation.printed"})

    def test_rust_only_packet_has_no_public_selection(self):
        packet = {"id": "test", "cases": [], "unit_tests": [["foundation.archived", "private.rs"]]}
        self.assertEqual(runner.select_packet(packet, []), ({}, {}, set()))


class ChangedFixtureSelectionTests(unittest.TestCase):
    def setUp(self):
        temporary = TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.write("compliance/corpus.conf", (ROOT / "compliance/corpus.conf").read_text())
        self.template = "compliance/cases/foundation/template.mtg"
        self.untouched = "fixtures/card-support/TST/cards/00/untouched.json"
        self.updated = "fixtures/card-support/TST/cards/01/updated.json"
        self.archived = "compliance/cases/foundation/archived.mtg"
        self.manifest = self.write("packets.jsonl", json.dumps({
            "kind": "packet", "id": "test",
            "cases": [["foundation.template", self.template], ["foundation.archived", self.archived]],
            "instances": [["set.TST.untouched", self.untouched, "foundation.template"],
                          ["set.TST.removed", self.updated, "foundation.template"]],
        }))

    def write(self, relative, contents):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(contents, encoding="utf-8")
        return path

    def test_check_change_includes_template_instances_and_skips_archived_pair(self):
        self.write(self.template, "fixture")
        changed = {str(Path(self.template).with_suffix(".check")), self.archived}
        _, _, selected = runner.select_changed(self.root, self.manifest, changed, [])
        self.assertEqual(selected, {"foundation.template", "set.TST.untouched", "set.TST.removed"})

    def test_archive_rejects_proof_links_in_unchanged_reprints(self):
        packet = json.loads(self.manifest.read_text())
        packet["unit_tests"] = [["foundation.archived", "private.rs"]]
        self.manifest.write_text(json.dumps(packet))
        for record in (
            {"foundation_cases": ["foundation.archived"]},
            {"set_cases": ["foundation.archived"]},
            {"instances": [{"template": "foundation.archived", "case_id": "set.TST.invalid"}]},
        ):
            with self.subTest(record=record):
                self.write(self.untouched, json.dumps(record))
                with self.assertRaisesRegex(runner.CorpusError, r"untouched\.json cites archived fixtures: foundation\.archived"):
                    runner.select_changed(self.root, self.manifest, {self.archived}, [])
        self.write(self.untouched, json.dumps({"foundation_cases": ["foundation.archived-prefix"]}))
        self.assertEqual(runner.select_changed(self.root, self.manifest, {self.archived}, [])[2], set())

    def test_archive_prefilter_keeps_exact_fields_and_untracked_ignored_shards(self):
        archived = 'foundation.archived "quoted"'
        self.write("fixtures/card-support/.ignore", "IGN/\n")
        first = self.write("fixtures/card-support/IGN/cards/ab/untracked.json", json.dumps({
            "foundation_cases": [archived], "set_cases": [],
        }))
        second = self.write("fixtures/card-support/.HIDDEN/cards/ab/untracked.json", json.dumps({
            "instances": [{"template": archived}],
        }))
        self.write("fixtures/card-support/IGN/cards/ab/unrelated.json", json.dumps({
            "description": archived, "foundation_cases": [archived + "-suffix"],
        }))
        self.write("fixtures/card-support/IGN/other/ab/outside.json", json.dumps({
            "foundation_cases": [archived],
        }))
        for fallback in (False, True):
            with self.subTest(fallback=fallback):
                if fallback:
                    context = patch.object(runner.subprocess, "run", side_effect=FileNotFoundError())
                else:
                    from contextlib import nullcontext
                    context = nullcontext()
                with context:
                    with self.assertRaises(runner.CorpusError) as raised:
                        runner.validate_archived_support_links(self.root, {archived})
                error = str(raised.exception)
                self.assertIn(str(first.relative_to(self.root)), error)
                self.assertIn(str(second.relative_to(self.root)), error)
                self.assertNotIn("unrelated.json", error)
                self.assertNotIn("outside.json", error)

    def test_archive_prefilter_falls_back_on_search_error(self):
        self.write(self.untouched, json.dumps({"set_cases": ["foundation.archived"]}))
        failed = subprocess.CompletedProcess([], 2, b"", b"search failed")
        with patch.object(runner.subprocess, "run", return_value=failed):
            with self.assertRaisesRegex(runner.CorpusError, "foundation.archived"):
                runner.validate_archived_support_links(self.root, {"foundation.archived"})

    def test_changed_support_uses_live_rows_instead_of_baseline_instances(self):
        self.write(self.template, "fixture")
        self.write(self.updated, json.dumps({"instances": [
            {"case_id": "set.TST.new", "template": "foundation.template"},
        ]}))
        _, instances, selected = runner.select_changed(self.root, self.manifest, {self.updated}, [])
        self.assertEqual(selected, {"set.TST.new"})
        self.assertEqual(instances["set.TST.new"], (self.updated, "foundation.template"))

    def test_new_authored_case_does_not_need_a_baseline_packet_entry(self):
        original = ROOT / "compliance/cases/foundation/01-life/bolt-damages-player.mtg"
        relative = "compliance/cases/foundation/01-life/new.mtg"
        self.write(relative, original.read_text(encoding="utf-8"))
        self.write(str(Path(relative).with_suffix(".check")), original.with_suffix(".check").read_text())
        authored, _, selected = runner.select_changed(self.root, self.manifest, {relative}, [])
        self.assertEqual(selected, {"foundation.life.bolt_damages_player"})
        self.assertEqual(authored["foundation.life.bolt_damages_player"], relative)

    def test_git_delta_includes_new_unstaged_fixture_but_not_other_files(self):
        def git(*args):
            subprocess.run(["git", *args], cwd=self.root, check=True, capture_output=True)

        git("init", "--quiet")
        self.write(self.template, "before")
        git("add", "--", self.template)
        git("-c", "user.name=Fixture Test", "-c", "user.email=fixtures@example.test",
            "-c", "commit.gpgsign=false", "commit", "-qm", "Fixture baseline")
        self.write(self.template, "after")
        self.write("compliance/cases/foundation/new.mtg", "new")
        self.write("unrelated.txt", "outside corpus")
        _, paths = runner.changed_paths(self.root, "HEAD")
        self.assertEqual(paths, {self.template, "compliance/cases/foundation/new.mtg"})


if __name__ == "__main__":
    unittest.main()
