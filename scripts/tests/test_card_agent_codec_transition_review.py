"""Review transport names the separate proof and rechecks host authority."""

import copy
from contextlib import closing
import json
from pathlib import Path
from unittest import TestCase, mock

import card_agent_characterization_authority as authority
import card_agent_codec_transition as codec
import card_agent_review_evidence as evidence
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_profiles import lane_receipt
import test_card_agent_review_evidence as fixtures


def tooling(test, directory):
    repo, _ = fixtures.create_repo(directory / "workflow")
    paths = repo / "scripts"
    paths.mkdir()
    hashes = {}
    for name in codec.TOOLS:
        data = (codec.SCRIPTS / name).read_bytes()
        (paths / name).write_bytes(data)
        hashes["scripts/" + name] = evidence.sha256(data)
    semantic.git(repo, "add", ".")
    semantic.git(repo, "commit", "-qm", "Pin codec proof tooling")
    test.enterContext(mock.patch.object(codec, "SCRIPTS", paths))
    return {"workflow_commit": semantic.git(repo, "rev-parse", "HEAD"),
            "workflow_tree": semantic.git(repo, "rev-parse", "HEAD^{tree}"), "tools": hashes}


class CodecTransitionReviewTests(TestCase):
    def setUp(self):
        self.fixture = fixtures.ReviewEvidenceBindingTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.f = self.fixture
        self.epoch = {"id": "exact-selected-epoch"}
        self.contexts = [{"candidate": {"id": "selected-candidate"}}]
        self.host = object()  # Deliberately not the JSON authority in the proof.
        self.bound = {"authority_digest": "a" * 64, "manifest_digest": "b" * 64,
            "approval_receipt_digest": "c" * 64, "manifest": {"exact": "retained replacement grant"},
            "approval_receipt": {"result": {"compatibility": {"decision": "retain-pinned-engine"}}},
            "approval": {"approved_by": "astra:retained-planner"}}
        self.record = {**copy.deepcopy(self.f.refresh),
            "contract": "card-characterization-codec-transition-refresh-v1", "authority": self.bound,
            "normalization": {"cardpack_hash": "zero256", "state_codec_version": {"base": 44, "source": 45, "common": 44}}}
        # The producer and host authority have their own real proof tests. This
        # transport fixture stubs only those boundaries, never the artifact
        # registry/digests, selected-ID dispatch or delivered attachment checks.
        proof = json.loads((self.f.output / "paired-proof.json").read_bytes())
        proof["key"]["contract"] = "card-characterization-codec-transition-proof-v1"
        proof["key"].update(tooling(self, self.f.directory))
        for old, new in zip(proof["base"]["cases"], proof["source"]["cases"], strict=True):
            old["state_hash"] = "6" * 64
            new["state_hash"] = "6" * 64
        self.record["proof"] = self.f.artifact("codec-proof.json", proof)
        self.record["base_probe"] = self.f.artifact("codec-base-probe.json", proof["base"])
        self.record["source_probe"] = self.f.artifact("codec-source-probe.json", proof["source"])
        self.refresh = self.f.artifact("characterization-refresh.json", self.record)
        self.stages = [{"stage": "reconciliation-characterization", "status": "passed",
                        "characterization_artifacts": [self.refresh]}]
        self.resolve = self.enterContext(mock.patch.object(authority, "resolve_many", return_value=self.host))
        self.checked = self.enterContext(mock.patch.object(authority, "require_authority", return_value=self.bound))
        self.verify = self.enterContext(mock.patch.object(codec, "require_refresh"))

    def items(self, *, stages=None):
        return evidence.characterization_items(self.f.db, self.f.repo, self.f.scope,
            stages if stages is not None else self.stages, epoch=self.epoch, contexts=self.contexts)

    def test_separate_normalization_raw_probes_and_full_decision_are_delivered(self):
        result = self.items()
        self.assertEqual([item["label"] for item in result], ["codec-transition-characterization-proof",
            "codec-transition-base-export", "codec-transition-source-export", "codec-transition-authority",
            "codec-transition-workflow-tooling",
            *("codec-transition-workflow-tooling:scripts/" + name for name in codec.TOOLS)])
        tooling = {label: data for label, data in map(evidence.decode_attachment, result[4:])}
        header = json.loads(tooling.pop("codec-transition-workflow-tooling.json"))
        self.assertEqual([entry["path"] for entry in header["files"]], ["scripts/" + name for name in codec.TOOLS])
        self.assertEqual(sorted(tooling), sorted(name + ".json" for name in codec.TOOLS))
        for name in codec.TOOLS:
            source = json.loads(tooling[name + ".json"])
            self.assertEqual(source["path"], "scripts/" + name)
            self.assertEqual(source["source_utf8"], (codec.SCRIPTS / name).read_text())
        summary = json.loads(result[0]["content"])
        self.assertEqual(summary["normalization"], self.record["normalization"])
        self.assertIn("No other header", summary["normalization_limit"])
        self.assertIn("not unchanged raw codec headers", summary["scope_limit"])
        self.assertTrue(all(summary["checked"].values()))
        self.resolve.assert_called_once_with(self.f.db, ["selected-candidate"], self.f.repo,
            self.f.base, self.f.source, epoch_id=self.epoch["id"])
        self.assertIs(self.verify.call_args.kwargs["authority"], self.host)
        for entry, role in zip(result[1:3], ("base_probe", "source_probe"), strict=True):
            self.assertEqual(evidence.decode_attachment(entry)[1],
                             Path(self.record[role]["path"]).read_bytes())
        labelled = {item["label"]: item for item in result}
        self.assertEqual(json.loads(evidence.decode_attachment(labelled["codec-transition-authority"])[1]), self.bound)
        delivered = json.loads(evidence.decode_attachment(labelled["codec-transition-workflow-tooling"])[1])
        self.assertEqual(delivered["workflow_commit"], summary["proof_key"]["workflow_commit"])
        self.assertEqual(delivered["role"], "trusted-workflow-proof-verifier")
        self.assertEqual({item["path"]: item["sha256"] for item in delivered["files"]}, summary["proof_key"]["tools"])
        self.assertTrue(all(len(item["content"]) <= 32000 for item in result))
        self.assertEqual(self.items(), result)

    def test_registered_artifacts_survive_removed_original_output_paths(self):
        from pathlib import Path
        import card_agent_reports as reports
        for role in ("proof", "base_probe", "source_probe"):
            original = Path(self.record[role]["path"])
            retained = self.f.directory / ("retained-" + role + ".json")
            retained.write_bytes(original.read_bytes())
            with self.f.db:
                self.f.db.execute("UPDATE artifacts SET uri=? WHERE digest=?", (str(retained), self.record[role]["sha256"]))
            original.unlink()
        result = self.items()
        checked_record = self.verify.call_args.args[1]
        for role in ("proof", "base_probe", "source_probe"):
            self.assertEqual(checked_record[role], reports.describe(Path(checked_record[role]["path"])))
            self.assertNotEqual(checked_record[role]["path"], self.record[role]["path"])
        self.assertEqual(len(result), 5 + len(codec.TOOLS))

    def test_missing_selected_or_retained_authority_and_corrupt_proof_fail_closed(self):
        with self.assertRaisesRegex(ValueError, "selected epoch"):
            evidence.characterization_items(self.f.db, self.f.repo, self.f.scope, self.stages)
        self.resolve.return_value = None
        with self.assertRaisesRegex(ValueError, "retained candidate authority"):
            self.items()
        self.resolve.return_value = self.host
        for verifier in (self.checked, self.verify):
            verifier.side_effect = ValueError("retained authority or codec proof changed")
            with self.subTest(verifier=verifier), self.assertRaisesRegex(ValueError, "changed"):
                self.items()
            verifier.side_effect = None
        Path(self.record["source_probe"]["path"]).write_text("{}")
        with self.assertRaisesRegex(ValueError, "missing or corrupt"):
            self.items()

    def test_latest_transition_cannot_fall_back_to_old_v1_or_rename_its_tooling(self):
        self.verify.side_effect = ValueError("latest codec proof is stale")
        with self.assertRaisesRegex(ValueError, "latest codec proof"):
            self.items(stages=self.f.stages + self.stages)
        self.verify.side_effect = None
        with mock.patch("card_agent_characterization_provenance.enrich", side_effect=AssertionError("v1 tooling must not relabel codec proof")), \
                mock.patch.object(evidence, "approval_items", return_value=[]), \
                mock.patch.object(evidence, "foundation_items", return_value=[]), \
                mock.patch.object(evidence, "performance_items", return_value=[]), \
                mock.patch("card_agent_policy_evidence.items", return_value=[]):
            result = evidence.epoch_items(self.f.database, self.epoch, self.contexts, self.f.repo,
                self.f.base, self.f.target, self.stages)
        self.assertEqual(result, self.items())
        first = semantic.review_job(self.f.repo, self.f.base, self.f.target, "Epoch", "epoch-codec", {}, retained_evidence=result)
        second = semantic.review_job(self.f.repo, self.f.base, self.f.target, "Epoch", "epoch-codec", {}, retained_evidence=self.items())
        self.assertEqual(first, second)
        workflow = codec.SCRIPTS.parent
        semantic.git(workflow, "commit", "--allow-empty", "-qm", "Unrelated workflow advancement")
        self.assertEqual(self.items(), result)
        proof = json.loads(evidence.retained(self.f.db, self.record["proof"]))
        key = {**proof["key"], "tools": {**proof["key"]["tools"]}}
        key["tools"]["scripts/" + codec.TOOLS[0]] = "0" * 64
        with self.assertRaisesRegex(ValueError, "proof digest"):
            evidence.codec_tooling_items(key, self.f.scope)


