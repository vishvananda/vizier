"""Codec authority is necessary, never a replacement for native equivalence."""
import copy
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_characterization as legacy
import card_agent_characterization_authority as authority
import card_agent_characterization_dispatch as dispatch
import card_agent_codec_transition as codec
import card_agent_codec_transition_sources as sources
from test_card_agent_characterization import example_baseline, example_probe


def binding(base="a" * 40, source="b" * 40):
    return {"base_commit": base, "source_commit": source, "old_state_codec": 44, "new_state_codec": 45,
            "event_codec": 32, "hash_profile": 30, "path_grant": [sources.TOPOLOGY],
            "authority_digest": "f" * 64}


def probe(baseline, *, changed=False):
    result = example_probe(baseline)
    result["contract"] = codec.PROBE_CONTRACT
    result["normalization"] = {"cardpack_hash": "zero256", "state_codec_version": 44}
    for case in result["cases"]:
        case.update(state_codec_version=45 if changed else 44, event_codec_version=32, state_hash_profile=30)
        case["state_hash"] = ("e" if changed else "c") * 64
        # Codec-only transitions need not change the cardpack header.
        case["cardpack_hash"] = "1" * 64
    return result


class CodecProofTests(unittest.TestCase):
    def setUp(self):
        self.baseline = example_baseline()
        self.base = probe(self.baseline)
        self.source = probe(self.baseline, changed=True)
        self.binding = binding()

    def test_exact_codec_only_normalization_preserves_the_behavior_baseline(self):
        result = codec.prove(self.baseline, self.base, self.source, self.binding)
        self.assertEqual(result, self.baseline)
        self.assertEqual(self.base["cases"][0]["cardpack_hash"], self.source["cases"][0]["cardpack_hash"])

    def test_every_nonapproved_semantic_header_and_wire_change_fails(self):
        for field in (*legacy.IDENTITY, "command_trace_hash", "event_chain_hash", "normalized_state_hash",
                      "normalized_wire_state_hex", "normalized_wire_state_sha256", "ruleset_hash", "engine_build",
                      "format_hash", "state_codec_version", "event_codec_version", "state_hash_profile"):
            with self.subTest(field=field):
                changed = copy.deepcopy(self.source)
                changed["cases"][0][field] = "f" * 64
                with self.assertRaises(ValueError):
                    codec.prove(self.baseline, self.base, changed, self.binding)
        for field in legacy.HASHES:
            changed = copy.deepcopy(self.base)
            changed["cases"][0][field] = "f" * 64
            with self.assertRaisesRegex(ValueError, "accepted base"):
                codec.prove(self.baseline, changed, self.source, self.binding)

    def test_schema_order_domain_extra_fields_and_false_numeric_values_fail(self):
        for field, value in (("normalization", {"cardpack_hash": "zero256", "state_codec_version": 45}),
                             ("schema", 2), ("hash_domains", {}), ("contract", "v1"),
                             ("cases", self.source["cases"][:-1]), ("cases", self.source["cases"][::-1])):
            with self.subTest(field=field), self.assertRaises(ValueError):
                codec.prove(self.baseline, self.base, {**self.source, field: value}, self.binding)
        for field, value in (("state_codec_version", True), ("ignored", "data")):
            changed = copy.deepcopy(self.source)
            changed["cases"][0][field] = value
            with self.assertRaises(ValueError):
                codec.prove(self.baseline, self.base, changed, self.binding)

    def test_full_native_bytes_checked_even_if_native_summary_hash_matches(self):
        changed = copy.deepcopy(self.source)
        changed["cases"][0]["normalized_wire_state_hex"] = "010204"
        changed["cases"][0]["normalized_wire_state_sha256"] = legacy.digest(bytes.fromhex("010204"))
        with self.assertRaisesRegex(ValueError, "normalized_wire_state_hex"):
            codec.prove(self.baseline, self.base, changed, self.binding)

    def test_json_cannot_mint_authority_and_ordinary_dispatch_is_unchanged(self):
        with self.assertRaisesRegex(ValueError, "actual host-resolved"):
            codec.require_binding(self.binding, Path.cwd(), self.binding["base_commit"], self.binding["source_commit"])
        with mock.patch.object(legacy, "refresh", return_value={"exact": "v1"}) as old:
            self.assertEqual(dispatch.refresh("root", "output", base_commit="base", authority=None), {"exact": "v1"})
            old.assert_called_once_with("root", "output", base_commit="base")
        with mock.patch.object(legacy, "require_refresh") as old:
            dispatch.require_refresh("root", {"contract": "card-characterization-refresh-v1"})
            old.assert_called_once()
        with self.assertRaisesRegex(ValueError, "actual host-resolved"):
            dispatch.require_refresh(Path.cwd(), {"contract": codec.CONTRACT, "status": "proven",
                "base_commit": self.binding["base_commit"], "source_commit": self.binding["source_commit"]})


