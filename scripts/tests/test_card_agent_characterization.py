from __future__ import annotations

import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_characterization as characterization
import card_agent_validation_publication as publication


def example_baseline():
    return {"schema": 1, "hash_domains": {"event_chain": "events", "command_trace": "commands"},
            "cases": [{"cluster": f"cluster {i}", "card": f"card {i}",
                       "case": f"compliance/cases/sets/2ED/case-{i}.mtg",
                       "command_trace_hash": "a" * 64, "event_chain_hash": "b" * 64} for i in range(24)]}


def example_probe(baseline, *, changed=False):
    value = copy.deepcopy(baseline)
    value["normalization"] = "match_header.cardpack_hash=zero256"
    for case in value["cases"]:
        case.update(normalized_state_hash="d" * 64, normalized_wire_state_hex="010203",
                    normalized_wire_state_sha256=characterization.digest(bytes.fromhex("010203")),
                    cardpack_hash=("2" if changed else "1") * 64, ruleset_hash="3" * 64,
                    engine_build="4" * 64, format_hash="5" * 64)
        if changed:
            case["event_chain_hash"] = "e" * 64
    return value


class CharacterizationProofTests(unittest.TestCase):
    def setUp(self):
        self.baseline = example_baseline()
        self.base = example_probe(self.baseline)
        self.source = example_probe(self.baseline, changed=True)

    def test_private_state_is_not_part_of_the_retained_baseline(self):
        source = example_probe(self.baseline)
        for case in source["cases"]:
            case["cardpack_hash"] = "2" * 64
        self.assertEqual(
            characterization.prove(self.baseline, self.base, source), self.baseline
        )
        self.assertNotIn("state_hash", self.baseline["cases"][0])

    def test_legacy_baseline_state_hash_is_accepted_but_remains_well_formed(self):
        legacy = copy.deepcopy(self.baseline)
        for case in legacy["cases"]:
            case["state_hash"] = "c" * 64
        self.assertEqual(characterization.baseline_value(json.dumps(legacy).encode()), legacy)

        mixed = copy.deepcopy(legacy)
        del mixed["cases"][0]["state_hash"]
        with self.assertRaisesRegex(ValueError, "noncanonical characterization baseline case"):
            characterization.baseline_value(json.dumps(mixed).encode())

        malformed = copy.deepcopy(legacy)
        malformed["cases"][0]["state_hash"] = "not-a-hash"
        with self.assertRaisesRegex(ValueError, "noncanonical characterization baseline case"):
            characterization.baseline_value(json.dumps(malformed).encode())

    def test_every_semantic_difference_fails_closed(self):
        for field in (*characterization.IDENTITY, "command_trace_hash", "event_chain_hash",
                      "normalized_state_hash", "normalized_wire_state_hex", "normalized_wire_state_sha256",
                      "ruleset_hash", "engine_build", "format_hash"):
            with self.subTest(field=field):
                changed = copy.deepcopy(self.source)
                changed["cases"][0][field] = "f" * 64
                with self.assertRaises(ValueError):
                    characterization.prove(self.baseline, self.base, changed)
        for field in characterization.HASHES:
            changed = copy.deepcopy(self.base)
            changed["cases"][0][field] = "f" * 64
            with self.assertRaisesRegex(ValueError, "accepted base"):
                characterization.prove(self.baseline, changed, self.source)

    def test_count_order_domain_normalization_and_catalog_cause_are_required(self):
        variants = []
        for key, value in (("schema", 2), ("hash_domains", {}), ("normalization", "ruleset_hash=zero"),
                           ("cases", self.source["cases"][:-1]), ("cases", list(reversed(self.source["cases"])))):
            variants.append({**self.source, key: value})
        unchanged_catalog = copy.deepcopy(self.source)
        unchanged_catalog["cases"][0]["cardpack_hash"] = self.base["cases"][0]["cardpack_hash"]
        variants.append(unchanged_catalog)
        for value in variants:
            with self.assertRaises(ValueError):
                characterization.prove(self.baseline, self.base, value)


