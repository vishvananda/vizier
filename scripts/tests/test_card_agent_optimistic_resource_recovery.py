from contextlib import closing
import hashlib
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import card_agent_fleet_resources as fleet
import card_agent_model_group_proof as model_proof
import card_agent_optimistic as staging
import card_agent_optimistic_diagnostic as diagnostic
import card_agent_optimistic_resources as resources
import card_agent_optimistic_resource_recovery as recovery
import card_agent_store as store
import card_agent_optimistic_remote_packet_review as remote
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class RecoveryTests(unittest.TestCase):
    setUp = fixtures.OptimisticResourceTests.setUp
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    batch = fixtures.OptimisticResourceTests.batch
    active = fixtures.OptimisticResourceTests.active

    def retained(self, stage='validation', groups=None):
        self.batch('review-required')
        value = resources.acquire(self.db, stage, 'batch')
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, recovery.STARTS[stage], {'batch': 'batch', 'fleet_resource': value})
        resources.finish(value, groups if groups is not None else [{'pgid': 1234, 'stopped': False, 'evidence': 'denied'}])
        return value

    def recover(self, value):
        receipt = value['reservation']
        return recovery.recover(self.db, receipt['token'], receipt['owner'])

    def test_exact_stopped_groups_release_once_without_changing_stage(self):
        value = self.retained()
        with patch.object(recovery, 'inspect_group', return_value={'pgid': 1234, 'stopped': True, 'evidence': 'absent'}) as inspect:
            result = self.recover(value)
            self.assertEqual(self.recover(value), result)
        inspect.assert_called_once_with(1234)
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0], 'review-required')
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='fleet-resource-released'").fetchone()[0], 1)

    def test_live_or_unknown_census_does_not_release(self):
        value = self.retained()
        for reason in ('live members', 'inspection denied'):
            with patch.object(recovery, 'inspect_group', return_value={'pgid': 1234, 'stopped': False, 'evidence': reason}):
                with self.assertRaisesRegex(ValueError, 'live or.*unknown'):
                    self.recover(value)
        self.assertEqual(len(self.active()), 1)

    def test_unknown_original_group_identity_cannot_be_waived(self):
        value = self.retained(groups=[{'stopped': False, 'evidence': 'unknown'}])
        with patch.object(recovery, 'inspect_group', side_effect=AssertionError('unknown target')):
            with self.assertRaisesRegex(ValueError, 'identity unavailable'):
                self.recover(value)
        self.assertEqual(len(self.active()), 1)

    def test_stale_token_owner_and_wrong_host_are_rejected(self):
        value = self.retained()
        receipt = value['reservation']
        with self.assertRaises(ValueError):
            recovery.recover(self.db, 'stale', receipt['owner'])
        with self.assertRaises(ValueError):
            recovery.recover(self.db, receipt['token'], {**receipt['owner'], 'attempt': 'stale'})
        with patch.object(recovery.platform, 'node', return_value='other-host'):
            with self.assertRaisesRegex(ValueError, 'original host'):
                self.recover(value)
        self.assertEqual(len(self.active()), 1)

    def test_legacy_commit_without_staging_transport_receipt_is_repaired(self):
        value = self.retained()
        receipt = value['reservation']
        proof = {'stopped': True, 'evidence': 'previous exact trusted stopped-group proof'}
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            fleet.release(db, receipt['token'], receipt['owner'], proof)
        self.assertEqual(self.recover(value)['quiescence'], proof)
        with patch.object(recovery, 'inspect_group', side_effect=AssertionError('do not inspect reused historical pid')):
            self.assertEqual(self.recover(value)['quiescence'], proof)
            self.assertEqual(self.recover(value)['quiescence'], proof)

    def test_editor_recovers_started_model_groups_only_with_exact_journal(self):
        value = resources.acquire(self.db, 'editor', self.identity)
        attempt = (self.root/'attempt').resolve()
        attempt.mkdir()
        job = self.jobs[0]
        (attempt/'assignment.json').write_text(json.dumps(job))
        journal = attempt/'model-groups.jsonl'
        model_proof.initialize(journal, job, 'attempt-1')
        model_proof.started(journal, 2222)
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-started', {'job_id': self.identity, 'attempt': str(attempt),
                'attempt_id': 'attempt-1', 'fleet_resource': value})
        resources.finish(value, [{'pgid': 1111, 'stopped': False, 'evidence': 'runner unknown'},
                                 {'artifact': str(journal), 'stopped': False, 'evidence': 'model completion unknown'}])
        with patch.object(recovery, 'inspect_group', side_effect=lambda pgid: {'pgid': pgid, 'stopped': True, 'evidence': 'absent'}) as inspect:
            self.recover(value)
        self.assertEqual([call.args[0] for call in inspect.call_args_list], [1111, 2222])
        self.assertEqual(self.active(), [])

    def retained_dispatch_editor(self, completed):
        value = resources.acquire(self.db, 'editor', self.identity)
        attempt = (self.root/'attempt').resolve()
        attempt.mkdir()
        job = self.jobs[0]
        (attempt/'assignment.json').write_text(json.dumps(job))
        journal = attempt/'model-groups.jsonl'
        model_proof.initialize(journal, job, 'attempt-1')
        model_proof.started(journal, 2222)
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-started', {'job_id': self.identity, 'attempt': str(attempt),
                'attempt_id': 'attempt-1', 'dispatch_token': 'launch', 'fleet_resource': value})
        resources.finish(value, [{'pgid': 1111, 'stopped': True, 'evidence': 'no live members'},
                                 {'artifact': str(journal), 'pgid': 2222, 'stopped': False,
                                  'evidence': 'live members'}])
        if completed:
            with closing(staging.connect(self.db)) as db, db:
                staging.record(db, 'editor-dispatch-completed',
                               {'token': 'launch', 'result': {'status': 'candidate'}})
        return value

    def test_completed_launch_releases_retained_editor_resource_from_the_cli(self):
        # 2026-10-12, ce24b12b: the editor escalated to review and its launch
        # completed, but the model group was still exiting at the release
        # census. dispatch-recovery needs the unloaded unit; nothing else ran.
        value = self.retained_dispatch_editor(completed=True)
        token = value['reservation']['token']
        with self.assertRaisesRegex(ValueError, 'bounded reason'):
            recovery.recover_retained(self.db, token, ' ')
        with self.assertRaisesRegex(ValueError, 'exact unique'):
            recovery.recover_retained(self.db, 'stale', 'model group exited')
        with patch.object(recovery, 'inspect_group', side_effect=lambda pgid: {'pgid': pgid, 'stopped': pgid != 2222, 'evidence': 'live'}):
            with self.assertRaisesRegex(ValueError, 'live or.*unknown'):
                recovery.recover_retained(self.db, token, 'model group exited')
        self.assertEqual(len(self.active()), 1)
        with patch.object(recovery, 'inspect_group', side_effect=lambda pgid: {'pgid': pgid, 'stopped': True, 'evidence': 'absent'}):
            result = recovery.recover_retained(self.db, token, 'model group exited')
            self.assertEqual(recovery.recover_retained(self.db, token, 'model group exited'), result)
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            kinds = [row[0] for row in db.execute(
                "SELECT kind FROM history WHERE kind IN ('fleet-resource-released',"
                "'retained-resource-recovery-requested') ORDER BY id")]
        self.assertEqual(kinds, ['retained-resource-recovery-requested', 'retained-resource-recovery-requested',
                                 'fleet-resource-released'])

    def test_retained_resource_of_an_unfinished_launch_stays_with_dispatch_recovery(self):
        value = self.retained_dispatch_editor(completed=False)
        with patch.object(recovery, 'inspect_group', side_effect=AssertionError('no census')):
            with self.assertRaisesRegex(ValueError, 'dispatch-recovery'):
                recovery.recover_retained(self.db, value['reservation']['token'], 'model group exited')
        self.assertEqual(len(self.active()), 1)

    def native_editor(self, *, generated=True, journal='header', unit='vizier-optimistic-implement-{t}.service'):
        """A retained native editor whose model journal holds only its header (conversion fc0a1e73, 2026-10-15)."""
        value = resources.acquire(self.db, 'editor', self.identity)
        attempt = (self.root/'attempt').resolve()
        jobs = attempt/'jobs'/self.identity
        jobs.mkdir(parents=True)
        job = self.jobs[0]
        (attempt/'assignment.json').write_text(json.dumps(job))
        (jobs/'state.json').write_text(json.dumps({'stage': 'completed',
                                                   **({'generated_without_model': True} if generated else {})}))
        path = attempt/'model-groups.jsonl'
        model_proof.initialize(path, job, 'attempt-1')
        if journal == 'partial':
            path.write_text(path.read_text().rstrip('\n'))
        token = 'a' * 32
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-dispatch-started', {'token': token, 'systemd': {'unit': unit.format(t=token)}})
            staging.record(db, 'editor-started', {'job_id': self.identity, 'attempt': str(attempt),
                'attempt_id': 'attempt-1', 'dispatch_token': token, 'fleet_resource': value})
        resources.finish(value, [{'pgid': 1111, 'stopped': True, 'evidence': 'no live members'},
                                 {'artifact': str(path), 'stopped': False,
                                  'evidence': 'model invocation missing or not finished'}])
        return value

    def recover_native(self, value, *, native=True, unit=('not-found', 'inactive'), live=()):
        with patch.object(recovery.resources, 'editor_is_native', return_value=native), \
                patch.object(recovery, 'unit_state', return_value=unit), \
                patch.object(recovery, 'inspect_group', side_effect=lambda pgid: {
                    'pgid': pgid, 'stopped': pgid not in live, 'evidence': 'census'}):
            return self.recover(value)

    def test_a_native_editor_with_a_bare_journal_releases_on_its_own_no_model_record(self):
        value = self.native_editor()
        result = self.recover_native(value)
        evidence = json.loads(result['quiescence']['evidence'])
        self.assertEqual(evidence['no_model']['unit'], 'vizier-optimistic-implement-' + 'a' * 32 + '.service')
        self.assertEqual([group['pgid'] for group in evidence['groups']], [1111])
        self.assertEqual(self.active(), [])

    def test_each_missing_part_of_the_no_model_proof_still_refuses(self):
        cases = {
            'model-edited job': (dict(), dict(native=False)),
            'no generated-without-model record': (dict(generated=False), dict()),
            'partial journal': (dict(journal='partial'), dict()),
            'unregistered launch unit': (dict(unit='other-{t}.service'), dict()),
            'active launch unit': (dict(), dict(unit=('loaded', 'active'))),
            'live runner group': (dict(), dict(live=(1111,))),
        }
        for name, (build, run) in cases.items():
            with self.subTest(name):
                self.setUp()
                value = self.native_editor(**build)
                with self.assertRaises(ValueError):
                    self.recover_native(value, **run)
                self.assertEqual(len(self.active()), 1)

    def test_diagnostic_capacity_wait_does_not_create_artifacts(self):
        self.batch('review-required')
        occupied = resources.acquire(self.db, 'validation', 'batch')
        directory = self.root/'diagnostic'
        result = diagnostic.diagnose(self.db, 'batch', directory)
        self.assertEqual(result['status'], 'held')
        self.assertFalse(directory.exists())
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0], 'review-required')
            self.assertFalse(db.execute("SELECT 1 FROM history WHERE kind='vocabulary-diagnostic-started'").fetchone())
        resources.finish(occupied, [])

    def test_diagnostic_retained_resource_recovery_preserves_batch_status(self):
        value = self.retained('diagnostic')
        self.assertEqual(value['reservation']['resources'], {'validator': 1, 'integration': 1})
        with patch.object(recovery, 'inspect_group', return_value={'pgid': 1234, 'stopped': True, 'evidence': 'absent'}):
            self.recover(value)
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0], 'review-required')

    def test_diagnostic_meters_failed_validation_without_rewriting_it(self):
        self.batch('validation-failed')
        value = resources.acquire(self.db, 'diagnostic', 'batch')
        self.assertEqual(value['reservation']['resources'], {'validator': 1, 'integration': 1})
        resources.finish(value, [])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0], 'validation-failed')


    def setUp(self):
        fixtures.OptimisticResourceTests.setUp(self)
        # These tests exercise recovery, not the host's current capacity state;
        # an active hold would (correctly) refuse to start the stage.
        hold = patch.object(remote.backend, "capacity_hold", return_value=None)
        hold.start()
        self.addCleanup(hold.stop)

    def stranded(self):
        """A remote packet-review reservation whose reviewer died on capacity.

        Built through the real transport so the reservation, the stage start and
        the attempt directory are the ones production would create. The wrapper
        reported `stopped: false` whenever the model died on a usage limit, so
        no retained event was written and the ordinary recovery could not
        reclaim this reservation.

        The census lives in the owning host's attempt directory, which is named
        from the job and the attempt's own suffix rather than the reservation's
        state directory.
        """
        job = self.jobs[0]
        self.git("checkout", "--detach", self.base)
        (self.repo / self.path).write_text("review me\n")
        self.git("add", ".")
        self.git("commit", "-qm", "candidate")
        commit = self.git("rev-parse", "HEAD")
        bundle = self.root / "candidate.bundle"
        self.git("bundle", "create", str(bundle), "HEAD", "^" + self.base)
        staging.candidate(self.db, job["job_id"], {
            "contract": "card-edit-candidate-v1", "schema_version": 1, "job_id": job["job_id"],
            "base_commit": self.base, "commit": commit, "tree": self.git("rev-parse", "HEAD^{tree}"),
            "bundle": str(bundle), "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest(),
            "changed_paths": [self.path], "claims": job["claims"], "verification": "unverified",
            "executor_provenance": {},
        })
        prepared = remote.prepare(self.db, job["job_id"], self.root / "transport")
        self.record_attempt(prepared, [{"pgid": 4321, "stopped": True,
                                        "evidence": "owned process-group census: no live members"}])
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (job["job_id"],))
        return prepared, job["job_id"]

    def record_attempt(self, prepared, groups):
        """The owning host's attempt directory for one prepared remote review."""
        state_dir = self.root / "transport"
        attempt = recovery.attempt_directory(state_dir, prepared["job_id"], prepared["attempt_id"])
        attempt.mkdir(parents=True, exist_ok=True)
        (attempt / "transport.json").write_text(json.dumps({
            "job_id": prepared["job_id"],
            "stopped_evidence": {
                "contract": remote.STOP_CONTRACT, "token": prepared["fleet_resource"]["reservation"]["token"],
                "stopped": False, "groups": groups}}))
        return attempt

    STOPPED = {"stopped": True, "evidence": "owned process-group census: no live members"}

    def census(self, token, observation=None):
        """Answer the stranded request from the owning host, as the real one does."""
        request = recovery.stranded_request(self.db, token)
        value = observation or {"pgid": 4321, **self.STOPPED}
        with patch.object(recovery, "inspect_group", return_value=value) as inspect:
            proof = recovery.census_observation(request, [self.root / "transport"])
        return proof, inspect

    def test_capacity_death_releases_with_a_fresh_group_census(self):
        prepared, identity = self.stranded()
        token = prepared["fleet_resource"]["reservation"]["token"]
        proof, inspect = self.census(token)
        result = recovery.recover_stranded(self.db, token, proof)
        inspect.assert_called_once_with(4321)
        self.assertTrue(result["quiescence"]["stopped"])
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            released = [json.loads(r[0]) for r in db.execute(
                "SELECT payload FROM history WHERE kind='fleet-resource-released'")]
        self.assertEqual(len(released), 1)
        self.assertEqual(released[0]["stranded_recovery"]["contract"], recovery.STRANDED_CONTRACT)

    def test_a_live_group_after_the_failure_still_refuses(self):
        """The census is taken now, so a group that came back live is refused."""
        prepared, _ = self.stranded()
        token = prepared["fleet_resource"]["reservation"]["token"]
        proof, _ = self.census(token, {"pgid": 4321, "stopped": False, "evidence": "live members"})
        with self.assertRaisesRegex(ValueError, "live or its cleanup is unknown"):
            recovery.recover_stranded(self.db, token, proof)
        self.assertEqual(len(self.active()), 1)

    def test_a_finished_or_requeued_attempt_is_not_stranded(self):
        """Only a failed or abandoned review may be reclaimed.

        `reviewing` is included on purpose, matching the dispatch recovery's own
        active set: a wrapper that died mid-review leaves the packet there, and
        the fresh census, not the status, is what proves nothing is running.
        """
        for status in ("reviewed", "candidate"):
            with self.subTest(status=status):
                self.setUp()
                prepared, identity = self.stranded()
                token = prepared["fleet_resource"]["reservation"]["token"]
                with closing(staging.connect(self.db)) as db, db:
                    db.execute("UPDATE packets SET status=? WHERE id=?", (status, identity))
                with self.assertRaisesRegex(ValueError, "failed or abandoned"):
                    recovery.recover_stranded(self.db, token, self.census_token_only(prepared))
                self.assertEqual(len(self.active()), 1)

    def census_token_only(self, prepared):
        """A well-formed census that never had to be requested from a start."""
        return {"contract": recovery.STRANDED_CONTRACT,
                "token": prepared["fleet_resource"]["reservation"]["token"],
                "start_event": 1, "attempt_id": prepared["attempt_id"],
                "host": "owner.example", "census": [{"pgid": 4321, **self.STOPPED}]}

    def test_an_abandoned_review_is_reclaimable(self):
        prepared, identity = self.stranded()
        token = prepared["fleet_resource"]["reservation"]["token"]
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewing' WHERE id=?", (identity,))
        proof, _ = self.census(token)
        recovery.recover_stranded(self.db, token, proof)
        self.assertEqual(self.active(), [])

    def test_an_attempt_that_recorded_no_groups_has_no_proof(self):
        prepared, _ = self.stranded()
        token = prepared["fleet_resource"]["reservation"]["token"]
        self.record_attempt(prepared, [])
        with self.assertRaisesRegex(ValueError, "no owned group identities"):
            self.census(token)
        self.assertEqual(len(self.active()), 1)

    def test_a_census_from_another_reservation_is_refused(self):
        prepared, _ = self.stranded()
        token = prepared["fleet_resource"]["reservation"]["token"]
        proof, _ = self.census(token)
        for field, value in (("token", "optimistic-" + "0" * 32), ("attempt_id", "other-attempt"),
                             ("start_event", 1), ("host", "")):
            with self.subTest(field=field):
                with self.assertRaisesRegex(ValueError, "does not bind this reservation"):
                    recovery.recover_stranded(self.db, token, {**proof, field: value})
        self.assertEqual(len(self.active()), 1)

    def test_the_census_is_only_taken_where_the_attempt_lives(self):
        prepared, _ = self.stranded()
        token = prepared["fleet_resource"]["reservation"]["token"]
        request = recovery.stranded_request(self.db, token)
        with self.assertRaisesRegex(ValueError, "not on this host"):
            recovery.census_observation(request, [self.root / "empty"])
        unknown = {**request, "attempt_id": "ice-cap-unknown-packet-review-000000000000"}
        with self.assertRaisesRegex(ValueError, "not on this host"):
            recovery.census_observation(unknown, [self.root / "transport"])
        with self.assertRaisesRegex(ValueError, "malformed"):
            recovery.census_observation({**request, "extra": 1}, [self.root / "transport"])


if __name__ == '__main__':
    unittest.main()