class GitFixture(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.repo = self.directory / "repo"
        self.repo.mkdir()
        legacy.git(self.repo, "init", "-q")
        legacy.git(self.repo, "config", "user.name", "Test")
        legacy.git(self.repo, "config", "user.email", "test@example.invalid")
        self.write(sources.TOPOLOGY, "pub const MTG_STATE_CODEC_VERSION: CodecVersion = CodecVersion(44);\n// exact layout\n")
        self.write(sources.ROOT, "// production\n" + sources.ROOT_DECL + "\n")
        self.write(sources.PARENT, "use super::*;\n")
        self.write(legacy.CHARACTERIZATION, "// unchanged native fixture\n")
        self.write(legacy.BASELINE, json.dumps(example_baseline(), indent=2) + "\n")
        self.base = self.commit()
        self.write(sources.TOPOLOGY, "pub const MTG_STATE_CODEC_VERSION: CodecVersion = CodecVersion(45);\n// exact layout\n")
        self.source = self.commit()
        self.bound = binding(self.base, self.source)

    def write(self, name, text):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self):
        legacy.git(self.repo, "add", ".")
        legacy.git(self.repo, "commit", "-qm", "Exact fixture")
        return legacy.git(self.repo, "rev-parse", "HEAD")

    def check(self):
        self.bound["source_commit"] = self.source
        return sources.require_sources(self.repo, self.base, self.source, [], self.bound)


class CodecSourceTests(GitFixture):
    def test_constant_only_change_passes_but_even_adjacent_layout_change_fails(self):
        self.check()
        with (self.repo / sources.TOPOLOGY).open("a") as handle:
            handle.write("pub struct AddedLayout;\n")
        self.source = self.commit()
        with self.assertRaisesRegex(ValueError, "exactly the approved constant"):
            self.check()

    def add_test(self):
        self.leaf = sources.WIRE + "checkpoint_snow_mana_tests.rs"
        self.write(sources.PARENT, 'use super::*;\n\n#[path = "checkpoint_snow_mana_tests.rs"]\nmod snow_mana;\n\n')
        self.write(self.leaf, '#[test]\nfn exact_roundtrip() {}\n')
        self.bound["path_grant"] += [sources.PARENT, self.leaf]
        self.source = self.commit()

    def test_proven_cfg_test_leaf_and_declaration_only_parent_are_allowed(self):
        self.add_test()
        self.check()
        self.write(sources.PARENT, (self.repo / sources.PARENT).read_text() + "fn additional_parent_logic() {}\n")
        self.source = self.commit()
        with self.assertRaisesRegex(ValueError, "declaration-only"):
            self.check()

    def test_filename_or_path_grant_cannot_authorize_production_or_hash_changes(self):
        for name in (sources.ROOT, "crates/vizier-magic-state/src/state/hash.rs", "crates/vizier-magic-wire/src/wire/state.rs"):
            with self.subTest(name=name):
                legacy.git(self.repo, "switch", "--detach", self.source)
                self.write(name, "fn changed() {}\n")
                changed = self.commit()
                granted = {**self.bound, "path_grant": [*self.bound["path_grant"], name]}
                with self.assertRaises(ValueError):
                    sources.require_sources(self.repo, self.base, changed, [], granted)

    def test_missing_grant_duplicate_alternate_inclusion_and_symlink_fail(self):
        self.add_test()
        good = self.source
        self.bound["path_grant"].remove(self.leaf)
        with self.assertRaisesRegex(ValueError, "granted"):
            self.check()
        self.bound["path_grant"].append(self.leaf)
        for name, text in ((sources.PARENT, (self.repo / sources.PARENT).read_text() + '#[path = "checkpoint_snow_mana_tests.rs"]\nmod duplicate;\n'),
                           ("crates/vizier-magic/src/game.rs", '#[path = "../../vizier-magic-wire/src/wire/checkpoint_snow_mana_tests.rs"]\nmod imported;\n'),
                           (self.leaf, 'include!("unproven.rs");\n')):
            legacy.git(self.repo, "switch", "--detach", good)
            self.write(name, text)
            self.source = self.commit()
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.check()
        legacy.git(self.repo, "switch", "--detach", good)
        (self.repo / self.leaf).unlink()
        (self.repo / self.leaf).symlink_to("checkpoint_tests.rs")
        self.source = self.commit()
        with self.assertRaisesRegex(ValueError, "regular"):
            self.check()


