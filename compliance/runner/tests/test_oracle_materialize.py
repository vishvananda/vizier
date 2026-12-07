from contextlib import redirect_stderr
from dataclasses import dataclass, replace
import gzip
import hashlib
from io import StringIO
import json
from pathlib import Path
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from mtg_compliance.case_preparation import PreparedCaseRecord, _read_case
from mtg_compliance.cli import main
from mtg_compliance.corpus import INSTANCE_TAG, Corpus, ExecutionPolicy, Suite, apply_execution_policy
from mtg_compliance.oracle_materialize import (
    OracleMaterializationError, OracleNameIndex, check_oracle_ids, materialize_case, materialize_document,
    check_oracle_migration_baseline, materialize_suite, published_oracle_ids,
)
from mtg_compliance.syntax import Limits, parse_document

BOLT = "4457ed35-7c10-48c8-9776-456485fdf070"
ISLAND = "00000000-0000-4000-8000-000000000001"
SECOND = "00000000-0000-4000-8000-000000000002"
HEADER = '''compliance = 3;
id = "fixture.id";
case = "fixture";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
'''


class OracleMaterializationTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)
        self.snapshot = root / "oracle.jsonl.gz"
        entries = [
            {"name": "Lightning Bolt", "oracle_id": BOLT, "layout": "normal"},
            {"name": "Island", "oracle_id": ISLAND, "layout": "normal"},
            {"name": "Collision", "oracle_id": ISLAND, "layout": "normal"},
            {"name": "Collision", "oracle_id": SECOND, "layout": "normal"},
            {"name": "Counterfeit Token", "oracle_id": BOLT, "layout": "token"},
        ]
        with gzip.open(self.snapshot, "wt", encoding="utf-8") as out:
            out.writelines(json.dumps(row) + "\n" for row in entries)
        digest = hashlib.sha256(self.snapshot.read_bytes()).hexdigest()
        (root / "corpus.conf").write_text(f'oracle_release = "oracle-2026-08-22"\noracle_sha256 = "{digest}"\n')
        (root / "catalog").mkdir()
        (root / "catalog/oracle-ids.txt").write_text(
            f"# oracle_release = oracle-2026-08-22\n# oracle_sha256 = {digest}\n"
            + "".join(f"{identity}\n" for identity in sorted([BOLT, ISLAND, SECOND]))
        )
        (root / "catalog/oracle-names.tsv").write_text(
            f"# oracle_release = oracle-2026-08-22\n# oracle_sha256 = {digest}\n"
            + "".join(f"{row['name']}\t{row['oracle_id']}\n" for row in entries if row["layout"] == "normal")
        )
        self.root = root
        self.index = OracleNameIndex.from_snapshot(self.snapshot, root)

    def convert(self, state, actions):
        text = HEADER + f"state {{ {state} }}\nactions {{ {actions} }}\n"
        document = parse_document(text, "input", "fixture.mtg")
        return materialize_document(document, self.index, Limits())

    def test_state_ordered_zone_direct_cast_and_alias_cast(self):
        document, source = self.convert(
            'card "Lightning Bolt" as $bolt { owner = A; zone = hand; } '
            'zone A.library bottom_to_top { card "Island" as $first; card "Lightning Bolt" as $second; }',
            'A cast $bolt targeting B; label: B cast "Lightning Bolt" targeting A;',
        )
        result = source.decode()
        self.assertEqual(document.header["compliance"], 5)
        self.assertIn(f'card oracle "{BOLT}" as $bolt', result)
        self.assertLess(result.index(f'card oracle "{ISLAND}" as $first'), result.index(f'card oracle "{BOLT}" as $second'))
        self.assertIn('A cast $bolt targeting B', result)
        self.assertIn(f'label: B cast oracle "{BOLT}" targeting A', result)
        self.assertEqual(parse_document(result, "input").semantic(), document.semantic())

    def test_expanded_template_and_case_checks_are_preserved(self):
        template = (Path(__file__).resolve().parents[2] / "spec/vectors/templates/catalog-subject/input.mtg").read_text()
        template = template.replace("Generic Quiet Human // Generic Busy Wolf", "Lightning Bolt")
        expanded = parse_document(template, "input", "template.mtg")
        self.assertEqual(expanded.header["compliance"], 3)

        @dataclass(frozen=True)
        class Case:
            input_document: object
            source: bytes
            expected_source: bytes
            expected_document: object

        check = object()
        original = Case(expanded, template.encode(), b"legal;", check)
        converted = materialize_case(original, self.index, Limits())
        self.assertEqual(converted.expected_source, original.expected_source)
        self.assertIs(converted.expected_document, check)
        self.assertIn(f'card oracle "{BOLT}" as $subject', converted.source.decode())
        self.assertEqual(original.input_document.header["compliance"], 3)

    def test_suite_materializes_compact_cases_before_checkpoint_policy(self):
        path = self.root / "fixture.mtg"
        path.write_text(HEADER + 'state {} actions { A cast "Lightning Bolt" targeting B; }')
        path.with_suffix(".check").write_text("legal;\nB.life = 17;\n")
        limits = Limits()
        original = _read_case((self.root, path, limits))
        self.assertIsInstance(original, PreparedCaseRecord)
        suite = Suite("test", "focused", self.root, ("fixture.id", "fixture.id"),
                      ExecutionPolicy(checkpoint="final"))
        corpus = Corpus(self.root, {}, limits, {original.case_id: original}, {suite.name: suite})
        self.snapshot.unlink()
        selected = materialize_suite(corpus, suite).cases[original.case_id]
        execution = apply_execution_policy(selected, suite.execution, limits)
        self.assertEqual(execution.input_header["compliance"], 5)
        self.assertIn(f'cast oracle "{BOLT}" targeting B;'.encode(), execution.source)
        self.assertIn(b"checkpoint;", execution.source)
        self.assertIs(execution.expected_document, original.expected_document)
        self.assertIs(corpus.cases[original.case_id], original)

    def test_unknown_ambiguous_and_excluded_names_fail(self):
        for name, message in [("Unreal Test Card", "unknown or synthetic"), ("Collision", "ambiguous"),
                              ("Counterfeit Token", "unknown or synthetic")]:
            with self.subTest(name=name), self.assertRaisesRegex(OracleMaterializationError, message):
                self.convert(f'card "{name}" as $x;', 'A cast $x;')

    def test_generic_objects_are_not_mistaken_for_cards(self):
        with self.assertRaisesRegex(OracleMaterializationError, "generic object"):
            self.convert('object "Lightning Bolt" as $x;', 'A cast $x;')

    def test_v5_object_references_require_oracle_ids(self):
        header = HEADER.replace("compliance = 3", "compliance = 5")
        for placement in ('{}', 'zone A.library bottom_to_top {{ {} }}'):
            def source(reference):
                declaration = placement.format(f'object {reference} as $bolt;')
                return header + f'state {{ {declaration} }} actions {{}}'

            with self.subTest(placement=placement):
                with self.assertRaisesRegex(ValueError, "requires Oracle IDs"):
                    parse_document(source('"Lightning Bolt"'), "input")
                parse_document(source(f'oracle "{BOLT}"'), "input")

    def test_companion_and_outside_game_resolve_to_ordered_ids(self):
        doc, source = self.convert(
            'player A { outside_game = ["Island", "Lightning Bolt", "Island"]; companion = "Island"; }',
            'A cast "Lightning Bolt";',
        )
        result = source.decode()
        self.assertTrue(doc.header["oracle_id_outside_game"])
        self.assertIn(f'outside_game = [oracle "{ISLAND}", oracle "{BOLT}", oracle "{ISLAND}"];',
                      " ".join(result.split()))
        self.assertIn(f'companion = oracle "{ISLAND}";', result)
        self.assertEqual(parse_document(result, "input").semantic(), doc.semantic())
        empty, _ = self.convert('player A { outside_game = []; }', 'A cast "Lightning Bolt";')
        self.assertNotIn("oracle_id_outside_game", empty.header)

    def test_companion_and_outside_game_refuse_unknown_names(self):
        for field in ['companion = "Synthetic";', 'outside_game = ["Island", "Synthetic"];']:
            with self.subTest(field=field), self.assertRaisesRegex(OracleMaterializationError, "unknown or synthetic"):
                self.convert(f'player A {{ {field} }}', 'A cast "Lightning Bolt";')

    def test_local_definitions_and_aliases_are_refused(self):
        self.assertRaisesRegex(OracleMaterializationError, "local definition", self.convert, 'card @fake as $x;', 'A cast $x;')
        document = parse_document(HEADER + 'definitions { card @fake { name = "Island"; types = [land]; } } state {} actions { A cast @fake; }', "input")
        with self.assertRaisesRegex(OracleMaterializationError, "local card definitions"):
            materialize_document(document, self.index, Limits())

    def test_snapshot_and_index_metadata_must_match(self):
        self.snapshot.write_bytes(self.snapshot.read_bytes() + b"x")
        with self.assertRaisesRegex(OracleMaterializationError, "checksum"):
            OracleNameIndex.from_snapshot(self.snapshot, self.root)

    def test_bundled_names_must_cover_published_ids(self):
        path = self.root / "catalog/oracle-names.tsv"
        lines = [line for line in path.read_text().splitlines() if not line.endswith(SECOND)]
        path.write_text("\n".join(lines) + "\n")
        with self.assertRaisesRegex(OracleMaterializationError, "does not cover"):
            OracleNameIndex.from_catalog(self.root)

    def test_oracle_check_rejects_unknown_explicit_ids_and_local_bodies(self):
        path = self.root / "fixture.mtg"
        path.with_suffix(".check").write_text("legal;\nB.life = 17;\n")
        limits = Limits()
        inputs = (
            (HEADER.replace("= 3;", "= 5;") + f'state {{}} actions {{ A cast oracle "{BOLT}" targeting B; }}',
             None),
            (HEADER.replace("= 3;", "= 5;") + 'state {} actions { A cast oracle "00000000-0000-4000-8000-000000000099" targeting B; }',
             "unknown Oracle ID"),
            (HEADER + 'definitions { card @fake { name = "Island"; types = [land]; } } state {} actions {}',
             "local card definitions"),
        )
        for source, error in inputs:
            with self.subTest(error=error):
                path.write_text(source)
                case = _read_case((self.root, path, limits))
                self.assertIsInstance(case, PreparedCaseRecord)
                corpus = Corpus(self.root, {}, limits, {case.case_id: case}, {})
                if error:
                    with self.assertRaisesRegex(OracleMaterializationError, error):
                        check_oracle_ids(corpus)
                else:
                    check_oracle_ids(corpus)

    def test_migration_baseline_allows_only_exact_legacy_inputs(self):
        path = self.root / "fixture.mtg"
        path.with_suffix(".check").write_text("legal;\nB.life = 20;\n")
        legacy = HEADER + (
            'definitions { card @fake { name = "Island"; types = [land]; } } '
            'state {} actions {}'
        )
        real = HEADER + 'state {} actions { A cast "Lightning Bolt" targeting B; }'
        limits = Limits()
        manifest = tomllib.loads((self.root / "corpus.conf").read_text())
        baseline_path = self.root / "legacy.json"

        def corpus(source):
            path.write_text(source)
            case = _read_case((self.root, path, limits))
            return Corpus(self.root, manifest, limits, {case.case_id: case}, {})

        row = {
            "id": "fixture.id",
            "path": path.name,
            "source_sha256": hashlib.sha256(legacy.encode()).hexdigest(),
        }
        baseline = {**manifest, "cases": [row]}
        baseline_path.write_text(json.dumps(baseline))
        self.assertEqual(check_oracle_migration_baseline(corpus(legacy), baseline_path), 1)
        with self.assertRaisesRegex(OracleMaterializationError, "changed legacy fixture fixture.id"):
            check_oracle_migration_baseline(corpus(legacy + "\n"), baseline_path)
        with self.assertRaisesRegex(OracleMaterializationError, "remove retired legacy fixture fixture.id"):
            check_oracle_migration_baseline(corpus(real), baseline_path)
        baseline_path.write_text(json.dumps({**baseline, "cases": []}))
        self.assertEqual(check_oracle_migration_baseline(corpus(real), baseline_path), 0)
        with self.assertRaisesRegex(OracleMaterializationError, "new nonportable fixture fixture.id"):
            check_oracle_migration_baseline(corpus(legacy), baseline_path)

    def test_migration_baseline_rejects_duplicates_and_wrong_pin(self):
        manifest = tomllib.loads((self.root / "corpus.conf").read_text())
        corpus = Corpus(self.root, manifest, Limits(), {}, {})
        path = self.root / "legacy.json"
        row = {"id": "legacy", "path": "legacy.mtg", "source_sha256": "0" * 64}
        path.write_text(json.dumps({**manifest, "cases": [row, row]}))
        with self.assertRaisesRegex(OracleMaterializationError, "duplicate Oracle baseline entry"):
            check_oracle_migration_baseline(corpus, path)
        path.write_text(json.dumps({**manifest, "oracle_sha256": "0" * 64, "cases": []}))
        with self.assertRaisesRegex(OracleMaterializationError, "unpinned Oracle migration baseline"):
            check_oracle_migration_baseline(corpus, path)

    def test_supplement_verifies_explicit_ids_without_extending_name_lookup(self):
        corpus = Path(__file__).resolve().parents[2]
        pin = tomllib.loads((corpus / "corpus.conf").read_text())["oracle_identity_supplement"]
        manifest = self.root / "corpus.conf"
        manifest.write_text(
            manifest.read_text() + "\n[oracle_identity_supplement]\n"
            + "".join(f'{key} = "{value}"\n' for key, value in pin.items())
        )
        relative = Path("catalog/oracle-ids-supplement.txt")
        supplement = self.root / relative
        supplement.write_bytes((corpus / relative).read_bytes())

        known = "d4e0749a-e179-4c19-8536-bf8f1a198549"
        unknown = "00000000-0000-4000-8000-000000000099"
        header = HEADER.replace("= 3;", "= 5;")
        source = header + (
            f'state {{ card oracle "{known}" as $land {{ owner = A; zone = hand; }} }} '
            'actions { A play $land; }'
        )
        accepted = parse_document(source, "input")
        refused = parse_document(source.replace(known, unknown), "input")
        for loader in (
            lambda: OracleNameIndex.from_catalog(self.root),
            lambda: OracleNameIndex.from_snapshot(self.snapshot, self.root),
        ):
            index = loader()
            index.validate_explicit_ids(accepted.statements)
            with self.assertRaisesRegex(OracleMaterializationError, "unknown Oracle ID"):
                index.validate_explicit_ids(refused.statements)
            with self.assertRaisesRegex(OracleMaterializationError, "unknown or synthetic"):
                index.resolve("Dedicated Commons", "fixture.mtg")

        ids = published_oracle_ids(self.root)
        self.assertIn(known, ids)
        self.assertNotIn(unknown, ids)
        supplement.write_text(supplement.read_text() + unknown + "\n")
        with self.assertRaisesRegex(OracleMaterializationError, "index checksum"):
            published_oracle_ids(self.root)

    def test_oracle_report_includes_all_pending_cases(self):
        inputs = {
            "ready": 'state {} actions { A cast "Lightning Bolt" targeting B; }',
            "local": 'definitions { card @fake { name = "Island"; types = [land]; } } '
                     'state {} actions {}',
            "instance": 'state {} actions { A cast "Unpublished Card" targeting B; }',
        }
        limits = Limits()
        cases = {}
        for name, source in inputs.items():
            path = self.root / f"{name}.mtg"
            path.write_text(HEADER.replace("fixture.id", f"fixture.{name}") + source)
            path.with_suffix(".check").write_text("legal;\nB.life = 17;\n")
            case = _read_case((self.root, path, limits))
            self.assertIsInstance(case, PreparedCaseRecord)
            if name == "local":
                case = replace(case, template=(case.source.decode(), case.expected_source.decode()))
            if name == "instance":
                case = replace(case, tags=(*case.tags, INSTANCE_TAG))
            cases[case.case_id] = case
        corpus = Corpus(self.root, {}, limits, cases, {})
        report = self.root / "oracle-report.json"
        with patch("mtg_compliance.cli.check_corpus", return_value=(corpus, [])), redirect_stderr(StringIO()):
            self.assertEqual(main(["--root", str(self.root), "check", "--oracle-report", str(report)]), 2)
        data = json.loads(report.read_text())
        self.assertEqual((data["cases"], data["oracle_ready"]), (3, 1))
        self.assertEqual([(failure["id"], failure["kind"]) for failure in data["failures"]],
                         [("fixture.local", "authored"), ("fixture.instance", "generated")])
        self.assertIn("local card definitions", data["failures"][0]["error"])
        self.assertIn("unknown or synthetic", data["failures"][1]["error"])

    def test_version_and_release_are_checked(self):
        doc, _ = self.convert('', 'A cast "Lightning Bolt";')
        with self.assertRaisesRegex(OracleMaterializationError, "version 3"):
            materialize_document(doc, self.index, Limits())
        source = HEADER.replace("oracle-2026-08-22", "oracle-1900-01-01") + 'state {} actions { A cast "Lightning Bolt"; }'
        with self.assertRaisesRegex(OracleMaterializationError, "release"):
            materialize_document(parse_document(source, "input"), self.index, Limits())


if __name__ == "__main__":
    unittest.main()
