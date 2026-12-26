from contextlib import contextmanager
from dataclasses import replace
import gc
from pathlib import Path
import shutil
import tempfile
import tomllib
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from mtg_compliance.cli import _select
from mtg_compliance.corpus import (
    CorpusError,
    _CaseSelection,
    ExecutionPolicy,
    _load_instances,
    _load_suites,
    _load_toml,
    _parse_case,
    _collector_sort_key,
    _valid_collector_number,
    _validate_coverage,
    _validate_set_case_ownership,
    apply_execution_policy,
)
from support import Corpus, check_corpus, pending_set_cases
from mtg_compliance.syntax import Limits, parse_document


ROOT = Path(__file__).resolve().parents[2]


class CorpusTests(unittest.TestCase):
    def test_provenance_inventory_accepts_both_collector_encodings(self) -> None:
        self.assertTrue(_valid_collector_number(3, 1))
        self.assertTrue(_valid_collector_number(3, "80a"))
        self.assertFalse(_valid_collector_number(3, 0))
        for printed in ("S7", "XLN-217", "VS"):
            self.assertTrue(_valid_collector_number(2, printed), printed)
        for invalid in ("", " 7", "7|a", "7\n"):
            self.assertFalse(_valid_collector_number(2, invalid), repr(invalid))

    def test_prefixed_collector_numbers_sort_after_plain_ones(self) -> None:
        printed = ["XLN-217", "S10", "10", "VS", "2a", "S7", "2"]
        self.assertEqual(
            ["2", "2a", "10", "S7", "S10", "VS", "XLN-217"],
            sorted(printed, key=_collector_sort_key),
        )

    @classmethod
    def setUpClass(cls) -> None:
        cls._portable_directory = tempfile.TemporaryDirectory()
        cls.portable_root = Path(cls._portable_directory.name).resolve() / "compliance"
        shutil.copytree(
            ROOT,
            cls.portable_root,
            ignore=shutil.ignore_patterns("__pycache__", "*.pyc"),
        )
        cls.root_corpus = Corpus.load(ROOT)
        cls.portable_corpus, cls.portable_failures = check_corpus(cls.portable_root)
        if cls.portable_corpus is None:
            raise AssertionError(cls.portable_failures)
        # Both corpora live until the process ends, and one step of the collector
        # can follow all of their links: seconds, charged to whichever test runs.
        gc.collect()
        gc.freeze()

    @classmethod
    def tearDownClass(cls) -> None:
        cls._portable_directory.cleanup()

    @contextmanager
    def changed_file(self, relative: str, source: str | None):
        path = self.portable_root / relative
        original = path.read_bytes() if path.is_file() else None
        if path.exists():
            path.unlink()
        if source is not None:
            path.write_text(source)
        try:
            yield self.portable_root
        finally:
            if path.exists():
                path.unlink()
            if original is not None:
                path.write_bytes(original)

    @contextmanager
    def one_case(self, relative: str, source: str | None):
        """A corpus of one case with the file `relative` changed, added or removed.

        The rules of a case are read before any suite, so it is corpus enough."""
        path = ROOT / relative
        with tempfile.TemporaryDirectory() as directory:
            copied = Path(directory).resolve() / "compliance"
            changed = copied / relative
            changed.parent.mkdir(parents=True)
            shutil.copy(ROOT / "corpus.conf", copied)
            for suffix in (".mtg", ".check"):
                shutil.copy(path.with_suffix(suffix), changed.parent)
            if source is None:
                changed.unlink()
            else:
                changed.write_text(source)
            yield copied

    def test_corpus_loads_and_shares_cases(self) -> None:
        corpus = self.root_corpus
        self.assertGreaterEqual(len(corpus.cases), 5)
        self.assertIn("foundation.life.bolt_damages_player", corpus.suite("foundation").case_ids)
        self.assertIn("foundation.life.bolt_damages_player", corpus.suite("set:2ED").case_ids)
        self.assertIn("foundation.life.bolt_damages_player", corpus.suite("set:ARN").case_ids)
        self.assertIn("foundation.life.bolt_damages_player", corpus.suite("set:ATQ").case_ids)
        foundation = {
            case_id for case_id in corpus.cases if case_id.startswith("foundation.")
        }
        set_cases = foundation | {
            case_id for case_id, case in corpus.cases.items() if "set:2ED" in case.tags
        }
        self.assertEqual(set(corpus.suite("foundation").case_ids), foundation)
        self.assertEqual(set(corpus.suite("comprehensive").case_ids), set(corpus.cases))
        self.assertEqual(set(corpus.suite("set:2ED").case_ids), set_cases)
        self.assertEqual(len(corpus.suite("portability").case_ids), 7)
        self.assertEqual(len(corpus.suite("all").case_ids), len(corpus.cases))
        self.assertEqual(len(set(corpus.suite("all").case_ids)), len(corpus.cases))
        self.assertEqual(
            corpus.suite("all").execution,
            ExecutionPolicy(checkpoint="final", replay="final"),
        )

    def test_suite_selection_unions_prefixes_and_tags_in_case_order(self) -> None:
        cases = {
            "set.A.first": SimpleNamespace(tags=("set:A", "shared")),
            "foundation.second": SimpleNamespace(tags=("shared",)),
            "set.B.third": SimpleNamespace(tags=("set:B",)),
            "portable.fourth": SimpleNamespace(tags=()),
        }
        selection = _CaseSelection(cases)
        self.assertEqual(selection.select(["foundation."], ["set:A", "shared"]),
                         ("set.A.first", "foundation.second"))
        self.assertEqual(selection.select(["set.", "set.A."], ["shared"]),
                         ("set.A.first", "foundation.second", "set.B.third"))
        self.assertEqual(selection.select(["foundation."], ["set:B"]),
                         ("foundation.second", "set.B.third"))
        self.assertEqual(selection.select(["missing"], ["missing"]), ())
        changed = dict(cases)
        changed["portable.fourth"] = SimpleNamespace(tags=("set:B",))
        self.assertEqual(_CaseSelection(changed).select([], ["set:B"]),
                         ("set.B.third", "portable.fourth"))

    def test_full_corpus_working_set_reuses_unchanged_parses(self) -> None:
        # setUpClass loads both actual roots. Check their entire working set
        # without repeating unrelated filesystem and coverage validation.
        # A cache smaller than the two roots evicts parses before reuse.
        with patch("mtg_compliance.corpus.parse_document", side_effect=AssertionError(
            "unchanged case was evicted from the parse cache"
        )):
            for corpus in (self.root_corpus, self.portable_corpus):
                for case in corpus.cases.values():
                    # A template is cached under its file's bytes, not its expansion.
                    source, expected = ((case.template[0].encode(), case.template[1].encode())
                                        if case.template else (case.source, case.expected_source))
                    self.assertIs(_parse_case(
                        corpus.root, case.input_path, case.expected_path,
                        source, expected, corpus.limits,
                    ), case)

    def test_exact_cases_are_deduplicated_in_suite_order(self) -> None:
        suite = self.root_corpus.suite("all")
        requested = [
            "set.ARN.ali_baba",
            "foundation.effects.activated_taps_target",
            "set.ARN.ali_baba",
        ]
        selected = _select(
            self.root_corpus,
            suite,
            SimpleNamespace(
                filter=None,
                case_ids=requested,
                tag=[],
                shard=None,
                repeat=1,
            ),
        )
        self.assertEqual(set(selected.case_ids), set(requested))
        self.assertEqual(len(selected.case_ids), 2)
        self.assertEqual(
            selected.case_ids,
            tuple(case_id for case_id in suite.case_ids if case_id in set(requested)),
        )

    def test_exact_case_must_belong_to_the_suite(self) -> None:
        with self.assertRaisesRegex(CorpusError, "case is not in suite"):
            _select(
                self.root_corpus,
                self.root_corpus.suite("foundation"),
                SimpleNamespace(
                    filter=None,
                    case_ids=["set.ARN.ali_baba"],
                    tag=[],
                    shard=None,
                    repeat=1,
                ),
            )

    def test_execution_policy_owns_final_persistence_checks(self) -> None:
        case = self.portable_root / "cases/foundation/01-life/bolt-damages-player.mtg"
        corpus = self.portable_corpus
        original = corpus.cases["foundation.life.bolt_damages_player"]
        transformed = apply_execution_policy(
            original,
            ExecutionPolicy(checkpoint="final", replay="final"),
            corpus.limits,
        )
        actions = transformed.input_document.statements[-1].children
        self.assertIsNotNone(actions)
        self.assertEqual(
            [statement.head[0].value for statement in actions[-2:]],
            ["checkpoint", "assert_replay"],
        )
        self.assertLessEqual(transformed.source.count(b"assert_replay;"), 1)
        self.assertEqual(transformed.input_path, case.resolve())

    def test_execution_policy_preserves_intermediate_checkpoint(self) -> None:
        corpus = self.portable_corpus
        original = corpus.cases["foundation.stack.counter_unless_paid_accepts_payment"]
        transformed = apply_execution_policy(
            original,
            ExecutionPolicy(checkpoint="final", replay="final"),
            corpus.limits,
        )
        self.assertEqual(original.source.count(b"checkpoint;"), 1)
        self.assertEqual(transformed.source.count(b"checkpoint;"), 2)
        self.assertEqual(transformed.source.count(b"assert_replay;"), 1)

    def test_execution_policy_obeys_input_byte_limit(self) -> None:
        corpus = self.portable_corpus
        original = corpus.cases["foundation.life.bolt_damages_player"]
        with self.assertRaisesRegex(CorpusError, "byte limit"):
            apply_execution_policy(
                original,
                ExecutionPolicy(checkpoint="final", replay="final"),
                replace(corpus.limits, input_bytes=len(original.source)),
            )

    def test_execution_policy_keeps_typed_facts_without_reparsing(self) -> None:
        corpus = self.portable_corpus
        original = corpus.cases["foundation.life.bolt_damages_player"]
        policy = ExecutionPolicy(checkpoint="final", replay="final")
        with patch("mtg_compliance.corpus.parse_document", side_effect=AssertionError("reparsed")):
            transformed = apply_execution_policy(original, policy, corpus.limits)
            repeated = apply_execution_policy(transformed, policy, corpus.limits)
        self.assertEqual(repeated.source, transformed.source)
        self.assertIs(transformed.input_document.statements[0], original.input_document.statements[0])
        reparsed = parse_document(transformed.source.decode(), "input", str(original.input_path))
        self.assertEqual(reparsed.semantic(), transformed.input_document.semantic())
        self.assertNotEqual(transformed.source, original.source)

    def test_execution_policy_checks_added_statements_and_narrower_bounds(self) -> None:
        original = self.portable_corpus.cases["foundation.life.bolt_damages_player"]
        policy = ExecutionPolicy(checkpoint="final", replay="final")

        def count(statements):
            return sum(1 + count(statement.children or ()) for statement in statements)

        limit = count(original.input_document.statements)
        for limits in (Limits(statements=limit), Limits(nested_blocks=0), Limits(list_items=0)):
            with self.subTest(limits=limits), self.assertRaises(CorpusError):
                apply_execution_policy(original, policy, limits)

    def test_execution_policy_rejects_non_nfc_rendered_escape(self) -> None:
        original = self.portable_corpus.cases["foundation.life.bolt_damages_player"]
        text = original.source.decode().replace('rules = "', 'rules = "e\\u0301', 1)
        document = parse_document(text, "input", str(original.input_path))
        source = replace(original, source=text.encode(), input_document=document)
        with self.assertRaisesRegex(CorpusError, "NFC"):
            apply_execution_policy(source, ExecutionPolicy(replay="final"), self.portable_corpus.limits)

    def test_repeated_manifest_loads_are_private_and_follow_edits(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "coverage.conf"
            path.write_text('[[cards]]\nname = "Lightning Bolt"\nfoundation_cases = ["a"]\n')
            first = _load_toml(path)
            first["cards"][0]["foundation_cases"].append("b")
            self.assertEqual(_load_toml(path)["cards"][0]["foundation_cases"], ["a"])
            path.write_text('[[cards]]\nname = "Lightning Bolt"\nfoundation_cases = []\n')
            self.assertEqual(_load_toml(path)["cards"][0]["foundation_cases"], [])

    def test_template_instances_load_as_set_cases(self) -> None:
        case = self.root_corpus.cases["set.ALA.court-archers.exalted"]
        self.assertEqual(case.tags, ("set:ALA", "class:instance"))
        self.assertIn(case.case_id, self.root_corpus.suite("all").case_ids)
        self.assertEqual(case.input_path, ROOT / "cases" / "sets" / "ALA" / "court-archers.exalted.mtg")
        template = self.root_corpus.cases["foundation.combat.exalted_strengthens_other_attacker"]
        self.assertIsNotNone(template.template)
        self.assertIn(b"compliance = 3;", template.source)

    def test_template_instances_are_refused_when_ill_formed(self) -> None:
        exalted = "foundation.combat.exalted_strengthens_other_attacker"
        good = {"id": "set.ALA.court-archers.exalted", "card": "Court Archers", "template": exalted}
        files = {case_id: case for case_id, case in self.portable_corpus.cases.items()
                 if "class:instance" not in case.tags}
        for manifests, reason in (
            ({"ALA": [good, good]}, "duplicate case id"),
            ({"ALA": [{**good, "id": "set.ALA.court-archers.bolt", "template": "foundation.life.bolt_damages_player"}]},
             "names no compliance = 4 template"),
            ({"CON": [good]}, "must start with"),
            ({"ALA": [{"id": "set.ALA.x.exalted"}]}, "malformed instance"),
            ({"ALA": [{**good, "bindings": {"bonus": True}}]}, "malformed instance"),
            ({"ALA": [{**good, "bindings": {"bonus": ""}}]}, "malformed instance"),
            ({"ALA": [{**good, "bindings": {"bonus": ["white"]}}]}, "malformed instance"),
            ({"ALA": [{**good, "bindings": {"nope": 1}}]}, "undeclared parameter"),
            ({"ALA": [{**good, "bindings": {"nope": "white"}}]}, "undeclared parameter"),
        ):
            with self.subTest(reason=reason), self.assertRaisesRegex(CorpusError, reason):
                _load_instances(self.portable_root, self.portable_corpus.limits, dict(files), manifests)
        loaded = dict(files)
        _load_instances(self.portable_root, self.portable_corpus.limits, loaded, {"ALA": [good]})
        self.assertEqual(loaded[good["id"]].tags, ("set:ALA", "class:instance"))

    def test_suite_rejects_unknown_execution_policy(self) -> None:
        relative = "suites/foundation.conf"
        source = (self.portable_root / relative).read_text().replace(
            'execution = { checkpoint = "final", replay = "final" }',
            'execution = { checkpoint = "every_action", replay = "final" }',
        )
        with self.changed_file(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "invalid checkpoint execution mode"):
                _load_suites(copied, {"suites": [relative]}, self.portable_corpus.cases)

    def test_set_case_rejects_authored_runner_directive(self) -> None:
        relative = "cases/sets/2ED/sol-ring-produces-two-mana.mtg"
        source = (self.portable_root / relative).read_text()
        before, after = source.rsplit("\n}", 1)
        source = f"{before}\n  checkpoint;\n}}{after}"
        with self.one_case(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "contains runner directive"):
                Corpus.load(copied)

    def test_removed_transport_runner_directive_is_rejected(self) -> None:
        relative = "cases/foundation/01-life/bolt-damages-player.mtg"
        source = (self.portable_root / relative).read_text()
        source = source.replace("actions {", "actions {\n  disconnect A;")
        with self.one_case(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "uses removed runner directive"):
                Corpus.load(copied)

    def test_foundation_runner_directive_requires_persistence_tag(self) -> None:
        relative = "cases/foundation/04-mana/bounded-x-counter-activation-payment.mtg"
        source = (self.portable_root / relative).read_text().replace(
            ', "persistence:variables"]', "]"
        )
        with self.one_case(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "exactly one persistence:<family>"):
                Corpus.load(copied)

    def test_foundation_persistence_tag_requires_checkpoint(self) -> None:
        relative = "cases/foundation/04-mana/bounded-x-counter-activation-payment.mtg"
        source = (self.portable_root / relative).read_text().replace(
            "  checkpoint;\n", "", 1
        )
        with self.one_case(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "family without a checkpoint"):
                Corpus.load(copied)

    def test_persistence_family_has_one_owner(self) -> None:
        # The rule is read before any suite, so the two owners are corpus enough.
        folder = Path("cases/foundation/04-mana")
        changed = "drain-power-chooses-each-land"
        with tempfile.TemporaryDirectory() as directory:
            copied = Path(directory).resolve() / "compliance"
            (copied / folder).mkdir(parents=True)
            shutil.copy(ROOT / "corpus.conf", copied)
            for stem in (changed, "bounded-x-counter-activation-payment"):
                for suffix in (".mtg", ".check"):
                    shutil.copy(ROOT / folder / f"{stem}{suffix}", copied / folder)
            path = copied / folder / f"{changed}.mtg"
            source = path.read_text()
            self.assertIn("persistence:mana-ability", source)
            path.write_text(
                source.replace("persistence:mana-ability", "persistence:variables")
            )
            with self.assertRaisesRegex(CorpusError, "owned by both"):
                Corpus.load(copied)

    def test_foundation_rejects_authored_replay_directive(self) -> None:
        relative = "cases/foundation/04-mana/bounded-x-counter-activation-payment.mtg"
        source = (self.portable_root / relative).read_text().replace(
            "  checkpoint;", "  checkpoint;\n  assert_replay;", 1
        )
        with self.one_case(relative, source) as copied:
            with self.assertRaisesRegex(
                CorpusError, "assert_replay, which is owned by suite execution policy"
            ):
                Corpus.load(copied)

    def test_foundation_rejects_trailing_runner_directive(self) -> None:
        relative = "cases/foundation/04-mana/bounded-x-counter-activation-payment.mtg"
        source = (self.portable_root / relative).read_text()
        before, after = source.rsplit("\n}", 1)
        source = f"{before}\n  checkpoint;\n}}{after}"
        with self.one_case(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "owned by suite execution policy"):
                Corpus.load(copied)

    def test_derived_suite_rejects_unknown_selection_policy(self) -> None:
        relative = "suites/foundation.conf"
        source = (self.portable_root / relative).read_text().replace(
            'select = { id_prefixes = ["foundation."] }',
            'select = { paths = ["cases/foundation"] }',
        )
        with self.changed_file(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "unknown selector"):
                _load_suites(copied, {"suites": [relative]}, self.portable_corpus.cases)

    def test_suite_cannot_mix_derived_and_explicit_membership(self) -> None:
        relative = "suites/foundation.conf"
        source = (self.portable_root / relative).read_text() + "cases = []\n"
        with self.changed_file(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "exactly one"):
                _load_suites(copied, {"suites": [relative]}, self.portable_corpus.cases)

    def test_copied_tree_has_no_repository_dependency(self) -> None:
        self.assertEqual(self.portable_failures, [])
        self.assertEqual(self.portable_corpus.cases.keys(), self.root_corpus.cases.keys())
        self.assertEqual(
            self.portable_corpus.suite("portability").case_ids,
            self.root_corpus.suite("portability").case_ids,
        )

    def test_exact_pending_set_case_allows_independent_card_lane(self) -> None:
        referenced = {"set.ARN.mountain"}
        owned = {"set.ARN.mountain", "set.ARN.pending_card"}
        self.assertEqual(
            _validate_set_case_ownership(
                "ARN",
                referenced,
                owned,
                frozenset({"set.ARN.pending_card"}),
            ),
            {"set.ARN.pending_card"},
        )
        with self.assertRaisesRegex(CorpusError, "tracker and owned cases differ"):
            _validate_set_case_ownership(
                "ARN",
                referenced,
                owned,
                frozenset({"set.ARN.not_present"}),
            )

    def test_case_requires_check_fixture(self) -> None:
        relative = "cases/foundation/01-life/bolt-damages-player.check"
        with self.one_case(relative, None) as copied:
            with self.assertRaisesRegex(CorpusError, "missing expected fixture"):
                Corpus.load(copied)

    def test_legacy_out_fixture_is_rejected(self) -> None:
        relative = "cases/foundation/01-life/bolt-damages-player.out"
        with self.one_case(relative, "{}\n") as copied:
            with self.assertRaisesRegex(CorpusError, r"legacy \.out fixture"):
                Corpus.load(copied)

    def test_check_alias_must_exist_in_paired_input(self) -> None:
        relative = "cases/foundation/01-life/bolt-damages-player.check"
        with self.one_case(
            relative, "legal; $missing.zone = battlefield;\n"
        ) as copied:
            with self.assertRaisesRegex(CorpusError, r"unknown object alias \$missing"):
                Corpus.load(copied)

    def validate_portable_coverage(self, root: Path) -> None:
        corpus = self.portable_corpus
        _validate_coverage(root, corpus.manifest, corpus.cases, corpus.suites, pending_set_cases())

    def test_missing_numbered_rule_fails_index_validation(self) -> None:
        relative = "coverage/comprehensive.conf"
        source = (self.portable_root / relative).read_text().rsplit("[[rules]]", 1)[0]
        with self.changed_file(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "count"):
                self.validate_portable_coverage(copied)

    def test_missing_unlimited_card_fails_inventory_validation(self) -> None:
        relative = "coverage/sets/2ED.conf"
        source = (self.portable_root / relative).read_text().rsplit("[[cards]]", 1)[0]
        with self.changed_file(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "count"):
                self.validate_portable_coverage(copied)

    def test_verified_card_requires_foundation_evidence(self) -> None:
        relative = "coverage/sets/2ED.conf"
        original = (self.portable_root / relative).read_text()
        blocks = original.split("[[cards]]")
        matching = [
            block for block in blocks[1:]
            if tomllib.loads("[[cards]]" + block)["cards"][0]["name"] == "Lightning Bolt"
        ]
        self.assertEqual(len(matching), 1)
        block = matching[0]
        card = tomllib.loads("[[cards]]" + block)["cards"][0]
        self.assertEqual(card["verification_status"], "verified")
        self.assertTrue(card["foundation_cases"])
        fields = [line for line in block.splitlines(keepends=True)
                  if line.startswith("foundation_cases = ")]
        self.assertEqual(len(fields), 1)
        changed = block.replace(fields[0], "foundation_cases = []\n", 1)
        source = original.replace(block, changed, 1)
        self.assertNotEqual(source, original)
        with self.changed_file(relative, source) as copied:
            with self.assertRaisesRegex(CorpusError, "evidence|verified gate"):
                self.validate_portable_coverage(copied)


if __name__ == "__main__":
    unittest.main()