class RetainedCodecReviewAuthorityTests(TestCase):
    def test_real_selected_repair_manifest_and_astra_receipt_are_rechecked(self):
        import test_card_agent_characterization_authority as hosts
        saved = hosts.fixture(self)
        identity = hosts.candidate(saved)
        job = saved.manifest["replacements"][0]["job"]
        with closing(store.connect(saved.db)) as db, db:
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (identity,))
            metadata = json.loads(db.execute("SELECT metadata_json FROM candidates WHERE id=?", (identity,)).fetchone()[0])
            db.execute("UPDATE jobs SET status='verified-candidate',verification_json=? WHERE id=?",
                (json.dumps({"status": "passed", "candidate_commit": saved.authority_source,
                             "bundle_sha256": metadata["bundle_sha256"]}), job["job_id"]))
        self.assertEqual(hosts.epoch_tests.repair.complete(saved.db, saved.epoch)["status"], "applied")
        scope = evidence.binding(saved.repo, saved.base, saved.authority_source)
        with closing(store.connect(saved.db)) as db:
            bound = authority.require_authority(authority.resolve_many(db, [identity], saved.repo,
                saved.base, saved.authority_source, epoch_id=saved.epoch), saved.repo, saved.base, saved.authority_source)

        def retained(name, value):
            path = saved.root / name
            path.write_text(json.dumps(value))
            with closing(store.connect(saved.db)) as db, db:
                checksum = store.register_artifact(db, path, "application/json")
            return {"path": str(path), "sha256": checksum, "media_type": "application/json"}

        # The native producer is covered separately; retain actual transport
        # bytes here while testing the complete real host approval boundary.
        base = fixtures.example_probe(fixtures.example_baseline())
        source = fixtures.example_probe(fixtures.example_baseline(), changed=True)
        for old, new in zip(base["cases"], source["cases"], strict=True):
            old["state_hash"] = "6" * 64
            new["state_hash"] = "6" * 64
        proof = {"key": {"contract": "card-characterization-codec-transition-proof-v1", "source_tree": scope["target_tree"],
                          **tooling(self, saved.root)},
                 "base": base, "source": source}
        record = {"contract": "card-characterization-codec-transition-refresh-v1", "status": "proven",
            "base_commit": saved.base, "source_commit": saved.authority_source, "authority": bound,
            "normalization": {"cardpack_hash": "zero256", "state_codec_version": {"base": 44, "source": 45, "common": 44}},
            "baseline_sha256": "d" * 64, "proof": retained("paired-proof.json", proof),
            "base_probe": retained("base-probe.json", base), "source_probe": retained("source-probe.json", source)}
        stages = [{"stage": "characterization", "status": "passed",
                   "characterization_artifacts": [retained("characterization-refresh.json", record)]}]
        with mock.patch.object(codec, "require_refresh") as verify, closing(store.connect(saved.db)) as db:
            items = evidence.characterization_items(db, saved.repo, scope, stages,
                epoch={"id": saved.epoch}, contexts=[{"candidate": {"id": identity}}])
            self.assertIsInstance(verify.call_args.kwargs["authority"], authority.CodecTransitionAuthority)
            authority_item = next(item for item in items if item["label"] == "codec-transition-authority")
            delivered = json.loads(evidence.decode_attachment(authority_item)[1])
            self.assertEqual(delivered["manifest"], saved.manifest)
            self.assertEqual(delivered["approval_receipt"]["execution"], lane_receipt("astra-supervise"))
            verify.reset_mock()
            with closing(store.connect(saved.db)) as changed, changed:
                changed.execute("UPDATE jobs SET result_json='{}' WHERE id=?", (saved.authority_plan["job_id"],))
            with self.assertRaises(ValueError):
                evidence.characterization_items(db, saved.repo, scope, stages,
                    epoch={"id": saved.epoch}, contexts=[{"candidate": {"id": identity}}])
            verify.assert_not_called()


if __name__ == "__main__":
    import unittest
    unittest.main()