class CharacterizationRebaselineProofTests(unittest.TestCase):
    def setUp(self):
        self.baseline = example_baseline()
        self.base = example_probe(self.baseline)
        self.source = example_probe(self.baseline, changed=True)
        self.source["cases"][3].update(event_chain_hash="7" * 64, command_trace_hash="8" * 64,
                                       normalized_state_hash="9" * 64)

    def test_strict_proof_reports_a_semantic_difference(self):
        with self.assertRaises(characterization.SemanticDifference):
            characterization.prove(self.baseline, self.base, self.source)

    def test_rebaseline_records_the_candidates_hashes(self):
        refreshed = characterization.prove(self.baseline, self.base, self.source, rebaseline=True)
        self.assertEqual(refreshed["cases"][3]["event_chain_hash"], "7" * 64)
        self.assertEqual(refreshed["cases"][3]["command_trace_hash"], "8" * 64)
        self.assertEqual(refreshed["cases"][0]["event_chain_hash"], "e" * 64)

    def test_rebaseline_keeps_identity_base_and_structure_checks(self):
        renamed = copy.deepcopy(self.source)
        renamed["cases"][0]["card"] = "another card"
        with self.assertRaises(characterization.SemanticDifference):
            characterization.prove(self.baseline, self.base, renamed, rebaseline=True)
        drifted = copy.deepcopy(self.base)
        drifted["cases"][0]["event_chain_hash"] = "f" * 64
        with self.assertRaisesRegex(ValueError, "accepted base"):
            characterization.prove(self.baseline, drifted, self.source, rebaseline=True)
        for key, value in (("normalization", "ruleset_hash=zero"), ("cases", self.source["cases"][:-1])):
            with self.assertRaises(ValueError):
                characterization.prove(self.baseline, self.base, {**self.source, key: value}, rebaseline=True)
        tampered = copy.deepcopy(self.source)
        tampered["cases"][0]["normalized_wire_state_sha256"] = "f" * 64
        with self.assertRaises(ValueError):
            characterization.prove(self.baseline, self.base, tampered, rebaseline=True)


class CharacterizationRefreshTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.root = self.directory / "repo"
        self.root.mkdir()
        characterization.git(self.root, "init", "-q")
        characterization.git(self.root, "config", "user.name", "Test")
        characterization.git(self.root, "config", "user.email", "test@example.invalid")
        self.baseline = example_baseline()
        self.path = self.root / characterization.BASELINE
        self.path.parent.mkdir()
        self.path.write_text(json.dumps(self.baseline, indent=2) + "\n")
        self.hook = self.root / characterization.CHARACTERIZATION
        self.hook.parent.mkdir(parents=True)
        self.hook.write_text("// accepted diagnostic owner\n")
        (self.root / "engine.txt").write_text("accepted\n")
        self.base_commit = self.commit("Accepted")
        (self.root / "engine.txt").write_text("candidate\n")
        self.source_commit = self.commit("Candidate")
        characterization.git(self.root, "switch", "--detach")
        self.base_probe = example_probe(self.baseline)
        self.source_probe = example_probe(self.baseline, changed=True)
        self.calls = []
        self.counter = 0
        self.cache = self.directory / "cache"

    def commit(self, message):
        characterization.git(self.root, "add", ".")
        characterization.git(self.root, "commit", "-qm", message)
        return characterization.git(self.root, "rev-parse", "HEAD")

    def fake_probe(self, root, commit, output, label):
        self.calls.append((commit, label))
        return copy.deepcopy(self.base_probe if label == "base" else self.source_probe)

    def refresh(self):
        self.counter += 1
        with patch.object(characterization, "probe", side_effect=self.fake_probe):
            return characterization.refresh(self.root, self.directory / f"output-{self.counter}",
                                             base_commit=self.base_commit, cache_root=self.cache)

    def restore_baseline(self):
        self.path.write_text(json.dumps(self.baseline, indent=2) + "\n")

    def reset_event_hashes(self):
        for expected, observed in zip(
            self.baseline["cases"], self.source_probe["cases"], strict=True
        ):
            observed["event_chain_hash"] = expected["event_chain_hash"]

    def test_cache_rechecks_exact_proof_and_copies_both_exports(self):
        first = self.refresh()
        self.assertEqual(first["changed_state_hashes"], 24)
        self.assertFalse(first["cache_hit"])
        self.assertEqual(len(self.calls), 2)
        characterization.require_refresh(self.root, first)
        artifacts = characterization.retained_artifacts(self.directory / "output-1")
        self.assertEqual(len(artifacts), 4)
        self.restore_baseline()
        second = self.refresh()
        self.assertTrue(second["cache_hit"])
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(len(characterization.retained_artifacts(self.directory / "output-2")), 4)
        cache_path = self.cache / f"{second['cache_key']}.json"
        cache = json.loads(cache_path.read_text())
        cache["source"]["cases"][0]["normalized_wire_state_hex"] = "04"
        cache_path.write_text(json.dumps(cache))
        self.restore_baseline()
        with self.assertRaises(ValueError):
            self.refresh()
        self.assertEqual(json.loads(self.path.read_text()), self.baseline)

    def test_a_semantic_difference_is_rebaselined_and_accepted_by_the_publisher(self):
        self.reset_event_hashes()
        self.source_probe["cases"][5]["event_chain_hash"] = "7" * 64
        record = self.refresh()
        self.assertEqual(record["contract"], characterization.REBASELINE_CONTRACT)
        self.assertEqual(record["rebaselined_cases"], [self.baseline["cases"][5]["case"]])
        written = json.loads(self.path.read_text())
        self.assertEqual(written["cases"][5]["event_chain_hash"], "7" * 64)
        characterization.require_refresh(self.root, record)
        import card_agent_characterization_dispatch as dispatch
        dispatch.require_refresh(self.root, record)
        value = json.loads(self.path.read_text())
        value["cases"][5]["event_chain_hash"] = "6" * 64
        self.path.write_text(json.dumps(value, indent=2) + "\n")
        with self.assertRaisesRegex(ValueError, "publisher changed"):
            characterization.require_refresh(self.root, record)

    def test_compatibility_required_restores_the_strict_proof(self):
        self.reset_event_hashes()
        self.source_probe["cases"][5]["event_chain_hash"] = "7" * 64
        with patch.object(characterization, "COMPATIBILITY_REQUIRED", True):
            with self.assertRaises(characterization.SemanticDifference):
                self.refresh()
        self.restore_baseline()
        record = self.refresh()
        with patch.object(characterization, "COMPATIBILITY_REQUIRED", True), \
                self.assertRaisesRegex(ValueError, "requires the strict proof"):
            characterization.require_refresh(self.root, record)

    def test_a_rebased_candidate_may_carry_proven_but_not_arbitrary_recorded_hashes(self):
        self.source_probe["cases"][5]["event_chain_hash"] = "7" * 64
        self.refresh()
        self.source_commit = self.commit("Rebaselined publication")
        self.assertEqual(self.refresh()["contract"], characterization.REBASELINE_CONTRACT)
        value = json.loads(self.path.read_text())
        value["cases"][5]["event_chain_hash"] = "6" * 64
        self.path.write_text(json.dumps(value, indent=2) + "\n")
        self.commit("Arbitrary event hash")
        with self.assertRaisesRegex(ValueError, "unproven"):
            self.refresh()

    def test_rebased_previously_proven_hashes_are_checked_and_arbitrary_ones_rejected(self):
        self.refresh()
        self.source_commit = self.commit("Prior proven publication")
        record = self.refresh()
        self.assertEqual(record["changed_state_hashes"], 0)
        value = json.loads(self.path.read_text())
        value["cases"][0]["event_chain_hash"] = "f" * 64
        self.path.write_text(json.dumps(value))
        self.commit("Unproven state hash")
        with self.assertRaisesRegex(ValueError, "unproven"):
            self.refresh()

    def test_retained_refresh_rejects_stale_source_or_changed_baseline(self):
        record = self.refresh()
        stale = {**record, "source_commit": self.base_commit}
        with self.assertRaisesRegex(ValueError, "exact source"):
            characterization.require_refresh(self.root, stale)
        self.path.write_text(self.path.read_text().replace("e" * 64, "f" * 64))
        with self.assertRaisesRegex(ValueError, "proven characterization"):
            characterization.require_refresh(self.root, record)

    def test_retained_refresh_is_bound_to_current_head_index_and_worktree(self):
        record = self.refresh()
        self.commit("Proven baseline-only publication")
        characterization.require_refresh(self.root, record)
        engine = self.root / "engine.txt"
        engine.write_text("changed runtime\n")
        with self.assertRaisesRegex(ValueError, "current source tree"):
            characterization.require_refresh(self.root, record)
        characterization.git(self.root, "add", "engine.txt")
        engine.write_text("candidate\n")
        with self.assertRaisesRegex(ValueError, "current source tree"):
            characterization.require_refresh(self.root, record)
        engine.write_text("changed runtime\n")
        self.commit("Another runtime cannot reuse the proof")
        with self.assertRaisesRegex(ValueError, "current source tree"):
            characterization.require_refresh(self.root, record)

    def test_changed_tree_misses_cache_and_serialization_or_case_change_is_rejected(self):
        self.refresh()
        self.restore_baseline()
        (self.root / "engine.txt").write_text("another candidate\n")
        self.commit("Another candidate")
        self.assertFalse(self.refresh()["cache_hit"])
        self.assertEqual(len(self.calls), 4)
        self.restore_baseline()
        self.hook.write_text("// changed characterization\n")
        self.commit("Changed probe owner")
        with self.assertRaisesRegex(ValueError, "proof source"):
            self.refresh()
        self.assertEqual(len(self.calls), 4)

    def test_dirty_source_and_changed_commands_fail_before_probe(self):
        self.path.write_text("dirty")
        with self.assertRaisesRegex(ValueError, "clean exact"):
            self.refresh()
        self.restore_baseline()
        changed = copy.deepcopy(self.baseline)
        changed["cases"][0]["command_trace_hash"] = "f" * 64
        self.path.write_text(json.dumps(changed))
        self.commit("Changed commands")
        with patch.object(characterization, "COMPATIBILITY_REQUIRED", True), \
                self.assertRaisesRegex(ValueError, "identities, commands, or events"):
            self.refresh()
        self.assertEqual(self.calls, [])
        # Without the compatibility requirement a committed hash must still be proven.
        with self.assertRaisesRegex(ValueError, "unproven"):
            self.refresh()

    def test_diagnostic_hook_is_restored_after_success_and_failure(self):
        for fail in (False, True):
            output = self.directory / f"diagnostic-{fail}"
            output.mkdir()
            try:
                with characterization.diagnostic_tree(self.root, self.source_commit, output) as tree:
                    self.assertIn(b"card_agent_publication_probe", (tree / characterization.CHARACTERIZATION).read_bytes())
                    if fail:
                        raise RuntimeError("compile failed")
            except RuntimeError:
                self.assertTrue(fail)
            self.assertEqual(list(output.iterdir()), [])
            self.assertEqual(characterization.git(self.root, "status", "--porcelain"), "")
            self.assertEqual(self.hook.read_text(), "// accepted diagnostic owner\n")

    def test_prepared_tree_refresh_is_retained_and_restored_on_success_and_gate_failure(self):
        candidate = {"commit": self.source_commit, "tree": characterization.git(self.root, "rev-parse", "HEAD^{tree}"),
                     "base_commit": self.base_commit}
        for fail in (False, True):
            output = self.directory / f"publication-{fail}"
            output.mkdir()
            with patch.object(characterization, "probe", side_effect=self.fake_probe):
                try:
                    with publication.prepared(self.root, output, candidate, lambda command: None) as artifacts:
                        self.assertEqual(json.loads(self.path.read_text())["cases"][0]["event_chain_hash"], "e" * 64)
                        self.assertEqual(len(artifacts), 6)
                        if fail:
                            raise RuntimeError("gate failed")
                except RuntimeError:
                    self.assertTrue(fail)
            self.assertEqual(json.loads(self.path.read_text()), self.baseline)
            self.assertEqual(characterization.git(self.root, "rev-parse", "HEAD"), self.source_commit)
            self.assertIn(characterization.BASELINE, (output / "validation-publication.patch").read_text())

    def test_failed_proof_restores_and_retains_already_committed_publication(self):
        candidate = {"commit": self.source_commit, "tree": characterization.git(self.root, "rev-parse", "HEAD^{tree}"),
                     "base_commit": self.base_commit}
        output = self.directory / "failed-publication"
        output.mkdir()

        def publish(command):
            path = self.root / "fixtures/cardpacks/supported-playtest.manifest.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("{}\n")

        self.reset_event_hashes()
        self.source_probe["cases"][0]["normalized_state_hash"] = "f" * 64
        with patch.object(characterization, "probe", side_effect=self.fake_probe), \
                patch.object(characterization, "COMPATIBILITY_REQUIRED", True):
            with self.assertRaisesRegex(ValueError, "normalized_state_hash"):
                with publication.prepared(self.root, output, candidate, publish):
                    self.fail("unproven publication reached gate")
        self.assertEqual(characterization.git(self.root, "status", "--porcelain"), "")
        self.assertEqual(characterization.git(self.root, "rev-parse", "HEAD"), self.source_commit)
        self.assertIn("fixtures/cardpacks/supported-playtest.manifest.json", (output / "validation-publication.patch").read_text())

    def test_baseline_write_without_proof_is_quarantined(self):
        self.path.write_text(json.dumps({**self.baseline, "schema": 2}))
        with self.assertRaisesRegex(ValueError, "paired semantic proof"):
            publication.changed_paths(self.root)