class CodecRefreshTests(GitFixture):
    def setUp(self):
        super().setUp()
        self.calls = []
        self.host = object()
        self.enterContext(mock.patch.object(authority, "require_authority", return_value=self.bound))
        def fake_key(root, base, source, bound, workflow=None):
            return {"contract": codec.PROOF_CONTRACT, "workflow_commit": "a" * 40,
                "base_tree": legacy.git(root, "rev-parse", base + "^{tree}"),
                "source_tree": legacy.git(root, "rev-parse", source + "^{tree}"),
                "authority_digest": bound["authority_digest"]}
        self.enterContext(mock.patch.object(codec, "key", side_effect=fake_key))
        def fake_probe(root, commit, output, label, bound):
            self.calls.append(label)
            return probe(example_baseline(), changed=label == "source")
        self.enterContext(mock.patch.object(codec, "probe", side_effect=fake_probe))

    def refresh(self, name="first"):
        return codec.refresh(self.repo, self.directory / name, base_commit=self.base,
                             authority=self.host, cache_root=self.directory / "cache")

    def test_refresh_cache_and_retained_artifacts_recheck_full_proof(self):
        first = self.refresh()
        self.assertEqual(first["changed_state_hashes"], 24)
        self.assertEqual(self.calls, ["base", "source"])
        self.assertEqual(first["normalization"], codec.normalization(self.bound))
        codec.require_refresh(self.repo, first, authority=self.host)
        self.assertEqual(len(dispatch.retained_artifacts(self.directory / "first")), 4)
        self.write(legacy.BASELINE, json.dumps(example_baseline(), indent=2) + "\n")
        second = self.refresh("second")
        self.assertTrue(second["cache_hit"])
        self.assertEqual(self.calls, ["base", "source"])
        codec.require_refresh(self.repo, second, authority=self.host)
        cached = self.directory / "cache" / (second["cache_key"] + ".json")
        value = json.loads(cached.read_bytes())
        value["source"]["cases"][0]["event_chain_hash"] = "f" * 64
        cached.write_text(json.dumps(value))
        self.write(legacy.BASELINE, json.dumps(example_baseline(), indent=2) + "\n")
        with self.assertRaisesRegex(ValueError, "old-state semantics"):
            self.refresh("corrupt")

    def test_retained_proof_rejects_mutated_source_authority_probe_and_baseline(self):
        record = self.refresh()
        codec.require_refresh(self.repo, record, authority=self.host)
        self.write("unexpected", "changed\n")
        with self.assertRaisesRegex(ValueError, "stale"):
            codec.require_refresh(self.repo, record, authority=self.host)
        (self.repo / "unexpected").unlink()
        with self.assertRaisesRegex(ValueError, "authority"):
            codec.require_refresh(self.repo, {**record, "authority": {}}, authority=self.host)
        changed = example_baseline()
        changed["cases"][0]["event_chain_hash"] = "f" * 64
        self.write(legacy.BASELINE, json.dumps(changed, indent=2) + "\n")
        with self.assertRaisesRegex(ValueError, "publisher changed"):
            codec.require_refresh(self.repo, record, authority=self.host)
        (self.directory / "first" / "source-probe.json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "evidence changed"):
            codec.require_refresh(self.repo, record, authority=self.host)

    def test_cli_resolves_readonly_host_with_exact_peer_selection(self):
        database = self.directory / "queue.sqlite"
        sqlite3.connect(database).close()
        args = ["dispatch", "--root", str(self.repo), "--output", str(self.directory / "cli"),
            "--base-commit", self.base, "--database", str(database), "--candidate-id", "codec:g1",
            "--candidate-id", "retained-peer:g1", "--epoch-id", "epoch"]
        def resolve(db, ids, root, base, source, *, epoch_id):
            self.assertEqual((ids, root, base, source, epoch_id),
                (["codec:g1", "retained-peer:g1"], self.repo, self.base, self.source, "epoch"))
            with self.assertRaises(sqlite3.OperationalError):
                db.execute("CREATE TABLE forbidden(id)")
            return self.host
        with mock.patch.object(sys, "argv", args), mock.patch.object(authority, "resolve_many", side_effect=resolve), \
                mock.patch.object(dispatch, "refresh", return_value={}) as refresh, mock.patch("builtins.print"):
            dispatch.main()
            self.assertIs(refresh.call_args.kwargs["authority"], self.host)


if __name__ == "__main__":
    unittest.main()
