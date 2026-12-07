from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_validation_publication as publication
import card_agent_reports as reports
import card_agent_test_inventory as inventory


class ValidationPublicationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        publication.git(self.repo, "init", "-q")
        publication.git(self.repo, "config", "user.name", "Test")
        publication.git(self.repo, "config", "user.email", "test@example.invalid")
        self.index = self.repo / "fixtures/cardpacks/unlimited-playtest.manifest.json"
        self.index.parent.mkdir(parents=True)
        self.index.write_text("old index\n")
        (self.repo / "source.rs").write_text("original\n")
        publication.git(self.repo, "add", ".")
        publication.git(self.repo, "commit", "-qm", "Candidate")
        publication.git(self.repo, "switch", "--detach")
        self.candidate = {"commit": publication.git(self.repo, "rev-parse", "HEAD"),
                          "tree": publication.git(self.repo, "rev-parse", "HEAD^{tree}")}
        self.output = self.root / "evidence"
        self.output.mkdir()

    def publish(self, command):
        self.assertEqual(command, ("scripts/update-publication-artifacts.sh",))
        self.index.write_text("new index with foundation\n")

    def assert_restored(self):
        self.assertEqual(publication.git(self.repo, "rev-parse", "HEAD"), self.candidate["commit"])
        self.assertEqual(publication.git(self.repo, "rev-parse", "HEAD^{tree}"), self.candidate["tree"])
        self.assertEqual(publication.git(self.repo, "status", "--porcelain"), "")
        self.assertEqual(self.index.read_text(), "old index\n")

    def test_gate_sees_generated_tree_and_candidate_is_restored(self):
        with publication.prepared(self.repo, self.output, self.candidate, self.publish) as artifacts:
            self.assertIn("foundation", self.index.read_text())
            self.assertEqual(publication.git(self.repo, "status", "--porcelain"), "")
            record = json.loads(Path(artifacts[0]["path"]).read_text())
            self.assertEqual(record["candidate_tree"], self.candidate["tree"])
            self.assertNotEqual(record["validation_tree"], self.candidate["tree"])
            self.assertEqual(record["validation_tree"], publication.git(self.repo, "rev-parse", "HEAD^{tree}"))
            self.assertIn("elapsed_seconds", record)
            self.assertIn("child_user_seconds", record)
        self.assert_restored()
        for artifact in artifacts:
            self.assertEqual(reports.describe(Path(artifact["path"])), artifact)
        self.assertIn("new index", Path(artifacts[1]["path"]).read_text())

    def test_authority_resolves_after_trusted_publication_commits(self):
        candidate = {**self.candidate, "base_commit": self.candidate["commit"]}
        trusted = object()
        resolver = mock.Mock(return_value=trusted)
        with mock.patch.object(publication.characterization, "refresh", return_value={"status": "absent"}) as refresh:
            with publication.prepared(self.repo, self.output, candidate, self.publish,
                                      resolve_characterization_authority=resolver):
                source = publication.git(self.repo, "rev-parse", "HEAD")
                self.assertNotEqual(source, candidate["commit"])
                resolver.assert_called_once_with(candidate["base_commit"], source)
                self.assertIs(refresh.call_args.kwargs["authority"], trusted)
                self.assertEqual(refresh.call_args.kwargs["base_commit"], candidate["base_commit"])
        self.assert_restored()

    def test_generated_baseline_recheck_receives_the_same_host_authority(self):
        baseline = self.repo / publication.characterization.BASELINE
        baseline.parent.mkdir()
        baseline.write_text("original baseline\n")
        publication.git(self.repo, "add", publication.characterization.BASELINE)
        publication.git(self.repo, "commit", "-qm", "Retain characterization baseline")
        self.candidate = {"commit": publication.git(self.repo, "rev-parse", "HEAD"),
                          "tree": publication.git(self.repo, "rev-parse", "HEAD^{tree}")}
        candidate = {**self.candidate, "base_commit": self.candidate["commit"]}
        trusted, record = object(), {"status": "proven", "contract": publication.characterization.CODEC_CONTRACT}

        def refresh(*args, **kwargs):
            self.assertIs(kwargs["authority"], trusted)
            baseline.write_text("proven baseline\n")
            return record

        with mock.patch.object(publication.characterization, "refresh", side_effect=refresh), \
             mock.patch.object(publication.characterization, "require_refresh") as recheck:
            with publication.prepared(self.repo, self.output, candidate, self.publish,
                                      resolve_characterization_authority=lambda base, source: trusted):
                recheck.assert_called_once_with(self.repo, record, authority=trusted)
        self.assert_restored()
        self.assertEqual(baseline.read_text(), "original baseline\n")

    def test_failed_gate_restores_candidate_and_keeps_patch(self):
        with self.assertRaisesRegex(ValueError, "gate failed"):
            with publication.prepared(self.repo, self.output, self.candidate, self.publish):
                raise ValueError("gate failed")
        self.assert_restored()
        self.assertTrue((self.output / "validation-publication.patch").is_file())

    def test_failed_publisher_restores_partial_generated_changes(self):
        def fail(command):
            self.publish(command)
            raise subprocess.CalledProcessError(1, command)
        with self.assertRaises(subprocess.CalledProcessError):
            with publication.prepared(self.repo, self.output, self.candidate, fail):
                self.fail("must not reach the gate")
        self.assert_restored()
        self.assertEqual(json.loads((self.output / "validation-publication.json").read_text())["status"], "failed")
        self.assertIn("new index", (self.output / "validation-publication.patch").read_text())

    def test_source_write_quarantines_instead_of_hiding_it(self):
        def bad(command):
            self.publish(command)
            (self.repo / "source.rs").write_text("unexpected change\n")
        with self.assertRaisesRegex(ValueError, "non-generated path"):
            with publication.prepared(self.repo, self.output, self.candidate, bad):
                self.fail("must not reach the gate")
        self.assertIn("source.rs", publication.git(self.repo, "status", "--porcelain"))

    def test_no_changes_and_second_attempt_preserve_identity(self):
        for name in ("noop", "again"):
            output = self.output / name
            output.mkdir()
            with publication.prepared(self.repo, output, self.candidate, lambda command: None) as artifacts:
                self.assertEqual(publication.git(self.repo, "rev-parse", "HEAD"), self.candidate["commit"])
            self.assert_restored()
            self.assertEqual(Path(artifacts[1]["path"]).read_bytes(), b"")

    def test_dirty_or_attached_slot_is_rejected_before_publication(self):
        (self.repo / "source.rs").write_text("dirty\n")
        with self.assertRaisesRegex(ValueError, "clean original"):
            with publication.prepared(self.repo, self.output, self.candidate, self.publish):
                self.fail("dirty slot admitted")
        (self.repo / "source.rs").write_text("original\n")
        publication.git(self.repo, "switch", "-c", "owned-branch")
        with self.assertRaisesRegex(ValueError, "detached"):
            with publication.prepared(self.repo, self.output, self.candidate, self.publish):
                self.fail("branch admitted")

    def test_generated_symlink_is_rejected(self):
        target = self.repo / "fixtures/cardpacks/supported-playtest.manifest.json"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.symlink_to(self.repo / "source.rs")
        with self.assertRaisesRegex(ValueError, "non-generated path"):
            publication.changed_paths(self.repo)

    def test_declared_inventory_is_retained_and_restored_with_artifacts(self):
        path = self.repo / inventory.POLICY
        path.parent.mkdir()
        old = "vizier_magic::game::old_test"
        original = {"schema_version": 1, "canonical_stage": "workspace-tests", "required": [old],
                    "selected_tests": [old], "selected_test_count": 1,
                    "selected_tests_sha256": inventory.digest([old])}
        path.write_text(json.dumps(original))
        publication.git(self.repo, "add", inventory.POLICY)
        publication.git(self.repo, "commit", "-qm", "Retain base test inventory")
        self.candidate = {"commit": publication.git(self.repo, "rev-parse", "HEAD"),
                          "tree": publication.git(self.repo, "rev-parse", "HEAD^{tree}")}
        jobs = [{"evidence": {"runtime_tests": ["vizier-magic::game::new_test"]}}]
        with publication.prepared(self.repo, self.output, self.candidate, self.publish, jobs=jobs) as artifacts:
            self.assertEqual(json.loads(path.read_text())["selected_test_count"], 2)
            record = json.loads(Path(artifacts[0]["path"]).read_text())
            self.assertEqual(record["test_inventory"]["added"], ["vizier_magic::game::new_test"])
        self.assertEqual(json.loads(path.read_text()), original)
        self.assert_restored()
        self.assertIn(inventory.POLICY, Path(artifacts[1]["path"]).read_text())

    def evidence_shard(self, contents=None, *, symlink=False):
        oracle = "0b8e3f9b-a4da-49a3-8545-ce7a265e5856"
        relative = "fixtures/cardpacks/unlimited-playtest.evidence"
        path = self.repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        original = contents if contents is not None else (
            "vizier-evidence-v0\n"
            f"{oracle}|-|-|import|{'a' * 64}\n"
            f"{oracle}|0|0|resolve|{'b' * 64}\n"
            f"{oracle}|0|2147483647|resolve|{'c' * 64}\n"
        )
        if symlink:
            path.symlink_to(self.repo / "source.rs")
        else:
            path.write_text(original)
        publication.git(self.repo, "add", relative)
        publication.git(self.repo, "commit", "-qm", "Retain evidence shard")
        self.candidate = {"commit": publication.git(self.repo, "rev-parse", "HEAD"),
                          "tree": publication.git(self.repo, "rev-parse", "HEAD^{tree}")}
        return relative, path, original

    def test_hash_only_existing_shard_refresh_is_retained_and_restored(self):
        relative, path, original = self.evidence_shard()
        refreshed = original.replace("b" * 64, "d" * 64)

        def publish(command):
            self.publish(command)
            path.write_text(refreshed)

        with publication.prepared(self.repo, self.output, self.candidate, publish) as artifacts:
            self.assertEqual(path.read_text(), refreshed)
            record = json.loads(Path(artifacts[0]["path"]).read_text())
            self.assertIn(relative, record["paths"])
            self.assertEqual(record["candidate_tree"], self.candidate["tree"])
        self.assert_restored()
        self.assertEqual(path.read_text(), original)
        self.assertIn("d" * 64, Path(artifacts[1]["path"]).read_text())

    def test_failed_publisher_keeps_hash_refresh_patch_and_restores_candidate(self):
        relative, path, original = self.evidence_shard()

        def publish(command):
            path.write_text(original.replace("b" * 64, "d" * 64))
            raise subprocess.CalledProcessError(1, command)

        with self.assertRaises(subprocess.CalledProcessError):
            with publication.prepared(self.repo, self.output, self.candidate, publish):
                self.fail("failed publisher reached validation")
        self.assert_restored()
        self.assertEqual(path.read_text(), original)
        record = json.loads((self.output / "validation-publication.json").read_text())
        self.assertEqual(record["status"], "failed")
        self.assertIn(relative, record["paths"])
        self.assertIn("d" * 64, (self.output / "validation-publication.patch").read_text())

    def test_evidence_guard_does_not_allow_support_or_staged_source_changes(self):
        _, path, original = self.evidence_shard()
        path.write_text(original.replace("b" * 64, "d" * 64))
        source = self.repo / "source.rs"
        source.write_text("staged unauthorized source\n")
        publication.git(self.repo, "add", "source.rs")
        source.write_text("original\n")
        with self.assertRaisesRegex(ValueError, "non-generated path"):
            publication.changed_paths(self.repo)
        publication.git(self.repo, "add", "source.rs")
        support = self.repo / "fixtures/card-support/2ED/cards/example.json"
        support.parent.mkdir(parents=True)
        support.write_text("{}\n")
        with self.assertRaisesRegex(ValueError, "non-generated path"):
            publication.changed_paths(self.repo)

    def failed_record(self):
        path = self.output / "validation-publication.json"
        path.write_text(json.dumps({"contract": "card-validation-publication-v1", "status": "failed",
                                    "candidate_commit": self.candidate["commit"], "candidate_tree": self.candidate["tree"],
                                    "error": "publication changed a non-generated evidence shard"}))
        return path

    def test_recover_quarantined_hash_refresh_preserves_failure_and_patch(self):
        binary = self.repo / "fixtures/cardpacks/vertical-slice.vzc"
        binary.parent.mkdir(parents=True, exist_ok=True)
        binary.write_bytes(b"\0original cardpack\0")
        publication.git(self.repo, "add", "fixtures/cardpacks/vertical-slice.vzc")
        relative, path, original = self.evidence_shard()
        refreshed = original.replace("b" * 64, "d" * 64)
        path.write_text(refreshed)
        binary.write_bytes(b"\0regenerated cardpack\0")
        self.index.write_text("new generated index\n")
        failed = self.failed_record()
        retained_failure = failed.read_bytes()
        log = self.output / "validator.log"
        log.write_text("original failure log\n")
        recovery = publication.recover(self.repo, failed, self.candidate)
        self.assert_restored()
        self.assertEqual(path.read_text(), original)
        self.assertEqual(binary.read_bytes(), b"\0original cardpack\0")
        self.assertEqual(failed.read_bytes(), retained_failure)
        self.assertEqual(log.read_text(), "original failure log\n")
        self.assertEqual(recovery["status"], "restored")
        self.assertIn(relative, recovery["paths"])
        self.assertEqual(publication.git(self.repo, "show", f"{recovery['partial_commit']}:{relative}"), refreshed.strip())
        patch = Path(recovery["patch"]["path"])
        self.assertEqual(reports.describe(patch), recovery["patch"])
        self.assertIn("d" * 64, patch.read_text())
        self.assertIn("GIT binary patch", patch.read_text())
        self.assertEqual(reports.describe(failed), recovery["failed_record"])

    def test_recovery_rejects_source_changes_without_touching_evidence(self):
        _, path, original = self.evidence_shard()
        path.write_text(original.replace("b" * 64, "d" * 64))
        source = self.repo / "source.rs"
        source.write_text("unexpected source mutation\n")
        failed = self.failed_record()
        with self.assertRaisesRegex(ValueError, "non-generated path"):
            publication.recover(self.repo, failed, self.candidate)
        self.assertEqual(source.read_text(), "unexpected source mutation\n")
        self.assertFalse((self.output / "validation-publication-recovery.patch").exists())
        self.assertFalse((self.output / "validation-publication-recovery.json").exists())

    def test_recovery_requires_exact_failed_record_and_detached_candidate(self):
        self.index.write_text("new generated index\n")
        failed = self.failed_record()
        correct = json.loads(failed.read_text())
        for field, value in (("status", "prepared"), ("candidate_commit", "b" * 40), ("candidate_tree", "c" * 40)):
            with self.subTest(field=field):
                failed.write_text(json.dumps({**correct, field: value}))
                with self.assertRaisesRegex(ValueError, "record does not match"):
                    publication.recover(self.repo, failed, self.candidate)
        failed.write_text(json.dumps(correct))
        with self.assertRaisesRegex(ValueError, "exact detached"):
            publication.recover(self.repo, failed, {**self.candidate, "commit": "d" * 40})
        publication.git(self.repo, "switch", "-c", "not-a-validator-slot")
        with self.assertRaisesRegex(ValueError, "exact detached"):
            publication.recover(self.repo, failed, self.candidate)

    def test_recovery_does_not_overwrite_existing_recovery_artifacts(self):
        self.index.write_text("new generated index\n")
        failed = self.failed_record()
        patch = self.output / "validation-publication-recovery.patch"
        patch.write_text("retained prior recovery\n")
        with self.assertRaisesRegex(ValueError, "paths must be new"):
            publication.recover(self.repo, failed, self.candidate)
        self.assertEqual(patch.read_text(), "retained prior recovery\n")
        self.assertEqual(self.index.read_text(), "new generated index\n")


if __name__ == "__main__":
    unittest.main()