class CharacterizationRuleQueryTests(unittest.TestCase):
    commit = CharacterizationRefreshTests.commit
    fake_probe = CharacterizationRefreshTests.fake_probe
    refresh = CharacterizationRefreshTests.refresh

    def setUp(self):
        CharacterizationRefreshTests.setUp(self)
        name, self.signature = next(iter(characterization.RULE_QUERY_PROOF_SOURCES.items()))
        self.query = self.root / name
        self.query.parent.mkdir(parents=True, exist_ok=True)
        self.original = b"// retained state declarations\n" + self.signature + b"    false\n}\n// retained sibling\n"
        self.query.write_bytes(self.original)
        self.base_commit = self.commit("Accepted rules query")
        self.query.write_bytes(self.original.replace(b"    false", b"    true"))
        self.source_commit = self.commit("Repair rules query")

    def test_query_body_reaches_paired_proof(self):
        self.refresh()
        self.assertEqual([label for _, label in self.calls], ["base", "source"])

    def test_query_exception_still_requires_semantic_equality(self):
        self.source_probe["cases"][0]["event_chain_hash"] = "f" * 64
        with patch.object(characterization, "COMPATIBILITY_REQUIRED", True), \
                self.assertRaisesRegex(ValueError, "event_chain_hash"):
            self.refresh()

    def test_query_exception_protects_signature_types_and_siblings(self):
        for before, after in ((b"-> bool", b"-> u8"),
                              (b"retained state", b"modified state"),
                              (b"retained sibling", b"modified sibling")):
            with self.subTest(before=before):
                self.query.write_bytes(self.original.replace(before, after))
                self.commit("Forbidden query boundary edit")
                with self.assertRaisesRegex(ValueError, "query"):
                    self.refresh()
        self.assertEqual(self.calls, [])


