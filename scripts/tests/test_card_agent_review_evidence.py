from __future__ import annotations

import copy
import hashlib
from contextlib import closing
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_characterization as characterization
import card_agent_review_evidence as evidence
import card_agent_review as review
import card_agent_optimistic_execution as execution
import card_agent_semantic_gate as semantic
import card_agent_store as store
from test_card_agent_characterization import example_baseline, example_probe
from test_card_agent_epoch_build import create_repo


class ReviewAttachmentTests(unittest.TestCase):
    def test_large_consolidation_evidence_reaches_review_without_truncation(self):
        original = {'cases': [{'case': f'case-{n}', 'base': 'ab' * 32, 'source': 'cd' * 32}
                              for n in range(350)]}
        receipt = {'manifest': {'packets': []}, 'review': {}, 'validation': {}, 'normalization': [],
                   'characterization': original, 'commit': 'a' * 40, 'tree': 'b' * 40,
                   'batch_id': 'transport-fixture', 'scope': ['crates/vizier-magic/src/game.rs']}
        before = copy.deepcopy(receipt)
        job = execution.review_job(receipt)
        entry = next(item for item in job['evidence'] if item['label'] == 'characterization')
        expected = json.dumps(original, sort_keys=True).encode()
        self.assertGreater(len(expected), 32000)
        self.assertLess(len(entry['content']), 32000)
        self.assertEqual(evidence.decode_attachment(entry)[1], expected)
        with tempfile.TemporaryDirectory() as directory:
            delivered = evidence.materialize([entry], Path(directory) / 'evidence',
                                             target_commit=receipt['commit'], target_tree=receipt['tree'])
            self.assertEqual(Path(delivered[0]['attachment']['path']).read_bytes(), expected)
        self.assertEqual(receipt, before)

    def test_a_full_batch_shares_evidence_items_and_keeps_every_packet(self):
        """Batch 508abecc (2026-09-25): 16 packets and four common items exceeded the 16-item review bound."""
        packets = [{'job': {'job_id': f'packet-{n}', 'cards': ['x' * 900]}, 'candidate': {'commit': f'{n:040x}'}}
                   for n in range(16)]
        receipt = {'manifest': {'packets': packets}, 'review': {}, 'validation': {}, 'normalization': [],
                   'characterization': {}, 'commit': 'a' * 40, 'tree': 'b' * 40,
                   'batch_id': 'full-batch-fixture', 'scope': ['crates/vizier-magic/src/game.rs']}
        job = execution.review_job(receipt)
        labels = [item['label'] for item in job['evidence']]
        self.assertLessEqual(len(labels), 16)
        self.assertEqual(labels[:4], ['consolidation', 'validation', 'normalization', 'characterization'])
        carried = []
        for item in job['evidence'][4:]:
            decoded = evidence.decode_attachment(item)
            carried.extend(json.loads(decoded[1] if decoded else item['content']))
        self.assertEqual(carried, packets)
        # A batch that fits keeps one item per packet, as before.
        small = execution.review_job({**receipt, 'manifest': {'packets': packets[:3]}})
        self.assertEqual([item['label'] for item in small['evidence']][4:], ['candidate-0', 'candidate-1', 'candidate-2'])

    def test_every_configured_batch_cap_fits_the_review_contract(self):
        """The largest batch each integrator cap admits reaches review within the contract's item bound.

        The 2026-09-25 block: 16 packets and four common items made 20 items against a bound of 16.
        """
        import card_agent_optimistic as staging
        import card_agent_optimistic_integrator as integrator
        paths = {key: f'/fixture/{key}' for key in integrator.REQUIRED}

        def cap(key):
            size = 1
            while True:
                try:
                    integrator.configuration({**paths, key: size + 1, 'min_cases_only_batch': 1})
                except ValueError:
                    return size
                size += 1

        caps = {key: cap(key) for key in ('batch_size', 'cases_only_batch_size')}
        self.assertEqual(caps['cases_only_batch_size'], staging.MAX_BATCH_PACKETS)
        # The builder's bound is the contract's: one item more is refused.
        limit = execution.REVIEW_EVIDENCE_ITEMS
        empty = {'label': 'x', 'content': '', 'sha256': hashlib.sha256(b'').hexdigest()}
        bare = execution.review_job({'manifest': {'packets': []}, 'review': {}, 'validation': {}, 'normalization': [],
                                     'commit': 'a' * 40, 'tree': 'b' * 40, 'batch_id': 'bound-fixture',
                                     'scope': ['crates/vizier-magic/src/game.rs']})
        review.parse_job({**bare, 'evidence': [empty] * limit})
        with self.assertRaises(ValueError):
            review.parse_job({**bare, 'evidence': [empty] * (limit + 1)})
        for key, size in caps.items():
            with self.subTest(cap=key, packets=size):
                packets = [{'job': {'job_id': f'packet-{n}', 'cards': ['x' * 900]},
                            'candidate': {'commit': f'{n:040x}'}} for n in range(size)]
                # Every common item the builder can add: vocabulary, consolidation, validation,
                # normalization and characterization.
                receipt = {'manifest': {'packets': packets}, 'vocabulary': {'added': []}, 'review': {},
                           'validation': {}, 'normalization': [], 'characterization': {},
                           'commit': 'a' * 40, 'tree': 'b' * 40, 'batch_id': key.replace('_', '-') + '-cap-fixture',
                           'scope': ['crates/vizier-magic/src/game.rs']}
                job = execution.review_job(receipt)
                self.assertEqual(review.parse_job(job), job)
                self.assertLessEqual(len(job['evidence']), limit)
                carried = []
                for item in job['evidence'][5:]:
                    decoded = evidence.decode_attachment(item)
                    value = json.loads(decoded[1] if decoded else item['content'])
                    carried.extend(value if isinstance(value, list) else [value])
                self.assertEqual(carried, packets)

    def test_approval_bundle_preserves_original_bytes_and_scopes(self):
        scope = {"target_commit": "a" * 40, "target_tree": "b" * 40}
        originals = []
        for number in range(5):
            originals.extend([
                evidence.item(f"owner-approval-{number}", {"binding": scope, "coverage": "prior-replacement-scope"}),
                evidence.attachment(f"owner-approval-{number}-manifest", "repair-manifest.json",
                                    b'{ "original": "bytes retained" }\n', scope)])
        bundled = evidence.bundle_approvals(originals, scope)
        with tempfile.TemporaryDirectory() as directory:
            result = evidence.materialize([bundled], Path(directory) / "evidence",
                                          target_commit="a" * 40, target_tree="b" * 40)
            decoded = json.loads(Path(result[0]["attachment"]["path"]).read_bytes())
        self.assertEqual([v["original"] for v in decoded["entries"]], originals)
        self.assertEqual(decoded["entries"][1]["artifact_json"], '{ "original": "bytes retained" }\n')
        self.assertEqual(decoded["entries"][0]["value"]["coverage"], "prior-replacement-scope")
        with self.assertRaisesRegex(ValueError, "binding"):
            evidence.bundle_approvals(originals, {"target_commit": "c" * 40})
        with self.assertRaisesRegex(ValueError, "digest"):
            evidence.bundle_approvals([{**originals[0], "sha256": "0" * 64}], scope)
        with self.assertRaisesRegex(ValueError, "256 KiB"):
            evidence.bundle_approvals(originals * 400, scope)

    def test_original_export_bytes_are_local_without_entering_prompt_metadata(self):
        data = json.dumps({"wire": "010203" * 10000}).encode()
        entry = evidence.attachment("raw-proof", "base-probe.json", data, {"target_commit": "a" * 40})
        self.assertLess(len(entry["content"]), 32000)
        with tempfile.TemporaryDirectory() as directory:
            result = evidence.materialize([entry], Path(directory) / "evidence")
            self.assertEqual(Path(result[0]["attachment"]["path"]).read_bytes(), data)
            self.assertEqual(result[0]["attachment"]["sha256"], evidence.sha256(data))
            self.assertNotIn("010203", json.dumps(result))
            self.assertNotIn("data", result[0])

    def test_corrupt_oversized_or_escaping_attachments_fail_closed(self):
        entry = evidence.attachment("proof", "source-probe.json", b'{"ok":true}', {})
        for key, value in (("name", "../escape.json"), ("size_bytes", 9999999),
                           ("size_bytes", 1), ("sha256", "0" * 64), ("data", "not base64")):
            modified = json.loads(entry["content"])
            modified["artifact"][key] = value
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                evidence.decode_attachment(evidence.item("proof", modified))
        with self.assertRaisesRegex(ValueError, "256 KiB"):
            evidence.attachment("large", "proof.json", b"x" * (evidence.MAX_ATTACHMENT_BYTES + 1), {})
        with self.assertRaisesRegex(ValueError, "digest"):
            evidence.decode_attachment({**entry, "sha256": "0" * 64})
        self.assertIsNone(evidence.decode_attachment(evidence.item("text", {"ordinary": "evidence"})))

    def test_materialized_attachment_matches_the_review_checkout(self):
        entry = evidence.attachment("proof", "proof.json", b"{}", {
            "target_commit": "a" * 40, "target_tree": "b" * 40,
        })
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            evidence.materialize([entry], root / "matching", target_commit="a" * 40, target_tree="b" * 40)
            for index, (commit, tree) in enumerate((("c" * 40, "b" * 40), ("a" * 40, "c" * 40))):
                with self.assertRaisesRegex(ValueError, "different target"):
                    evidence.materialize([entry], root / f"stale-{index}", target_commit=commit, target_tree=tree)

    def test_all_delivered_evidence_changes_review_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            repo, base = create_repo(Path(directory) / "repo")
            (repo / "README.md").write_text("change\n")
            semantic.git(repo, "commit", "-am", "Change")
            target = semantic.git(repo, "rev-parse", "HEAD")
            args = (repo, base, target, "Epoch", "epoch-lineage", {})
            ordinary = semantic.review_job(*args)
            first = semantic.review_job(*args, retained_evidence=[evidence.item("proof", {"value": 1})])
            second = semantic.review_job(*args, retained_evidence=[evidence.item("proof", {"value": 2})])
            self.assertEqual(len({value["job_id"] for value in (ordinary, first, second)}), 3)
            self.assertEqual(first["lineage_id"], second["lineage_id"])
            self.assertEqual(first, review.parse_job(first))
            with self.assertRaisesRegex(ValueError, "1–16"):
                semantic.review_job(*args, retained_evidence=[evidence.item(f"proof-{i}", {}) for i in range(16)])

    def test_runner_rejects_bad_attachment_before_starting_model_or_worktree(self):
        from test_card_agent_astra import review as runner, review_job
        entry = evidence.attachment("invalid", "proof.json", b"{}", {})
        value = json.loads(entry["content"])
        value["artifact"]["sha256"] = "0" * 64
        job = {**review_job(), "evidence": [evidence.item("invalid", value)]}
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(runner, "git", return_value="a" * 40) as git, patch.object(runner, "bounded_run") as run:
                with self.assertRaisesRegex(ValueError, "digest"):
                    runner.run(job, Path(directory) / "attempt", agent=Path("/unused-test-agent"))
                run.assert_not_called()
                self.assertFalse(any(call.args[0] == "worktree" for call in git.call_args_list))


class ReviewEvidenceBindingTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name)
        self.repo, _ = create_repo(self.directory / "repo")
        self.baseline = example_baseline()
        self.path = self.repo / characterization.BASELINE
        self.path.parent.mkdir()
        self.path.write_text(json.dumps(self.baseline, indent=2) + "\n")
        hook = self.repo / characterization.CHARACTERIZATION
        hook.parent.mkdir(parents=True)
        hook.write_text("// immutable probe owner\n")
        self.base = self.commit("Accepted baseline")
        (self.repo / "README.md").write_text("candidate runtime\n")
        self.source = self.commit("Candidate runtime")
        self.base_probe = example_probe(self.baseline)
        self.source_probe = example_probe(self.baseline, changed=True)
        self.output = self.directory / "proof"
        with patch.object(characterization, "probe", side_effect=lambda root, commit, output, label:
                          copy.deepcopy(self.base_probe if label == "base" else self.source_probe)):
            self.refresh = characterization.refresh(self.repo, self.output, base_commit=self.base)
        self.target = self.commit("Proven baseline publication")
        self.scope = evidence.binding(self.repo, self.base, self.target)
        self.database = self.directory / "queue.sqlite"
        self.db = store.connect(self.database)
        self.addCleanup(self.db.close)
        store.create_schema(self.db)
        self.artifacts = characterization.retained_artifacts(self.output)
        with self.db:
            for value in self.artifacts:
                store.register_artifact(self.db, Path(value["path"]), value["media_type"])
        self.stages = [{"stage": "characterization", "status": "passed", "characterization_artifacts": self.artifacts}]

    def test_long_approval_lineage_leaves_room_for_exact_performance(self):
        approvals = [evidence.item(f"owner-approval-{i}", {"binding": self.scope}) for i in range(10)]
        proofs = [evidence.item(f"proof-{i}", {}) for i in range(5)]
        measured = evidence.item("candidate-performance", {})
        import card_agent_epoch_performance as performance
        import card_agent_policy_evidence as policy
        import card_agent_characterization_provenance as provenance
        with patch.object(performance, "items", return_value=None), \
             patch.object(evidence, "characterization_items", return_value=proofs), \
             patch.object(provenance, "enrich", side_effect=lambda db, values: values), \
             patch.object(evidence, "approval_items", return_value=approvals), \
             patch.object(evidence, "foundation_items", return_value=[]), \
             patch.object(evidence, "performance_items", return_value=[measured]), \
             patch.object(policy, "items", return_value=[]):
            values = evidence.epoch_items(self.database, {"id": "epoch"}, [], self.repo,
                                          self.base, self.target, self.stages)
        self.assertEqual(values[:5], proofs)
        self.assertEqual(values[-1], measured)
        entries = [v for value in values[5:-1]
                   for v in json.loads(evidence.decode_attachment(value)[1])["entries"]]
        self.assertEqual([v["original"] for v in entries], approvals)
        job = semantic.review_job(self.repo, self.base, self.target, "Review", "lineage", {},
                                  retained_evidence=values + [evidence.item("exact-performance", {})])
        self.assertEqual(len(job["evidence"]), 13)

    def commit(self, message):
        semantic.git(self.repo, "add", ".")
        semantic.git(self.repo, "commit", "-m", message)
        return semantic.git(self.repo, "rev-parse", "HEAD")

    def artifact(self, name, value):
        path = self.directory / name
        path.write_text(json.dumps(value))
        with self.db:
            digest = store.register_artifact(self.db, path, "application/json")
        return {"path": str(path), "sha256": digest, "media_type": "application/json"}

    def test_summary_and_raw_exports_prove_the_exact_target_and_base(self):
        items = evidence.characterization_items(self.db, self.repo, self.scope, self.stages)
        self.assertEqual([value["label"] for value in items],
                         ["characterization-proof", "characterization-base-export", "characterization-source-export"])
        summary = json.loads(items[0]["content"])
        self.assertTrue(all(summary["checked"].values()))
        self.assertEqual(summary["binding"]["target_tree"], self.scope["target_tree"])
        self.assertEqual(summary["binding"]["source_commit"], self.source)
        self.assertEqual(summary["target_baseline_sha256"], evidence.sha256(self.path.read_bytes()))
        self.assertEqual(len(summary["cases"]), 24)
        self.assertNotIn("normalized_wire_state_hex", items[0]["content"])
        self.assertIn("ruleset_hash and all other fields remain unchanged", summary["normalization"])
        for value, label in zip(items[1:], ("base", "source"), strict=True):
            _, data = evidence.decode_attachment(value)
            self.assertEqual(data, (self.output / f"{label}-probe.json").read_bytes())

    def test_changed_baseline_target_base_or_artifact_cannot_enter_packet(self):
        with self.assertRaisesRegex(ValueError, "accepted base"):
            evidence.characterization_items(self.db, self.repo, evidence.binding(self.repo, self.source, self.target), self.stages)
        with self.assertRaisesRegex(ValueError, "target binding"):
            evidence.characterization_items(self.db, self.repo, {**self.scope, "target_tree": "a" * 40}, self.stages)
        with self.assertRaisesRegex(ValueError, "lacks delivered proof"):
            evidence.characterization_items(self.db, self.repo, self.scope, [])
        (self.repo / "README.md").write_text("another runtime\n")
        self.commit("Stale source")
        with self.assertRaisesRegex(ValueError, "target binding"):
            evidence.characterization_items(self.db, self.repo, self.scope, self.stages)
        semantic.git(self.repo, "switch", "--detach", self.target)
        self.path.write_text(self.path.read_text().replace("e" * 64, "f" * 64))
        with self.assertRaisesRegex(ValueError, "proven characterization"):
            evidence.characterization_items(self.db, self.repo, self.scope, self.stages)
        semantic.git(self.repo, "restore", "--", characterization.BASELINE)
        (self.output / "source-probe.json").write_text("corrupt")
        with self.assertRaisesRegex(ValueError, "missing or corrupt"):
            evidence.characterization_items(self.db, self.repo, self.scope, self.stages)

    def test_reconciliation_uses_current_proof_not_stale_inherited_stage(self):
        inherited = [{**self.stages[0], "stage": "rebase-characterization"}]
        (self.repo / "README.md").write_text("exact approved reconciliation patch\n")
        current = self.commit("Approved reconciliation fixture patch")
        scope = evidence.binding(self.repo, self.base, current)
        with self.assertRaisesRegex(ValueError, "stale for the current source tree"):
            evidence.characterization_items(self.db, self.repo, scope, inherited)
        output = self.directory / "reconciliation-proof"
        with patch.object(characterization, "probe", side_effect=lambda root, commit, output, label:
                          copy.deepcopy(self.base_probe if label == "base" else self.source_probe)):
            refreshed = characterization.refresh(self.repo, output, base_commit=self.base)
        self.assertEqual(refreshed["changed_state_hashes"], 0)
        self.assertEqual(semantic.git(self.repo, "status", "--porcelain"), "")
        artifacts = characterization.retained_artifacts(output)
        with self.db:
            for value in artifacts:
                store.register_artifact(self.db, Path(value["path"]), value["media_type"])
        stages = inherited + [{"stage": "reconciliation-characterization", "status": "passed",
                               "characterization_artifacts": artifacts}]
        items = evidence.characterization_items(self.db, self.repo, scope, stages)
        summary = json.loads(items[0]["content"])
        self.assertEqual(summary["binding"]["source_commit"], current)
        self.assertEqual(summary["binding"]["target_commit"], current)
        self.assertEqual(summary["proof_sha256"], refreshed["proof"]["sha256"])
        self.assertEqual(len(items), 3)
        # Selecting the new stage does not bypass exact-tree validation or
        # fall back to a different proof when the newest one is stale.
        (self.repo / "README.md").write_text("unapproved later change\n")
        later = self.commit("Changed after proof")
        with self.assertRaisesRegex(ValueError, "stale for the current source tree"):
            evidence.characterization_items(self.db, self.repo, evidence.binding(self.repo, self.base, later), stages)

    def test_typed_characterization_payload_is_independent_of_stage_label(self):
        renamed = {**self.stages[0], "stage": "future-integration-purpose-proof"}
        ordinary = evidence.characterization_items(self.db, self.repo, self.scope, self.stages)
        self.assertEqual(evidence.characterization_items(self.db, self.repo, self.scope, [renamed]), ordinary)
        invalid_dir = self.directory / "invalid-record"
        invalid_dir.mkdir()
        path = invalid_dir / "characterization-refresh.json"
        value = json.loads((self.output / path.name).read_text())
        value["contract"] = "another-untrusted-proof-v1"
        path.write_text(json.dumps(value))
        with self.db:
            digest = store.register_artifact(self.db, path, "application/json")
        corrupt = {**renamed, "characterization_artifacts": [{"path": str(path), "sha256": digest,
                                                            "media_type": "application/json"}]}
        with self.assertRaisesRegex(ValueError, "refresh record contract"):
            evidence.characterization_items(self.db, self.repo, self.scope, self.stages + [corrupt])
        # An unsuccessful stage never supplies a proof, even with this payload.
        self.assertEqual(evidence.characterization_items(self.db, self.repo, self.scope,
                         self.stages + [{**corrupt, "status": "failed"}]), ordinary)

    def test_performance_reports_retain_measurements_and_expose_candidate_only_scope(self):
        candidate = {"id": "candidate:g1", "commit_hash": self.source, "tree_hash": semantic.git(self.repo, "rev-parse", f"{self.source}^{{tree}}"),
                     "base_commit": self.base, "bundle_digest": "a" * 64}
        performance = {"schema": 1, "source": {"revision": self.target, "dirty": False},
                       "workloads": {"ordinary_two_player": {"transition": {"p95_ns": 498971}}}}
        measured = self.artifact("performance-o2.json", performance)
        publication = self.artifact("validation-publication.json", {"status": "prepared", "candidate_commit": self.source,
                       "candidate_tree": candidate["tree_hash"], "validation_commit": self.target, "validation_tree": self.scope["target_tree"]})
        verified = self.artifact("verification.json", {"status": "passed", "candidate_commit": self.source,
                     "candidate_tree": candidate["tree_hash"], "base_commit": self.base, "bundle_sha256": "a" * 64,
                     "retained_artifacts": [measured, publication]})
        context = {"candidate": candidate, "job": {"evidence": {"performance_workloads": ["o2"]}}}
        # Isolate only the candidate lookup; artifacts still use their real registered digests.
        class Connection:
            def execute(inner, query, args=()):
                if query.startswith("SELECT report_digest FROM validations"):
                    return type("Row", (), {"fetchone": lambda _: {"report_digest": verified["sha256"]}})()
                return self.db.execute(query, args)
        values = evidence.performance_items(Connection(), [context], self.repo, self.scope)
        packet = json.loads(values[0]["content"])
        self.assertEqual(packet["coverage"], "exact-target-tree")
        self.assertEqual(packet["measurement"], performance)
        changed_scope = {**self.scope, "target_tree": "b" * 40}
        packet = json.loads(evidence.performance_items(Connection(), [context], self.repo, changed_scope)[0]["content"])
        self.assertEqual(packet["coverage"], "candidate-only")
        candidate["tree_hash"] = "c" * 40
        with self.assertRaisesRegex(ValueError, "stale"):
            evidence.performance_items(Connection(), [context], self.repo, self.scope)

    def test_owner_receipt_covers_only_exact_applied_manifest_and_candidates(self):
        from test_card_agent_store import seed_job
        from card_agent_review import digest
        seed_job(self.database)
        review_receipt = {"result": {"decision": "repair", "findings": []}}
        with self.db:
            self.db.execute("UPDATE jobs SET result_json=? WHERE id='job-1'", (json.dumps(review_receipt),))
        epoch = {"id": "epoch-test"}
        job = {"job_id": "repair", "base_ref": self.base, "claims": {"serialized_boundaries": ["artifact-codec", "version-migration"]},
               "contract_spec": "catalog 188->189; manifest 162->163; retain existing histories"}
        manifest = {"epoch_id": epoch["id"], "review_id": "job-1", "replacements": [{"candidate_id": "old:g1", "commit": self.base, "job": job}]}
        manifest_artifact = self.artifact("repair-manifest.json", manifest)
        supervisor = self.artifact("supervisor-receipt.json", {"decision": "owner-review"})
        approval = {"manifest_sha256": manifest_artifact["sha256"], "approved_by": "Owner",
                    "review_receipt_digest": digest(review_receipt),
                    "serialized_boundaries": job["claims"]["serialized_boundaries"],
                    "supervisor_receipt_digest": supervisor["sha256"], "compatibility_decision": job["contract_spec"]}
        payload = {"manifest_digest": manifest_artifact["sha256"], "owner_approval": approval,
                   "replacements": [{"old": "old:g1", "new": "repair:g2"}]}
        with self.db:
            store.record_event(self.db, "epoch", epoch["id"], "epoch-repair-owner-authorized", approval)
            store.record_event(self.db, "epoch", epoch["id"], "epoch-repair-applied", payload)
        context = {"candidate": {"id": "repair:g2"}, "job": job}
        packet = evidence.approval_items(self.db, epoch, [context], self.scope)
        self.assertEqual(json.loads(packet[0]["content"])["owner_approval"], approval)
        self.assertEqual(json.loads(evidence.decode_attachment(packet[1])[1]), manifest)
        unrelated = {**context, "candidate": {"id": "unrelated:g1"}}
        self.assertEqual(evidence.approval_items(self.db, epoch, [unrelated], self.scope), [])
        changed = {**context, "job": {**job, "contract_spec": "wider unapproved scope"}}
        with self.assertRaisesRegex(ValueError, "selected candidate job"):
            evidence.approval_items(self.db, epoch, [changed], self.scope)
        with self.db:
            store.record_event(self.db, "epoch", epoch["id"], "epoch-repair-applied", {
                "replacements": [{"old": "repair:g2", "new": "new-repair:g1"}], "owner_approval": None,
            })
        current = {"candidate": {"id": "new-repair:g1"}, "job": {"job_id": "new-repair"}}
        class Connection:
            def execute(inner, query, args=()):
                if query.startswith("SELECT job_id,base_commit FROM candidates"):
                    return type("Row", (), {"fetchone": lambda _: {"job_id": "repair", "base_commit": self.base}})()
                return self.db.execute(query, args)
        packet = evidence.approval_items(Connection(), epoch, [current], self.scope)
        summary = json.loads(packet[0]["content"])
        self.assertEqual(summary["coverage"], "prior-replacement-scope")
        self.assertEqual(summary["approved_candidate_ids"], ["repair:g2"])
        self.assertEqual(summary["selected_replacement_lineage"]["repair:g2"]["new-repair:g1"][0]["new"], "new-repair:g1")
        self.assertIn("not new job authority", summary["scope_limit"])


