"""Official-card witnesses must instantiate the card, not a lookalike fixture."""

from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from card_agent_case_evidence import catalog_instances, check_assigned_cases
from mtg_compliance.syntax import parse_document
from test_card_agent_workflow import card_tools


HEADER = '''compliance = 3;
id = "set.FEM.hymn_to_tourach";
case = "Hymn to Tourach";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["set:FEM", "Hymn to Tourach"];
covers = ["701.8a"];
'''
CARD = {"name": "Hymn to Tourach", "case_id": "set.FEM.hymn_to_tourach",
        "case_path": "compliance/cases/sets/FEM/hymn-to-tourach.mtg"}


class CatalogCaseEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.path = self.root / CARD["case_path"]
        self.path.parent.mkdir(parents=True)
        self.job = {"cards": [CARD], "job_kind": "typed-foundation", "set_code": "FEM"}

    def write(self, body):
        self.path.write_text(HEADER + body)

    def test_named_state_instance_or_cast_including_labeled_action_passes(self):
        for body in (
            'state { card "Hymn to Tourach" as $hymn { owner = A; zone = hand; } } actions {}',
            'state {} actions { A cast "Hymn to Tourach" as $hymn targeting B; }',
            'state {} actions { discard: A cast "Hymn to Tourach" as $hymn targeting B; }',
            'state {} actions { A cast "Hymn to Tourach" targeting B; }',
            'state { zone B.graveyard bottom_to_top { card "Hymn to Tourach" as $hymn; } } actions {}',
        ):
            with self.subTest(body=body):
                self.write(body)
                check_assigned_cases(self.root, self.job)

    def test_local_definition_and_metadata_do_not_count_as_catalog_evidence(self):
        self.write('''
definitions { card @hymn { name = "Hymn to Tourach"; types = [sorcery]; } }
# A cast "Hymn to Tourach" as $hymn;
state { card @hymn as $hymn { owner = A; zone = hand; } }
actions { A cast @hymn as $spell targeting B; }
''')
        with self.assertRaisesRegex(ValueError, "instantiate the catalog card.*Hymn"):
            check_assigned_cases(self.root, self.job)

    def test_custom_supporting_fixtures_are_allowed(self):
        self.write('''
definitions { card @filler { name = "Discard Filler"; types = [artifact]; } }
state { card @filler as $filler { owner = B; zone = hand; } }
actions { A cast "Hymn to Tourach" as $hymn targeting B; }
''')
        check_assigned_cases(self.root, self.job)

    def test_reference_to_another_card_does_not_satisfy_assignment(self):
        self.write('state {} actions { A cast "Mind Twist" as $twist targeting B; }')
        with self.assertRaisesRegex(ValueError, "instantiate the catalog card"):
            check_assigned_cases(self.root, self.job)

    def test_wrong_case_id_and_symlink_are_rejected(self):
        self.write('state {} actions { A cast "Hymn to Tourach" as $hymn; }')
        wrong = {**CARD, "case_id": "set.FEM.something_else"}
        with self.assertRaisesRegex(ValueError, "does not declare assigned case"):
            check_assigned_cases(self.root, {"cards": [wrong]})
        target = self.path.with_suffix(".retained")
        self.path.rename(target)
        self.path.symlink_to(target)
        with self.assertRaisesRegex(ValueError, "regular in-repository case"):
            check_assigned_cases(self.root, self.job)

    def test_an_own_case_listed_as_a_template_instance_needs_no_file(self):
        """A class card's printed-face case runs from its template (design/compliance-templates.md): the
        support record lists the instance, which places the card by name, and no case file exists."""
        import json

        card = {**CARD, "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "source": {"set": "FEM"}}
        shard = self.root / "fixtures/card-support/FEM/cards/aa/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa.json"
        shard.parent.mkdir(parents=True)
        record = {"name": "Hymn to Tourach", "instances": [
            {"case_id": CARD["case_id"], "template": "foundation.characteristics.printed_spell_face",
             "bindings": {"colors": "[black]"}}]}
        shard.write_text(json.dumps(record))
        check_assigned_cases(self.root, {**self.job, "cards": [card]})
        for wrong in ({**record, "name": "Other"}, {**record, "instances": []},
                      {**record, "instances": [{**record["instances"][0], "case_id": "set.FEM.other"}]}):
            shard.write_text(json.dumps(wrong))
            with self.subTest(wrong=wrong), self.assertRaisesRegex(ValueError, "missing assigned card case"):
                check_assigned_cases(self.root, {**self.job, "cards": [card]})
        shard.unlink()
        with self.assertRaisesRegex(ValueError, "missing assigned card case"):
            check_assigned_cases(self.root, {**self.job, "cards": [card]})

    def test_missing_case_is_evidence_failure_not_infrastructure_failure(self):
        with self.assertRaisesRegex(ValueError, "missing assigned card case"):
            check_assigned_cases(self.root, self.job)

    def test_escaped_strings_are_parsed_by_the_compliance_lexer(self):
        document = parse_document(HEADER + 'state {} actions { A cast "Hymn to Toura\\u0063h" as $h; }', "input")
        self.assertEqual(catalog_instances(document), {"Hymn to Tourach"})

    def test_real_shipped_cases_cover_cast_and_state_forms(self):
        root = Path(__file__).resolve().parents[2]
        for relative, name in (
            ("ATQ/tetravus.mtg", "Tetravus"),
            ("ATQ/mishras-factory.mtg", "Mishra's Factory"),
            ("FEM/draconian-cylix.mtg", "Draconian Cylix"),
            ("2ED/nether-shadow.mtg", "Nether Shadow"),
        ):
            path = root / "compliance/cases/sets" / relative
            document = parse_document(path.read_text(), "input", str(path))
            with self.subTest(name=name):
                self.assertIn(name, catalog_instances(document))

    def test_case_check_rejects_before_any_subprocess_or_build(self):
        self.write("state {} actions {}")
        with mock.patch.object(card_tools, "checked") as checked:
            with self.assertRaisesRegex(ValueError, "instantiate the catalog card"):
                card_tools.case_check_job(self.root, self.job, [])
            checked.assert_not_called()

    def test_compliance_checks_use_the_materialized_derived_corpus(self):
        pending = ["set.FEM.hymn_to_tourach"]
        with mock.patch.object(card_tools, "checked") as checked:
            command = card_tools.prepare_compliance(self.root, pending, {"MARKER": "1"})
        derived = card_tools.card_derived.output_root(self.root)
        self.assertEqual(checked.call_args.args, (
            ["python3", str(card_tools.ROOT / "scripts/prepare-compliance-corpus.py"),
             "--source-root", str(self.root),
             "--output-root", str(derived), "--pending-set-case", pending[0]],
            self.root,
            {"MARKER": "1"},
        ))
        self.assertEqual(command, [
            "python3", str(self.root / "compliance/run.py"),
            "--root", str(derived / "compliance"),
            "--pending-set-case", pending[0],
        ])

    def test_implementation_check_rejects_before_cargo(self):
        self.write("state {} actions {}")
        with mock.patch.object(card_tools, "checked") as checked, \
                mock.patch.object(card_tools, "check_environment", return_value={}), \
                mock.patch.object(card_tools, "promotion_specs", return_value=[]):
            with self.assertRaisesRegex(ValueError, "instantiate the catalog card"):
                card_tools.check_implementation_job(self.root, self.job)
            checked.assert_not_called()

    def test_parsed_consumer_check_rejects_before_cargo(self):
        self.write("state {} actions {}")
        self.job["job_kind"] = "parsed-consumer"
        with mock.patch.object(card_tools, "checked") as checked, \
                mock.patch.object(card_tools, "promotion_specs", return_value=[]):
            with self.assertRaisesRegex(ValueError, "instantiate the catalog card"):
                card_tools.check_job_locked(self.root, self.job, [])
            checked.assert_not_called()


if __name__ == "__main__":
    unittest.main()
