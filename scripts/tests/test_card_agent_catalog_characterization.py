"""Catalog binding/transport tests; the native proof has its own execution suite."""

from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import random
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

import card_agent_catalog_characterization as binding
import card_agent_reports as reports
import card_agent_review_evidence as evidence
import card_agent_store as store
from test_card_agent_characterization import example_baseline


class CatalogCharacterizationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.git("init", "--quiet")
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.baseline = example_baseline()
        self.write(binding.legacy.BASELINE, json.dumps(self.baseline, indent=2) + "\n")
        self.write(binding.legacy.CHARACTERIZATION, "// unchanged fixture owner\n")
        self.tool = "scripts/card_agent_catalog_identity.py"
        self.write(self.tool, "# fixture committed verifier source\n")
        self.base = self.commit("Accepted predecessor")
        self.write("fixtures/cards/sets/TST/audit.json", '{"cards":[]}\n')
        self.source = self.commit("Add source catalog")
        self.expected = copy.deepcopy(self.baseline)
        for case in self.expected["cases"]:
            case.update(event_chain_hash="d" * 64)
        self.write(binding.legacy.BASELINE, json.dumps(self.expected, indent=2) + "\n")
        self.target = self.commit("Generated proven characterization")
        artifacts = {}
        for role in sorted(binding.ROLES):
            path = self.root / (role + (".log" if role.endswith("log") else ".json"))
            path.write_text(json.dumps({"role": role, "fixture": "native authority is mocked only in this wrapper suite"}))
            artifacts[role] = reports.describe(path)
        self.record = {"contract": binding.NATIVE, "base_commit": self.base, "source_commit": self.source,
            "key": {"base_tree": self.git("rev-parse", self.base + "^{tree}"),
                    "source_tree": self.git("rev-parse", self.source + "^{tree}"),
                    "baseline_sha256": hashlib.sha256(binding.legacy.blob(self.repo, self.base, binding.legacy.BASELINE)).hexdigest(),
                    "workflow_commit": self.base, "tools": {self.tool: store.sha256(self.repo / self.tool)}},
            "artifacts": artifacts, "invocations": [{"phase": "fixture-only", "exit_code": 0}]}
        self.result = {"expected_baseline": self.expected,
            "summary": {"case_count": 24, "boundary_count": 258, "batch_count": 234,
                        "cases": copy.deepcopy(self.expected["cases"])},
            "correspondence": {"cards": [{"oracle_id": "fixture-oracle", "old_id": 1, "new_id": 100,
                                           "full_definition_equal": True}]}}
        self.verifier = mock.Mock(side_effect=lambda *args: copy.deepcopy(self.result))
        self.native = SimpleNamespace(__file__=str(self.repo / self.tool), verify=self.verifier)
        self.enterContext(mock.patch.dict("sys.modules", {"card_agent_catalog_identity": self.native}))

    def git(self, *args):
        return binding.publisher.git(self.repo, *args)

    def write(self, name, value):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(value)

    def commit(self, message):
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", message)
        return self.git("rev-parse", "HEAD")

    def check(self, record=None, target=None):
        return binding.check(self.repo, self.base, target or self.target, record or self.record)

    def documents(self, items):
        documents = {}
        for entry in items:
            self.assertLessEqual(len(entry["content"]), 32000)
            name, raw = evidence.decode_attachment(entry)
            self.assertLessEqual(len(raw), 256 * 1024)
            value = json.loads(raw)
            self.assertEqual(value["contract"], binding.FRAGMENT)
            documents.setdefault(value["document"], []).append(value)
        result = {}
        for name, chunks in documents.items():
            self.assertEqual([c["index"] for c in chunks], list(range(len(chunks))))
            self.assertTrue(all(c["count"] == len(chunks) for c in chunks))
            data = "".join(c["json_fragment"] for c in chunks).encode()
            self.assertTrue(all(c["document_size_bytes"] == len(data) and c["document_sha256"] == evidence.sha256(data) for c in chunks))
            result[name] = json.loads(data)
        return result

    def test_exact_target_invokes_full_verifier_and_delivers_honest_complete_summaries(self):
        checked = self.check()
        self.verifier.assert_called_once_with(self.repo, self.record)
        stable = checked["binding"]
        self.assertEqual(checked["review_items"], binding.review_items(stable))
        self.assertNotIn(str(self.root), json.dumps(stable))
        documents = self.documents(checked["review_items"])
        self.assertEqual(documents["proof"]["summary"], self.result["summary"])
        self.assertEqual(documents["proof"]["invocations"], self.record["invocations"])
        self.assertEqual(documents["correspondence"], self.result["correspondence"])
        self.assertIn("per-domain coverage/digests", documents["proof"]["scope_limit"])
        self.assertIn("Full ID/reference vectors and raw state/event exports", documents["proof"]["scope_limit"])
        self.assertIn("not model attachments", documents["proof"]["scope_limit"])
        self.assertEqual(documents["tooling"]["files"][0]["source_utf8"], (self.repo / self.tool).read_text())
        with mock.patch.object(self.native, "verify", side_effect=ValueError("full native comparison failed")):
            with self.assertRaisesRegex(ValueError, "full native"):
                self.check()

    def test_registry_restore_survives_output_relocation_and_keeps_review_identity(self):
        checked = self.check()
        stable = checked["binding"]
        database = self.root / "queue.sqlite"
        moved = self.root / "moved"
        moved.mkdir()
        with closing(store.connect(database)) as db, db:
            store.create_schema(db)
            for item in checked["artifacts"]:
                old = Path(item["path"])
                path = moved / old.name
                old.rename(path)
                store.register_artifact(db, path, item["media_type"])
            restored = binding.restore(db, stable)
            self.assertEqual(self.check(restored)["binding"], stable)
        changed = copy.deepcopy(stable)
        changed["proof"]["artifacts"]["base_log"]["sha256"] = "0" * 64
        changed["proof"]["invocations"][0]["exit_code"] = 1
        self.assertEqual(binding.identity(changed), binding.identity(stable))
        with closing(store.connect(database)) as db, self.assertRaises(ValueError):
            binding.restore(db, changed)

    def test_diagnostic_contract_changed_artifact_missing_group_and_tool_bytes_reject(self):
        for record in ({**self.record, "contract": "catalog-common-replay-v0"},
                       {**self.record, "status": "passed"},
                       {**self.record, "artifacts": {}}):
            with self.subTest(record=record.get("contract")), self.assertRaises(ValueError):
                self.check(record)
        for role in binding.ROLES:
            changed = copy.deepcopy(self.record)
            changed["artifacts"][role]["sha256"] = "f" * 64
            with self.subTest(role=role), self.assertRaises(ValueError):
                self.check(changed)
        changed = copy.deepcopy(self.record)
        changed["key"]["tools"][self.tool] = "f" * 64
        with self.assertRaisesRegex(ValueError, "committed tooling"):
            self.check(changed)

    def test_verifier_cannot_change_commands_identity_domains_or_target_bytes(self):
        for key, value in (("command_trace_hash", "f" * 64), ("case", "compliance/cases/other.mtg"), ("cluster", "different")):
            with self.subTest(key=key):
                changed = copy.deepcopy(self.result)
                changed["expected_baseline"]["cases"][0][key] = value
                with mock.patch.object(self.native, "verify", return_value=changed), self.assertRaises(ValueError):
                    self.check()
        self.write(binding.legacy.BASELINE, json.dumps(self.expected))
        target = self.commit("Noncanonical baseline bytes")
        with self.assertRaisesRegex(ValueError, "baseline bytes"):
            self.check(target=target)

    def test_source_target_runtime_case_and_baseline_drift_reject(self):
        self.write("crates/vizier-magic-state/src/state/other.rs", "// unrelated runtime change\n")
        target = self.commit("Extra target runtime")
        with self.assertRaisesRegex(ValueError, "only the exact baseline"):
            self.check(target=target)
        self.git("checkout", "--quiet", "--detach", self.source)
        self.write(self.baseline["cases"][0]["case"], "changed accepted fixture\n")
        source = self.commit("Changed case")
        self.write(binding.legacy.BASELINE, json.dumps(self.expected, indent=2) + "\n")
        target = self.commit("Baseline after changed case")
        changed = copy.deepcopy(self.record)
        changed["source_commit"] = source
        changed["key"]["source_tree"] = self.git("rev-parse", source + "^{tree}")
        with self.assertRaisesRegex(ValueError, "case changed"):
            self.check(changed, target)

    def test_review_fragments_preserve_large_correspondence_and_reject_overflow(self):
        checked = self.check()
        stable = copy.deepcopy(checked["binding"])
        stable["correspondence"] = {"definitions": [{"id": i, "name": "Oracle/ability owner " + str(i),
            "sha256": hashlib.sha256(str(i).encode()).hexdigest()} for i in range(3500)]}
        items = binding.review_items(stable)
        self.assertLessEqual(len(items), 16)
        self.assertEqual(self.documents(items)["correspondence"], stable["correspondence"])
        random_source = random.Random(42)
        stable["correspondence"] = {"unbounded": random_source.randbytes(400000).hex()}
        with self.assertRaisesRegex(ValueError, "attachment bounds|16-item"):
            binding.review_items(stable)


if __name__ == "__main__":
    unittest.main()
