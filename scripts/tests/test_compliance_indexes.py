from __future__ import annotations

from contextlib import redirect_stdout
import importlib.util
import io
import json
import tomllib
import os
from pathlib import Path
from types import SimpleNamespace
import sys
import tempfile
import unittest
from unittest import mock


SCRIPT = Path(__file__).resolve().parents[1] / "generate-compliance-indexes.py"
SPEC = importlib.util.spec_from_file_location("vizier_compliance_indexes", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
indexes = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = indexes
SPEC.loader.exec_module(indexes)


class ComplianceIndexTests(unittest.TestCase):
    def test_coverage_and_tracker_share_values_without_changing_text_meaning(self) -> None:
        record = {
            "name": 'Æther "Guide"', "oracle_id": "a" * 36,
            "collector_numbers": ["1†"], "import_status": "compiled",
            "verification_status": "verified", "foundation_cases": ["foundation.example"],
            "set_cases": ["set.TST.example"],
        }
        collection = {key: key for key in (
            "set_name", "released_at", "rules_release", "oracle_release", "oracle_sha256",
            "source", "source_retrieved_on", "set_api_uri", "membership_uri", "baseline_audited_on",
        )}
        collection.update(coverage_version=1, set_code="TST", membership_source_sha256="f" * 64)
        cases = {key: SimpleNamespace(covers=("120.3a", "601.2", "120.3a"))
                 for key in ("foundation.example", "set.TST.example")}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            candidates = root / "candidates.jsonl"
            candidates.write_bytes(b"{}\n")
            audit = root / "audit.json"
            audit.write_text(json.dumps({"compiler_hash": "a" * 64}))
            for schema in (1, 2):
                with self.subTest(schema=schema), mock.patch.object(
                    indexes.card_support, "source_inventory_with_provenance_bytes", return_value=b"inventory"
                ):
                    values = indexes.set_coverage_values(
                        {**collection, "schema": schema}, [record], {}, cases, candidates, audit)
                    rendered = indexes.render_set_coverage(values)
                    self.assertEqual(tomllib.loads(rendered), values)
                    self.assertEqual("membership_source_sha256" in values, schema == 2)
                    self.assertEqual(values["cards"][0]["rules"], ["120.3a", "601.2"])
                    self.assertIn(r'name = "Æther \"Guide\""', rendered)
                    self.assertEqual(indexes.card_set.render_tracker(values),
                                     indexes.card_set.render_tracker(tomllib.loads(rendered)))
                    self.assertNotIn("rules", record)
            # bool is an int subclass, but must not turn a formerly invalid TOML
            # version into a valid boolean when rendering the direct values.
            with self.assertRaisesRegex(ValueError, "coverage_version"):
                indexes.set_coverage_values(
                    {**collection, "schema": 2, "coverage_version": True},
                    [record], {}, cases, candidates, audit)
            audit.write_text('{}')
            with mock.patch.object(indexes.card_support, "source_inventory_with_provenance_bytes", return_value=b""), self.assertRaisesRegex(ValueError, "compiler hash"):
                indexes.set_coverage_values({**collection, "schema": 2}, [record], {}, cases, candidates, audit)

    def test_shared_support_text_is_still_validated_without_reading_shards_again(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = indexes.card_set.set_context("ARN", root)
            oracle_id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
            record = {"schema": 1, "oracle_id": oracle_id, "name": "Example", "collector_numbers": [1],
                      "import_status": "compiled", "verification_status": "pending",
                      "foundation_cases": [], "set_cases": []}
            shard = indexes.card_support.shard_path(oracle_id, context.cards)
            shard.parent.mkdir(parents=True)
            for valid in (True, False):
                with self.subTest(valid=valid):
                    shard.write_text(json.dumps(record if valid else {**record, "unexpected": True}))
                    with indexes.card_set.shared_support_records():
                        indexes.card_set.verification_records(context)
                        with mock.patch.object(Path, "read_text", side_effect=AssertionError("reread shard")):
                            if valid:
                                self.assertEqual(indexes.source_support_records(context, root), [record])
                            else:
                                with self.assertRaisesRegex(ValueError, "unexpected"):
                                    indexes.source_support_records(context, root)

    def test_pending_set_cases_are_excluded_from_generated_indexes(self) -> None:
        cases = {
            "foundation.example": object(),
            "set.ARN.pending_card": object(),
        }

        filtered = indexes.without_pending_set_cases(
            cases, ["set.ARN.pending_card"]
        )

        self.assertEqual(["foundation.example"], list(filtered))

    def test_a_source_root_parses_its_cases_with_its_own_case_grammar(self) -> None:
        """corpus-fnd-889e9f0d (2026-10-12) added a case fact in its tree; the pinned grammar refused every case."""
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            self.assertEqual(indexes.case_grammar_runner(["--source-root", str(source)]), indexes.RUNNER)
            (source / "compliance" / "runner" / "mtg_compliance").mkdir(parents=True)
            self.assertEqual(indexes.case_grammar_runner(["--all-sets", "--source-root", str(source)]),
                             source.resolve() / "compliance" / "runner")
        self.assertEqual(indexes.case_grammar_runner(["--all-sets"]), indexes.RUNNER)

    def test_pending_set_case_must_exist(self) -> None:
        with self.assertRaisesRegex(ValueError, "pending set case is absent"):
            indexes.without_pending_set_cases({}, ["set.ARN.missing"])

    def test_corpus_manifest_lists_every_imported_set_suite(self) -> None:
        corpus = (
            'corpus_version = 1\n'
            'suites = [\n'
            '  "suites/foundation.conf",\n'
            '  "suites/sets/2ED.conf",\n'
            ']\n'
            '\n'
            '[limits]\n'
        )

        rendered = indexes.render_corpus_suites(corpus, ["10E", "2ED"])

        self.assertEqual(
            'corpus_version = 1\n'
            'suites = [\n'
            '  "suites/foundation.conf",\n'
            '  "suites/sets/10E.conf",\n'
            '  "suites/sets/2ED.conf",\n'
            ']\n'
            '\n'
            '[limits]\n',
            rendered,
        )
        self.assertEqual(corpus, indexes.render_corpus_suites(corpus, ["2ED"]))

    def test_corpus_manifest_suites_must_be_one_per_line(self) -> None:
        with self.assertRaisesRegex(ValueError, "one per line"):
            indexes.render_corpus_suites('suites = ["suites/foundation.conf"]\n', [])

    def test_check_can_use_the_tracked_rule_inventory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            missing = Path(directory) / "missing-rules.txt"
            output = io.StringIO()
            with (
                mock.patch.dict(
                    os.environ,
                    {"VIZIER_COMPREHENSIVE_RULES": str(missing)},
                ),
                redirect_stdout(output),
            ):
                rendered = indexes.render_rule_coverage({}, allow_tracked_rules=True)

        self.assertIn("coverage_version = 1", rendered)
        self.assertIn("Optional Comprehensive Rules snapshot absent", output.getvalue())

    def test_strict_update_requires_the_rules_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            missing = Path(directory) / "missing-rules.txt"
            with (
                mock.patch.dict(
                    os.environ,
                    {"VIZIER_COMPREHENSIVE_RULES": str(missing)},
                ),
                self.assertRaisesRegex(FileNotFoundError, "sync_research.py restore"),
            ):
                indexes.render_rule_coverage({}, allow_tracked_rules=False)

    def test_alternate_source_root_uses_its_rule_coverage_source(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            coverage = source / "compliance" / "coverage"
            coverage.mkdir(parents=True)
            text = indexes.RULE_COVERAGE_SOURCE.read_text()
            text = text.replace(
                'number = "115.7b"\ndisposition = "tested"',
                'number = "115.7b"\ndisposition = "tracked"\nreason = "old-base marker"',
            )
            (coverage / "comprehensive-source.conf").write_text(text)
            with mock.patch.dict(
                os.environ,
                {"VIZIER_COMPREHENSIVE_RULES": str(source / "missing.txt")},
            ):
                rendered = indexes.render_rule_coverage(
                    {}, allow_tracked_rules=True, source_root=source
                )

        marker = rendered.index('number = "115.7b"')
        self.assertIn('reason = "old-base marker"', rendered[marker : marker + 160])

    def test_old_source_root_can_use_its_tracked_generated_inventory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            coverage = source / "compliance" / "coverage"
            coverage.mkdir(parents=True)
            text = indexes.RULE_COVERAGE_SOURCE.read_text().replace(
                'number = "115.7b"\ndisposition = "tested"',
                'number = "115.7b"\ndisposition = "pending"',
            )
            (coverage / "comprehensive.conf").write_text(text)
            with mock.patch.dict(
                os.environ,
                {"VIZIER_COMPREHENSIVE_RULES": str(source / "missing.txt")},
            ):
                rendered = indexes.render_rule_coverage(
                    {}, allow_tracked_rules=True, source_root=source
                )

        marker = rendered.index('number = "115.7b"')
        self.assertIn('disposition = "pending"', rendered[marker : marker + 100])

    def test_foreign_grammar_loader_keeps_its_original_call_contract(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            (source / "compliance").mkdir()
            (source / "compliance/corpus.conf").write_text(
                "[limits]\ninput_bytes = 1048576\nstatements = 100000\n"
                "nested_blocks = 64\nlist_items = 100000\n")
            def old_loader(root, limits):
                self.assertEqual(root, (source / "compliance").resolve())
                return {}
            def after_load(cases, limits):
                raise RuntimeError("loaded old grammar")
            with mock.patch.object(indexes, "_load_cases", side_effect=old_loader):
                with self.assertRaisesRegex(RuntimeError, "loaded old grammar"):
                    indexes.main(["--source-root", str(source)], on_cases=after_load)
                with self.assertRaisesRegex(ValueError, "this checkout's grammar"):
                    indexes.main(["--source-root", str(source)], compact_workers=2)

    def test_old_source_root_keeps_its_set_verification_policy(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            records = [{"oracle_id": "old-base"}]
            context = SimpleNamespace(
                cards=source / "fixtures" / "card-support" / "2ED"
            )
            with (
                mock.patch.object(
                    indexes.card_support, "load_records", return_value=records
                ),
                mock.patch.object(indexes.card_set, "inherit_verification") as inherit,
            ):
                loaded = indexes.source_support_records(context, source)

        self.assertIs(records, loaded)
        inherit.assert_not_called()

    def test_current_source_root_inherits_cross_set_verification(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            marker = source / "compliance" / "coverage" / "comprehensive-source.conf"
            marker.parent.mkdir(parents=True)
            marker.touch()
            records = [{"oracle_id": "current"}]
            inherited = [{"oracle_id": "current", "verification_status": "verified"}]
            context = SimpleNamespace(
                cards=source / "fixtures" / "card-support" / "2ED"
            )
            with (
                mock.patch.object(indexes.card_support, "load_records", return_value=records),
                mock.patch.object(
                    indexes.card_set, "inherit_verification", return_value=inherited
                ) as inherit,
            ):
                loaded = indexes.source_support_records(context, source)

        self.assertIs(inherited, loaded)
        inherit.assert_called_once_with(context, records)


if __name__ == "__main__":
    unittest.main()