class CharacterizationTestOnlySourceTests(unittest.TestCase):
    commit = CharacterizationRefreshTests.commit
    fake_probe = CharacterizationRefreshTests.fake_probe
    refresh = CharacterizationRefreshTests.refresh
    restore_baseline = CharacterizationRefreshTests.restore_baseline
    reset_event_hashes = CharacterizationRefreshTests.reset_event_hashes

    def setUp(self):
        CharacterizationRefreshTests.setUp(self)
        self.wire = self.root / "crates/vizier-magic-wire/src/wire"
        self.wire.mkdir(parents=True)
        self.modules = {
            "checkpoint.rs": '#[cfg(test)]\n#[path = "checkpoint_tests.rs"]\nmod tests;\n',
            "checkpoint_tests.rs": '#[path = "checkpoint_evaluation_tests.rs"]\nmod evaluation_tests;\n',
            "checkpoint_evaluation_tests.rs": '#[path = "checkpoint_evaluation_draw_chain_tests.rs"]\nmod draw_chains;\n',
        }
        for name, text in self.modules.items():
            (self.wire / name).write_text(text)
        self.leaf = self.wire / "checkpoint_evaluation_draw_chain_tests.rs"
        self.leaf.write_text("#[test]\nfn retained_test() { let irrelevant_padding = 14; }\n")
        self.base_commit = self.commit("Accepted cfg(test)-only fixture")
        self.leaf.write_text("#[test]\nfn retained_test() { let irrelevant_padding = 5; }\n")
        self.source_commit = self.commit("Reduce test-only padding")

    def test_reviewed_leaf_reaches_full_paired_proof_and_remains_tree_bound(self):
        record = self.refresh()
        self.assertEqual([label for _, label in self.calls], ["base", "source"])
        self.assertEqual(record["changed_state_hashes"], 24)
        characterization.require_refresh(self.root, record)
        self.restore_baseline()
        self.leaf.write_text("#[test]\nfn retained_test() {}\n")
        self.commit("Another test-only edit")
        next_record = self.refresh()
        self.assertFalse(next_record["cache_hit"])
        self.assertNotEqual(record["cache_key"], next_record["cache_key"])
        self.assertEqual(len(self.calls), 4)

    def test_test_only_exception_never_waives_semantic_equality(self):
        self.reset_event_hashes()
        self.source_probe["cases"][0]["normalized_wire_state_hex"] = "04"
        with patch.object(characterization, "COMPATIBILITY_REQUIRED", True), \
                self.assertRaisesRegex(ValueError, "normalized_wire_state_hex"):
            self.refresh()
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(json.loads(self.path.read_text()), self.baseline)

    def test_production_sibling_probe_and_case_changes_still_reject(self):
        for name in ("crates/vizier-magic-wire/src/wire/record.rs",
                     "crates/vizier-magic-wire/src/wire/unreviewed_tests.rs",
                     "crates/vizier-magic-wire/Cargo.toml", characterization.CHARACTERIZATION,
                     "crates/vizier-protocol/src/lib.rs", "crates/vizier-magic-state/src/state/hash.rs",
                     "compliance/cases/sets/2ED/case-0.mtg", "compliance/cases/sets/2ED/case-0.check"):
            with self.subTest(name=name):
                path = self.root / name
                old = path.read_bytes() if path.exists() else None
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("changed guarded source\n")
                self.commit("Forbidden source edit")
                with self.assertRaisesRegex(ValueError, "proof source"):
                    self.refresh()
                if old is None:
                    path.unlink()
                else:
                    path.write_bytes(old)
                self.commit("Restore source")
        self.assertEqual(self.calls, [])

    def test_changed_module_wiring_or_parent_content_rejects(self):
        for name, original in self.modules.items():
            with self.subTest(name=name):
                (self.wire / name).write_text(original.replace("mod ", "pub mod "))
                self.commit("Change module wiring")
                with self.assertRaisesRegex(ValueError, "proof source"):
                    self.refresh()
                (self.wire / name).write_text(original)
                self.commit("Restore wiring")
        self.assertEqual(self.calls, [])

    def test_cfg_test_boundary_is_required_in_both_revisions(self):
        for guard in ("", '#[cfg(any(test, feature = "conformance"))]\n', "// #[cfg(test)]\n"):
            with self.subTest(guard=guard):
                (self.wire / "checkpoint.rs").write_text(self.modules["checkpoint.rs"].replace("#[cfg(test)]\n", guard))
                self.base_commit = self.commit("Baseline lacks exclusive cfg(test) boundary")
                self.leaf.write_text(self.leaf.read_text() + "// changed fixture\n")
                self.commit("Change fixture below unsupported boundary")
                with self.assertRaisesRegex(ValueError, r"cfg\(test\)"):
                    self.refresh()
        self.assertEqual(self.calls, [])

    def test_missing_executable_or_symlink_leaf_rejects(self):
        original = self.leaf.read_bytes()
        for change in ("missing", "executable", "symlink"):
            with self.subTest(change=change):
                if change == "missing":
                    self.leaf.unlink()
                elif change == "executable":
                    self.leaf.chmod(0o755)
                else:
                    self.leaf.unlink()
                    self.leaf.symlink_to("checkpoint_evaluation_tests.rs")
                self.commit("Change leaf file identity")
                with self.assertRaisesRegex(ValueError, "existing regular files"):
                    self.refresh()
                if self.leaf.is_symlink():
                    self.leaf.unlink()
                self.leaf.write_bytes(original)
                self.leaf.chmod(0o644)
                self.commit("Restore regular leaf")
        self.assertEqual(self.calls, [])


if __name__ == "__main__":
    unittest.main()