class FreshFoundationEvidenceTests(unittest.TestCase):
    def setUp(self):
        from test_card_agent_foundation_admission import FoundationAdmissionTests
        from test_card_agent_epoch_build import epoch
        self.fixture = FoundationAdmissionTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.database, self.repo = self.fixture.db, self.fixture.repo
        self.plan, self.decision_path = self.fixture.planned()
        self.admitted = self.fixture.admit(self.plan)
        self.db = store.connect(self.database)
        self.addCleanup(self.db.close)
        with self.db:
            # Reuse the fixture's immutable candidate bundle at the trusted
            # validation boundary; this test does not execute Rust validation.
            candidate = json.loads(self.db.execute("SELECT metadata_json FROM candidates WHERE job_id=?",
                (self.fixture.source["job_id"],)).fetchone()[0])
            candidate["job_id"] = self.admitted["job_id"]
            self.candidate_id = store.record_candidate(self.db, self.admitted["job_id"], None, candidate)
            self.db.execute("UPDATE candidates SET status='verified' WHERE id=?", (self.candidate_id,))
            self.db.execute("UPDATE jobs SET status='verified-candidate',candidate_json=? WHERE id=?",
                (store.canonical_json(candidate), self.admitted["job_id"]))
        manifest = epoch.freeze_epoch(self.database, self.fixture.base, {"test": "v1"},
            self.fixture.root / "foundation-epoch.json", candidate_ids=[self.candidate_id], max_cards=12, **self.fixture.scope)
        self.epoch = dict(self.db.execute("SELECT * FROM epochs WHERE id=?", (manifest["epoch_id"],)).fetchone())
        self.context = epoch.candidate_context(self.db, self.candidate_id)
        semantic.git(self.repo, "-c", "advice.detachedHead=false", "switch", "--quiet", "--detach", candidate["commit"])
        self.scope = evidence.binding(self.repo, self.fixture.base, candidate["commit"])

    def items(self, context=None):
        return evidence.foundation_items(self.db, self.epoch, [context or self.context], self.scope)

    def test_exact_admission_decision_and_assignment_reach_the_epoch_review(self):
        from card_agent_epoch_checkpoint import artifact
        from card_agent_foundation_intake_contract import context
        header, _ = context(self.plan)
        before = [(row[0], row[1]) for row in self.db.execute("SELECT job_json,result_json FROM jobs ORDER BY id")]
        items = evidence.epoch_items(self.database, self.epoch, [self.context], self.repo,
                                     self.fixture.base, self.scope["target_commit"], [])
        self.assertEqual(len(items), 3)
        summary = json.loads(items[0]["content"])
        self.assertEqual(summary["binding"], self.scope)
        self.assertEqual(summary["candidate_id"], self.candidate_id)
        self.assertEqual(summary["job_digest"], review.digest(self.context["job"]))
        self.assertEqual(summary["authority"], header["authority"])
        self.assertEqual(summary["compatibility_decision"], json.loads(self.decision_path.read_bytes())["result"]["compatibility"])
        self.assertEqual(summary["coverage"], "selected-job-scope")
        self.assertIn("not proof of candidate behavior", summary["scope_limit"])
        self.assertEqual(evidence.decode_attachment(items[1])[1], artifact(self.db, self.admitted["receipt_digest"]).read_bytes())
        source = json.loads(evidence.decode_attachment(items[2])[1])
        self.assertEqual(source["review_receipt_json"].encode("utf-8"), self.decision_path.read_bytes())
        self.assertEqual(source["review_job"], self.plan)
        self.assertEqual(source["implementation_job"], self.context["job"])
        packet = semantic.review_job(self.repo, self.fixture.base, self.scope["target_commit"],
            "Fresh foundation", "foundation-review-boundary", {}, retained_evidence=items)
        self.assertEqual(len(packet["evidence"]), 4)
        # Eight performance reports, three characterization items and one
        # operational-policy item still fit the unchanged 16-item packet cap.
        full = semantic.review_job(self.repo, self.fixture.base, self.scope["target_commit"],
            "Fresh foundation", "foundation-review-boundary", {}, retained_evidence=items +
            [evidence.item(f"other-{number}", {}) for number in range(12)])
        self.assertEqual(len(full["evidence"]), 16)
        self.assertEqual(before, [(row[0], row[1]) for row in self.db.execute("SELECT job_json,result_json FROM jobs ORDER BY id")])

    def test_changed_candidate_job_or_selection_cannot_borrow_foundation_authority(self):
        for field, changed in (("job", {**self.context["job"], "contract_spec": "unapproved wider grant"}),
                ("candidate", {**self.context["candidate"], "tree_hash": "0" * 40}),
                ("candidate", {**self.context["candidate"], "id": "unrelated:g1"})):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "selected candidate"):
                self.items({**self.context, field: changed})
        with self.db:
            self.db.execute("UPDATE epoch_candidates SET disposition='quarantined' WHERE candidate_id=?", (self.candidate_id,))
        with self.assertRaisesRegex(ValueError, "selected candidate"):
            self.items()

    def test_tampered_admission_source_or_decision_receipts_fail_closed(self):
        from card_agent_epoch_checkpoint import artifact
        from card_agent_foundation_intake_contract import context
        header, _ = context(self.plan)
        for path in (artifact(self.db, self.admitted["receipt_digest"]), self.decision_path,
                     artifact(self.db, header["source_digest"])):
            original = path.read_bytes()
            try:
                path.write_bytes(b"{}")
                with self.subTest(path=path.name), self.assertRaises(ValueError):
                    self.items()
            finally:
                path.write_bytes(original)
        self.assertEqual(len(self.items()), 3)

    def test_missing_workset_link_or_wrong_lane_cannot_export_authority(self):
        with self.db:
            self.db.execute("UPDATE card_worksets SET implementation_job_id=NULL WHERE implementation_job_id=?",
                            (self.admitted["job_id"],))
        with self.assertRaisesRegex(ValueError, "admission proof"):
            self.items()
        with self.db:
            self.db.execute("UPDATE card_worksets SET implementation_job_id=? WHERE review_job_id=?",
                            (self.admitted["job_id"], self.plan["job_id"]))
            self.db.execute("UPDATE lane_epochs SET lane_id='b' WHERE epoch_id=?", (self.epoch["id"],))
        with self.assertRaisesRegex(ValueError, "another lane"):
            self.items()


if __name__ == "__main__":
    unittest.main()
