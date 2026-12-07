"""Proof tooling comes from the trusted workflow, not the engine target tree."""

import copy
import json
from pathlib import Path
import unittest
from unittest import mock

import test_card_agent_review_evidence as fixtures
import card_agent_characterization as characterization
import card_agent_characterization_provenance as provenance
import card_agent_review_evidence as evidence
import card_agent_semantic_gate as semantic
import card_agent_store as store
from test_card_agent_epoch_build import create_repo


class CharacterizationProvenanceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.ReviewEvidenceBindingTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.scope = self.fixture.db, self.fixture.repo, self.fixture.scope
        self.workflow, _ = create_repo(self.fixture.directory / "workflow")
        self.helper_bytes = Path(characterization.__file__).read_bytes()
        self.template_bytes = characterization.TEMPLATE.read_bytes()
        helper, template = self.workflow / provenance.HELPER, self.workflow / provenance.TEMPLATE
        helper.parent.mkdir()
        helper.write_bytes(self.helper_bytes)
        template.write_bytes(self.template_bytes)
        semantic.git(self.workflow, "add", ".")
        semantic.git(self.workflow, "commit", "-m", "Pin the trusted proof tooling")
        self.pin = semantic.git(self.workflow, "rev-parse", "HEAD")
        self.enterContext(mock.patch.object(characterization, "__file__", str(helper)))
        self.enterContext(mock.patch.object(characterization, "TEMPLATE", template))
        self.original = evidence.characterization_items(self.db, self.repo, self.scope, self.fixture.stages)

    def enriched(self):
        current = evidence.characterization_items(self.db, self.repo, self.scope, self.fixture.stages)
        return provenance.enrich(self.db, current)

    def retain(self, group):
        job = semantic.review_job(self.repo, self.fixture.base, self.fixture.target, "Epoch fixture", "epoch-fixture",
                                  {"stages": self.fixture.stages}, retained_evidence=group)
        with self.db:
            self.db.execute("INSERT OR IGNORE INTO waves VALUES('wave','FEM',?,1,?)", (self.fixture.base, store.now()))
            self.db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                "VALUES(?,'wave','semantic-review','D',1,'queued',?,?,?)",
                (job["job_id"], store.canonical_json(job), store.now(), store.now()))
        return job

    def test_exact_workflow_sources_are_delivered_separately_from_the_engine_target(self):
        result = self.enriched()
        self.assertEqual(result[:3], self.original)
        self.assertEqual(len(result), 4)
        metadata = json.loads(result[-1]["content"])
        self.assertEqual(metadata["tooling"]["workflow_commit"], self.pin)
        self.assertNotEqual(metadata["tooling"]["workflow_commit"], self.scope["target_commit"])
        self.assertEqual(metadata["tooling"]["workflow_tree"], semantic.git(self.workflow, "rev-parse", "HEAD^{tree}"))
        self.assertEqual(metadata["tooling"]["helper_sha256"], provenance.sha(self.helper_bytes))
        self.assertEqual(metadata["tooling"]["role"], "trusted-workflow-proof-verifier")
        self.assertIn("not the helper in the engine target", metadata["tooling"]["scope_limit"])
        _, data = evidence.decode_attachment(result[-1])
        retained = json.loads(data)
        self.assertEqual([item["source_utf8"].encode() for item in retained["files"]], [self.helper_bytes, self.template_bytes])
        provenance.checked(result[-1], json.loads(self.original[0]["content"])["proof_key"], json.loads(self.original[0]["content"])["binding"])
        materialized = evidence.materialize(result, self.fixture.directory / "delivered",
                                           target_commit=self.scope["target_commit"], target_tree=self.scope["target_tree"])
        self.assertEqual(Path(materialized[-1]["attachment"]["path"]).read_bytes(), data)

    def test_existing_legacy_review_and_self_hashed_proof_remain_byte_identical(self):
        job = self.retain(self.original)
        before = self.fixture.refresh["proof"].copy()
        with mock.patch.object(provenance, "capture", side_effect=AssertionError("must not regenerate retained evidence")):
            self.assertEqual(self.enriched(), self.original)
        characterization.require_refresh(self.repo, self.fixture.refresh)
        self.assertEqual(self.fixture.refresh["proof"], before)
        saved = self.db.execute("SELECT job_json FROM jobs WHERE id=?", (job["job_id"],)).fetchone()[0]
        self.assertEqual(json.loads(saved), job)
        with mock.patch.object(characterization.store, "sha256_bytes", return_value="0" * 64), self.assertRaises(ValueError):
            characterization.require_refresh(self.repo, self.fixture.refresh)

    def test_workflow_upgrade_does_not_relabel_or_spend_an_existing_review(self):
        first = self.enriched()
        job = self.retain(first)
        semantic.git(self.workflow, "commit", "--allow-empty", "-m", "Advance unrelated workflow tooling")
        self.assertNotEqual(semantic.git(self.workflow, "rev-parse", "HEAD"), self.pin)
        self.assertEqual(self.enriched(), first)
        rebuilt = semantic.review_job(self.repo, self.fixture.base, self.fixture.target, "Epoch fixture", "epoch-fixture",
                                       {"stages": self.fixture.stages}, retained_evidence=self.enriched())
        self.assertEqual(rebuilt, job)
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM jobs").fetchone()[0], 1)

    def test_dirty_or_uncommitted_proof_tooling_cannot_claim_a_workflow_pin(self):
        for name, original in ((provenance.HELPER, self.helper_bytes), (provenance.TEMPLATE, self.template_bytes)):
            path = self.workflow / name
            path.write_bytes(original + b"\n// uncommitted\n")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "committed workflow tooling"):
                provenance.enrich(self.db, self.original)
            path.write_bytes(original)
        path = self.workflow / provenance.HELPER
        path.write_bytes(self.helper_bytes + b"\n# different committed helper\n")
        semantic.git(self.workflow, "commit", "-am", "Change the proof helper")
        path.write_bytes(self.helper_bytes)
        with self.assertRaisesRegex(ValueError, "committed workflow tooling"):
            provenance.enrich(self.db, self.original)

    def test_corrupt_retained_tooling_is_rejected_instead_of_silently_replaced(self):
        group = self.enriched()
        job = self.retain(group)
        original = json.loads(group[-1]["content"])
        _, data = evidence.decode_attachment(group[-1])
        for field in ("source", "tree", "role", "binding"):
            payload = json.loads(data)
            binding = copy.deepcopy(original["binding"])
            if field == "source":
                payload["files"][0]["source_utf8"] += "\n# corruption\n"
            elif field == "tree":
                payload["workflow_tree"] = "0" * 40
            elif field == "role":
                payload["role"] = "target-engine"
            else:
                binding["target_commit"] = "0" * 40
            altered = evidence.attachment(provenance.LABEL, "characterization-workflow-tooling.json", json.dumps(payload).encode(), binding)
            envelope = json.loads(altered["content"])
            envelope["tooling"] = {key: value for key, value in payload.items() if key != "files"}
            altered = evidence.item(provenance.LABEL, envelope)
            changed_job = {**job, "evidence": [*job["evidence"][:-1], altered]}
            with self.db:
                self.db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(changed_job), job["job_id"]))
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.enriched()

    def test_epoch_packet_includes_the_provenance_attachment_without_changing_proof_checks(self):
        with mock.patch.object(evidence, "approval_items", return_value=[]), mock.patch.object(evidence, "foundation_items", return_value=[]), \
                mock.patch.object(evidence, "performance_items", return_value=[]), \
                mock.patch("card_agent_policy_evidence.items", return_value=[]):
            items = evidence.epoch_items(self.fixture.database, {"id": "epoch-fixture"}, [], self.repo,
                                         self.fixture.base, self.fixture.target, self.fixture.stages)
        self.assertEqual(items, self.enriched())
        self.assertEqual([entry["label"] for entry in items], [*provenance.LABELS, provenance.LABEL])


if __name__ == "__main__":
    unittest.main()
