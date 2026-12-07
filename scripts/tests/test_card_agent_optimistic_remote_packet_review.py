from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3
import unittest
from unittest.mock import patch

import card_agent_draft as draft
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_remote_packet_review as remote
import card_agent_optimistic_resource_recovery as recovery
from card_agent_profiles import lane_receipt
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class PacketReviewTransportTests(unittest.TestCase):
    setUp = fixtures.OptimisticResourceTests.setUp
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active

    def setUp(self):
        fixtures.OptimisticResourceTests.setUp(self)
        # These tests exercise the transport, not the host's current capacity
        # state; an active hold would (correctly) refuse to start a stage.
        hold = patch.object(execution.backend, "capacity_hold", return_value=None)
        hold.start()
        self.addCleanup(hold.stop)
    def candidate_for_review(self):
        job = self.jobs[0]
        self.git("checkout", "--detach", self.base)
        (self.repo / self.path).write_text("review me\n")
        self.git("add", ".")
        self.git("commit", "-qm", "candidate")
        commit = self.git("rev-parse", "HEAD")
        bundle = self.root / "candidate.bundle"
        self.git("bundle", "create", str(bundle), "HEAD", "^" + self.base)
        value = {
            "contract": "card-edit-candidate-v1", "schema_version": 1,
            "job_id": job["job_id"], "base_commit": self.base, "commit": commit,
            "tree": self.git("rev-parse", "HEAD^{tree}"), "bundle": str(bundle),
            "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest(),
            "changed_paths": [self.path], "claims": job["claims"],
            "verification": "unverified", "executor_provenance": {},
            "execution": lane_receipt("luna-edit"),
        }
        staging.candidate(self.db, self.identity, value)
        return value

    def stopped(self, prepared):
        reservation = prepared["fleet_resource"]["reservation"]
        return {
            "contract": remote.STOP_CONTRACT, "job_digest": prepared["job_digest"],
            "token": reservation["token"], "owner": reservation["owner"],
            "host": "local-test", "executor": "a" * 40, "stopped": True,
            "groups": [], "no_child_started": True,
        }

    def test_prepare_and_accept_move_one_candidate_across_hosts(self):
        implementation = self.candidate_for_review()
        prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")
        self.assertEqual(prepared["implementation"], implementation)
        self.assertEqual(prepared["job"]["execution_profile"], "opus-packet-review")
        self.assertEqual(self.active()[0]["resources"], {"model": 1, "astra": 1})
        reviewed = {**implementation, "execution": lane_receipt("opus-packet-review")}
        result = remote.accept(
            self.db, self.identity, reviewed, {"decision": "completed"},
            stopped_evidence=self.stopped(prepared), boundary_check=True,
        )
        self.assertEqual(result["status"], "reviewed")
        # The reviewer host's runner attested its audit applied the serialized-boundary rule.
        self.assertIs(result["review"]["boundary_check"], True)
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM packets WHERE id=?",
                                        (self.identity,)).fetchone()[0], "reviewed")
            self.assertEqual(db.execute(
                "SELECT COUNT(*) FROM history WHERE kind='remote-packet-review-resource-released'"
            ).fetchone()[0], 1)

    def retain_reviewer_draft(self, assignment):
        """One usage-killed reviewer attempt over its own uncommitted edits.

        A retained reviewer draft snapshots the worktree it was editing, so the
        checkpoint is taken while that edit is still uncommitted, exactly as the
        dead reviewer left it.
        """
        (self.repo / self.path).write_text("reviewed so far\n")
        self.retained_attempt = (self.root / "original-review").resolve()
        directory = self.retained_attempt / "jobs" / self.identity
        directory.mkdir(parents=True)
        parent = self.identity + "-opus-review-original"
        checkpoint = {
            "contract": draft.CONTRACT, "schema_version": 1, "verification": "unverified",
            "binding": draft.job_binding(assignment), "attempt_id": parent, "parent": None,
            "files": draft.snapshot(self.repo, assignment)["files"],
            "executor_provenance": {"test": "retained-opus-review"},
            "notes": {key: None for key in ("result", "state", "tool_state", "log")},
        }
        checkpoint_path = directory / "draft-checkpoint.json"
        descriptor = {"verification": "unverified",
                      "sha256": draft.write_json(checkpoint_path, checkpoint),
                      "attempt_id": parent, "parent": None, "path": str(checkpoint_path),
                      "changed_paths": [self.path]}
        (directory / "state.json").write_text(json.dumps(
            {"stage": "agent-failed", "draft_checkpoint": descriptor}))
        (directory / "job.json").write_text(json.dumps({**assignment, "attempt_id": parent}))
        return parent, checkpoint

    def retry_with_the_retained_draft(self, parent, candidate):
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed',attempt=?,candidate=? WHERE id=?",
                       (str(self.retained_attempt), json.dumps(candidate), self.identity))
        execution.retry(self.db, "packet-review", self.identity,
                        "Opus hit the shared weekly usage limit.", resume_draft=True)

    def test_a_remote_review_is_superseded_on_the_base_it_ran_on(self):
        """A remote start records no review_base; supersession takes the review job's own base (2026-10-01)."""
        self.candidate_for_review()
        prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")
        with closing(staging.connect(self.db)) as db:
            self.assertIsNone(staging.recorded_review_base(db, self.identity))
            self.assertEqual(staging.remote_review_base(db, self.identity), prepared["job"]["base_ref"])
            self.assertIsNone(staging.remote_review_base(db, "corpus-ev-none"))

    def test_a_retried_reviewer_is_handed_the_continuation_it_may_resume(self):
        """A usage-killed reviewer continues its review instead of restarting.

        The remote path shipped only a seed candidate, so an operator's
        authorized packet-review retry silently discarded the retained reviewer
        session. The envelope must name this exact attempt, and it must be the
        same contract the in-process path validates.
        """
        assignment = {**self.jobs[0], "execution_profile": "opus-packet-review"}
        parent, checkpoint = self.retain_reviewer_draft(assignment)
        implementation = {"retained": "exact-luna-candidate"}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed',candidate=? WHERE id=?",
                       (json.dumps(implementation), self.identity))
        self.retry_with_the_retained_draft(parent, implementation)

        prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")

        self.assertIn("continuation", prepared)
        authorization, restored = draft.validate_continuation(
            prepared["continuation"], prepared["job"], prepared["attempt_id"])
        self.assertEqual(authorization["parent_attempt_id"], parent)
        self.assertEqual(restored, checkpoint)
        self.assertEqual(prepared["guidance"], "Opus hit the shared weekly usage limit.")

    def test_a_stale_retry_authorization_is_refused_not_honored(self):
        """The continuation binds one exact candidate; a changed one must fail closed."""
        assignment = {**self.jobs[0], "execution_profile": "opus-packet-review"}
        parent, _ = self.retain_reviewer_draft(assignment)
        self.retry_with_the_retained_draft(parent, {"retained": "exact-luna-candidate"})
        moved = {"retained": "a different candidate entirely"}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET candidate=? WHERE id=?",
                       (json.dumps(moved), self.identity))
        with self.assertRaisesRegex(ValueError, "changed after authorization"):
            remote.prepare(self.db, self.identity, self.root / "remote-attempts")

    def test_a_first_review_carries_no_continuation(self):
        self.candidate_for_review()
        prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")
        self.assertNotIn("continuation", prepared)
        self.assertNotIn("guidance", prepared)

    def test_failure_is_retryable_and_releases_after_stop_proof(self):
        self.candidate_for_review()
        prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")
        remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                    stopped_evidence=self.stopped(prepared))
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM packets WHERE id=?",
                                        (self.identity,)).fetchone()[0], "review-failed")

    def status(self):
        with closing(staging.connect(self.db)) as db:
            return db.execute("SELECT status FROM packets WHERE id=?", (self.identity,)).fetchone()[0]

    def count(self, kind):
        with closing(staging.connect(self.db)) as db:
            return db.execute("SELECT COUNT(*) FROM history WHERE kind=?", (kind,)).fetchone()[0]

    def locked_release(self):
        """The first delivery's release fails after its result committed, as on 2026-10-17."""
        return patch.object(remote.fleet, "release", side_effect=sqlite3.OperationalError("database is locked"))

    def failed_once(self):
        """A recorded failure whose release raised: the packet is review-failed and its slot still held."""
        self.candidate_for_review()
        prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")
        with self.locked_release(), self.assertRaisesRegex(sqlite3.OperationalError, "locked"):
            remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                        stopped_evidence=self.stopped(prepared))
        self.assertEqual((self.status(), len(self.active())), ("review-failed", 1))
        return prepared

    def test_a_failure_resent_after_its_release_raised_releases_the_slot(self):
        """corpus-ev-95ad7426 (2026-10-17): every resend was refused for 14 hours and the slot stayed held."""
        prepared = self.failed_once()
        self.assertIsNone(remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                                      stopped_evidence=self.stopped(prepared)))
        self.assertEqual(self.active(), [])
        self.assertEqual(self.status(), "review-failed")
        self.assertEqual(self.count("packet-review-failed"), 1)
        self.assertEqual(self.count("remote-packet-review-resource-released"), 1)
        # A further resend finds the slot released and changes nothing.
        remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                    stopped_evidence=self.stopped(prepared))
        self.assertEqual((self.count("packet-review-failed"),
                          self.count("remote-packet-review-resource-released")), (1, 1))

    def test_a_review_resent_after_its_release_raised_releases_the_slot(self):
        for status in remote.HOLDS_REVIEWED:
            with self.subTest(status=status):
                self.setUp()
                implementation = self.candidate_for_review()
                prepared = remote.prepare(self.db, self.identity, self.root / "remote-attempts")
                reviewed = {**implementation, "execution": lane_receipt("opus-packet-review")}
                with self.locked_release(), self.assertRaisesRegex(sqlite3.OperationalError, "locked"):
                    remote.accept(self.db, self.identity, reviewed, {"decision": "completed"},
                                  stopped_evidence=self.stopped(prepared), boundary_check=True)
                self.assertEqual((self.status(), len(self.active())), ("reviewed", 1))
                with closing(staging.connect(self.db)) as db, db:
                    # The integrator may freeze the packet into a batch before the resend arrives.
                    db.execute("UPDATE packets SET status=? WHERE id=?", (status, self.identity))
                result = remote.accept(self.db, self.identity, reviewed, {"decision": "completed"},
                                       stopped_evidence=self.stopped(prepared), boundary_check=True)
                self.assertEqual((result["status"], result["candidate"]), ("reviewed", reviewed))
                self.assertIs(result["review"]["boundary_check"], True)
                self.assertEqual(self.active(), [])
                self.assertEqual(self.status(), status)
                self.assertEqual(self.count("packet-reviewed"), 1)
                self.assertEqual(self.count("remote-packet-review-resource-released"), 1)

    def test_a_resend_that_differs_from_the_recorded_result_is_still_refused(self):
        prepared = self.failed_once()
        stop = self.stopped(prepared)
        refusals = {
            "another job digest": {"reason": "runner failed", "job_digest": "0" * 64},
            "another failure reason": {"reason": "a different failure", "job_digest": prepared["job_digest"]},
        }
        for name, value in refusals.items():
            with self.subTest(name):
                with self.assertRaisesRegex(ValueError, "no pending review"):
                    remote.fail(self.db, self.identity, value["reason"], job_digest=value["job_digest"],
                                stopped_evidence=stop)
        with self.assertRaisesRegex(ValueError, "no pending review"):
            remote.accept(self.db, self.identity, {**prepared["implementation"],
                                                   "execution": lane_receipt("opus-packet-review")},
                          {"decision": "completed"})
        with closing(staging.connect(self.db)) as db, db:
            start = json.loads(db.execute("SELECT payload FROM history WHERE kind='packet-review-started'")
                               .fetchone()[0])
            # A later start of the same assignment: the earlier attempt's failure no longer answers it.
            staging.record(db, "packet-review-started", {**start, "attempt_id": start["attempt_id"] + "-later"})
        with self.assertRaisesRegex(ValueError, "no pending review"):
            remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                        stopped_evidence=stop)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='packet-review-started' "
                       "AND json_extract(payload,'$.attempt_id') LIKE '%-later'")
            db.execute("UPDATE packets SET status='released' WHERE id=?", (self.identity,))
        with self.assertRaisesRegex(ValueError, "no pending review"):
            remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                        stopped_evidence=stop)
        self.assertEqual(len(self.active()), 1)
        self.assertEqual(self.count("packet-review-failed"), 1)
        self.assertEqual(self.count("remote-packet-review-resource-released"), 0)

    def test_a_resend_after_stranded_recovery_completes_on_that_release(self):
        """The operator's recovery released the slot under its census; the wrapper's resend then succeeds."""
        prepared = self.failed_once()
        token = prepared["fleet_resource"]["reservation"]["token"]
        stopped = {"pgid": 4321, "stopped": True, "evidence": "owned process-group census: no live members"}
        state_dir = self.root / "reviewer-host"
        attempt = recovery.attempt_directory(state_dir, prepared["job_id"], prepared["attempt_id"])
        attempt.mkdir(parents=True)
        (attempt / "transport.json").write_text(json.dumps({
            "job_id": prepared["job_id"], "stopped_evidence": {**self.stopped(prepared), "groups": [stopped]}}))
        with patch.object(recovery, "inspect_group", return_value=stopped):
            census = recovery.census_observation(recovery.stranded_request(self.db, token), [state_dir])
        released = recovery.recover_stranded(self.db, token, census)
        self.assertEqual(self.active(), [])
        remote.fail(self.db, self.identity, "runner failed", job_digest=prepared["job_digest"],
                    stopped_evidence=self.stopped(prepared))
        self.assertEqual(remote.complete_resource(self.db, self.identity, self.stopped(prepared))["quiescence"],
                         released["quiescence"])
        self.assertEqual((self.count("fleet-resource-released"),
                          self.count("remote-packet-review-resource-released")), (1, 0))


if __name__ == "__main__":
    unittest.main()
