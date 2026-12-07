"""Park a real retained repair boundary without recycling work or its budgets."""

from contextlib import closing
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import test_card_agent_lane_repair as fixtures
import card_agent_lane_retirement as retirement
import card_agent_lane_retirement_contract as contract
import card_agent_lane_claims as claims
import card_agent_lanes as lanes
import card_agent_epoch_repair as repair
import card_agent_store as store
from card_agent_review import digest
from card_agent_semantic_gate import git
from card_agent_profiles import invocation, lane_receipt


class LaneRetirementTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneRepairTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.epoch = self.fixture.owner, self.fixture.a
        self.blocked = self.fixture.first.old_job
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE pipeline_lanes SET phase='repairing' WHERE id='a'")
            lanes.pause_lane(db, 'a', 1, 'scope allowance exhausted; retain full lineage', self.owner)
            db.execute('UPDATE canary_runs SET config_json=? WHERE id=?',
                       (json.dumps({'workflow_commit': git(self.repo, 'rev-parse', 'HEAD')}), self.owner))
        self.scope = {'authority': self.owner, 'lane_id': 'a', 'generation': 1}

    def enqueue(self):
        return retirement.enqueue(self.db, 'a', 1, self.owner, self.repo, self.root / 'retirement')

    def state(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(r) for r in db.execute('SELECT * FROM ' + table + ' ORDER BY rowid')] for table in (
                'jobs', 'attempts', 'candidates', 'claims', 'events', 'epochs', 'epoch_candidates', 'lane_jobs', 'lane_epochs',
                'pipeline_lanes', 'validations', 'candidate_lifecycle', 'canary_runs')}

    def finish(self, plan, *, decision='park', profile=None):
        header, saved = contract.context(plan)
        result = {'decision': decision, 'summary': 'Permanently park this incomplete unpublished lineage; preserve its evidence.',
                  'snapshot_digest': header['snapshot_digest'], 'evidence': [e['label'] for e in plan['evidence']],
                  'claims': [{**row, 'reason': 'Retain failed card tombstone.' if row['disposition'] == 'retain-oracle' else
                             'Full failed lineage is permanently non-executable.'} for row in contract.claim_dispositions(saved)]
                            if decision == 'park' else []}
        receipt = {'policy': contract.POLICY, 'job_digest': digest(plan), 'commit': plan['base_ref'],
                   'tree': header['tree_binding']['target_tree'], 'workflow_commit': header['workflow_commit'],
                   'execution': lane_receipt(profile or plan['execution_profile']), 'result': result}
        path = self.root / (plan['job_id'] + '-receipt.json')
        path.write_text(store.canonical_json(receipt))
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, 'application/json')
            stamp = store.now()
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at,finished_at) "
                       "VALUES(?,?,1,'supervisor','investigated','retirement-astra',?,?,?,?,?)", (
                           plan['job_id'] + '-attempt', plan['job_id'], plan['base_ref'],
                           json.dumps(invocation(plan['execution_profile'])), stamp, stamp, stamp))
            db.execute("UPDATE jobs SET status='investigated',result_json=? WHERE id=?", (json.dumps(receipt), plan['job_id']))
            store.record_event(db, 'job', plan['job_id'], 'supervisor-finished', {'artifact_digest': checksum})
        return result, path

    def proof(self, header):
        return {key: header[key] for key in ('lane_id', 'generation', 'snapshot_digest')} | {
            'checked_at': store.now(), 'owner': 'trusted test process-tree observer', 'active_processes': []}

    def apply(self, plan, guard=None):
        return retirement.apply(self.db, plan['job_id'], self.repo, self.root / 'applied',
                                **self.scope, process_guard=guard or self.proof)

    def test_exact_packet_survives_its_own_review_and_never_unpauses_lane(self):
        before = self.state()
        plan = self.enqueue()
        self.assertEqual(self.enqueue(), plan)
        self.assertEqual(retirement.collect(self.db, plan['job_id'], self.repo, **self.scope)['status'], 'waiting')
        with closing(store.connect(self.db)) as db:
            row = db.execute('SELECT * FROM jobs WHERE id=?', (self.blocked,)).fetchone()
            self.assertFalse(claims.ready(db, row, self.owner))
        self.finish(plan)
        self.assertEqual(self.enqueue(), plan)
        self.assertEqual(retirement.collect(self.db, plan['job_id'], self.repo, **self.scope)['status'], 'ready')
        after = self.state()
        for table in ('claims', 'candidates', 'epochs', 'epoch_candidates', 'validations', 'candidate_lifecycle', 'canary_runs', 'pipeline_lanes'):
            self.assertEqual(before[table], after[table])

    def test_unicode_snapshot_and_apply_receipt_match_the_review_digest(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE pipeline_lanes SET pause_reason=? WHERE id='a'", ('Retain the owner’s history — café 🧙',))
        prepared = retirement.prepare(self.db, 'a', 1, self.owner, self.repo, self.root / 'retirement')
        plan = self.enqueue()
        self.assertEqual(plan, prepared['job'])
        header, saved = contract.context(plan)
        with closing(store.connect(self.db)) as db:
            source_path = retirement.artifact(db, header['snapshot_digest'])
            self.assertEqual(store.sha256(source_path), digest(saved))
            self.assertIn(b'\\u2019', source_path.read_bytes())
        self.finish(plan)
        result = self.apply(plan, lambda h: {**self.proof(h), 'owner': 'trusted café process observer'})
        self.assertEqual(result['status'], 'retired')
        with closing(store.connect(self.db)) as db:
            audit = retirement.retained_audit(db, result['retirement_digest'])
            self.assertEqual(digest(audit), result['retirement_digest'])
        self.assertEqual(self.apply(plan)['status'], 'already-retired')

    def test_registered_ascii_snapshot_and_audit_keep_their_original_paths(self):
        plan = self.enqueue()
        header, saved = contract.context(plan)
        prior_source = self.root / 'retirement' / (digest(saved) + '-retirement.json')
        prior_source.write_text(store.canonical_json(saved))
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE artifacts SET uri=? WHERE digest=?', (str(prior_source), header['snapshot_digest']))
            source_row = dict(db.execute('SELECT * FROM artifacts WHERE digest=?', (header['snapshot_digest'],)).fetchone())
        self.assertEqual(self.enqueue(), plan)
        self.finish(plan)
        applied = self.apply(plan)
        with closing(store.connect(self.db)) as db, db:
            audit = retirement.retained_audit(db, applied['retirement_digest'])
            prior_audit = self.root / 'applied' / (digest(audit) + '-retirement-applied.json')
            prior_audit.write_text(store.canonical_json(audit))
            db.execute('UPDATE artifacts SET uri=? WHERE digest=?', (str(prior_audit), applied['retirement_digest']))
            audit_row = dict(db.execute('SELECT * FROM artifacts WHERE digest=?', (applied['retirement_digest'],)).fetchone())
        self.assertEqual(self.apply(plan)['status'], 'already-retired')
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute('SELECT * FROM artifacts WHERE digest=?', (header['snapshot_digest'],)).fetchone()), source_row)
            self.assertEqual(dict(db.execute('SELECT * FROM artifacts WHERE digest=?', (applied['retirement_digest'],)).fetchone()), audit_row)

    def test_apply_preserves_history_budgets_oracle_and_unrelated_live_peer(self):
        plan = self.enqueue()
        self.finish(plan)
        peer = self.fixture.peer_lease(self.fixture.b_job['job_id'])
        before = self.state()
        header, saved = contract.context(plan)
        result = self.apply(plan)
        self.assertEqual(result['status'], 'retired')
        self.assertEqual(self.apply(plan)['status'], 'already-retired')
        after = self.state()
        for table in ('attempts', 'lane_jobs', 'lane_epochs', 'validations', 'candidate_lifecycle', 'canary_runs'):
            self.assertEqual(before[table], after[table])
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.epoch))
            self.assertEqual(dict(db.execute('SELECT * FROM jobs WHERE id=?', (peer['id'],)).fetchone()), peer)
            remaining = retirement.rows(db, 'SELECT * FROM claims WHERE job_id=?', (self.blocked,))
            self.assertEqual(remaining, [row for row in saved['claims'] if row['claim_kind'] == 'oracle'])
            self.assertEqual(lanes.lane(db, 'a')['generation'], 2)
            self.assertEqual(lanes.lane(db, 'a')['phase'], 'parked')
            self.assertTrue(lanes.lane(db, 'a')['pause_reason'])
        for before_job in before['jobs']:
            after_job = next(j for j in after['jobs'] if j['id'] == before_job['id'])
            self.assertEqual(before_job['job_json'], after_job['job_json'])
            self.assertEqual(before_job['result_json'], after_job['result_json'])
            self.assertEqual(before_job['automatic_edit_retries'], after_job['automatic_edit_retries'])
            self.assertEqual(before_job['automatic_validation_retries'], after_job['automatic_validation_retries'])

    def test_selected_candidate_cannot_be_reselected_or_old_jobs_claimed(self):
        plan = self.enqueue()
        self.finish(plan)
        _, saved = contract.context(plan)
        self.apply(plan)
        with closing(store.connect(self.db)) as db:
            for job_id in (saved['selected']['job_id'], saved['blocked_job_id']):
                row = db.execute('SELECT * FROM jobs WHERE id=?', (job_id,)).fetchone()
                self.assertEqual(row['status'], 'retired')
                self.assertFalse(claims.ready(db, row, self.owner))
            with self.assertRaisesRegex(ValueError, 'unreserved fresh cohort'):
                retirement.require_not_retired(db, 'a', 2)
            with self.assertRaisesRegex(ValueError, 'unreserved fresh cohort'):
                lanes.resume_lane(db, 'a', 2, self.owner)
            lanes.fence_lane(db, 'a', 2, 'another stopped generation fence is not a fresh cohort grant', self.owner)
            with self.assertRaisesRegex(ValueError, 'unreserved fresh cohort'):
                lanes.resume_lane(db, 'a', 3, self.owner)
            with self.assertRaisesRegex(ValueError, 'unreserved fresh cohort'):
                lanes.require_lane(db, 'a', 3, self.owner)
            self.assertEqual(lanes.require_lane(db, 'b', 1, self.owner)['id'], 'b')
        with self.assertRaises(ValueError):
            fixtures.epoch.freeze_epoch(self.db, self.fixture.base, {'test': 'retirement'}, self.root / 'resurrect.json',
                candidate_ids=[saved['selected']['id']], max_cards=2, authority=self.owner, lane_id='a', generation=2)

    def test_snapshot_change_after_process_check_rejects_atomically(self):
        plan = self.enqueue()
        self.finish(plan)
        def mutate(header):
            # Proves external observation holds no SQLite writer lock.
            with closing(store.connect(self.db)) as db, db:
                db.execute('UPDATE jobs SET automatic_edit_retries=1 WHERE id=?', (self.blocked,))
            return self.proof(header)
        with self.assertRaisesRegex(ValueError, 'stale'):
            self.apply(plan, mutate)
        with closing(store.connect(self.db)) as db:
            self.assertIsNotNone(repair.pending(db, self.epoch))
            self.assertEqual(lanes.lane(db, 'a')['generation'], 1)

    def test_changed_claim_ownership_rejects_without_partial_release(self):
        plan = self.enqueue()
        self.finish(plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("DELETE FROM claims WHERE job_id=? AND claim_kind='path'", (self.blocked,))
        before = self.state()
        with self.assertRaisesRegex(ValueError, 'stale'):
            self.apply(plan)
        self.assertEqual(before, self.state())

    def test_corrupt_snapshot_or_model_receipt_cannot_retire(self):
        plan = self.enqueue()
        _, receipt = self.finish(plan)
        header, _ = contract.context(plan)
        with closing(store.connect(self.db)) as db:
            snapshot_path = retirement.artifact(db, header['snapshot_digest'])
        for path in (snapshot_path, receipt):
            original = path.read_bytes()
            path.write_text('{}')
            before = self.state()
            with self.assertRaisesRegex(ValueError, 'corrupt'):
                self.apply(plan)
            self.assertEqual(before, self.state())
            path.write_bytes(original)

    def test_live_publisher_row_cannot_be_abandoned(self):
        plan = self.enqueue()
        self.finish(plan)
        with closing(store.connect(self.db)) as db, db:
            build_id = db.execute('SELECT id FROM epoch_builds WHERE epoch_id=?', (self.epoch,)).fetchone()[0]
            db.execute("INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,"
                       "lease_expires_at,created_at,updated_at) VALUES('owned-publisher','a',1,?,'publisher',?,'leased',?,?,?)",
                       (build_id, self.fixture.base, '2099-01-01T00:00:00+00:00', store.now(), store.now()))
        before = self.state()
        with self.assertRaisesRegex(ValueError, 'publication intent'):
            self.apply(plan)
        self.assertEqual(before, self.state())

    def test_live_attempt_even_with_terminal_job_blocks_retirement(self):
        plan = self.enqueue()
        self.finish(plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE attempts SET stage='editing' WHERE job_id=?", (self.blocked,))
        before = self.state()
        with self.assertRaisesRegex(ValueError, 'quiescent'):
            self.apply(plan)
        self.assertEqual(before, self.state())

    def test_build_or_publication_intent_blocks_retirement(self):
        plan = self.enqueue()
        self.finish(plan)
        with closing(store.connect(self.db)) as db, db:
            build_id = db.execute('SELECT id FROM epoch_builds WHERE epoch_id=?', (self.epoch,)).fetchone()[0]
            store.record_event(db, 'epoch-build', build_id, 'publication-intent-retained', {'digest': 'a' * 64})
        before = self.state()
        with self.assertRaisesRegex(ValueError, 'publication intent'):
            self.apply(plan)
        self.assertEqual(before, self.state())

    def test_missing_or_live_or_wrong_scope_process_proof_is_rejected(self):
        plan = self.enqueue()
        self.finish(plan)
        for alter in (lambda p: None, lambda p: {**p, 'active_processes': [123]}, lambda p: {**p, 'generation': 99},
                      lambda p: {**p, 'checked_at': '2000-01-01T00:00:00+00:00'}):
            before = self.state()
            with self.assertRaisesRegex(ValueError, 'process'):
                self.apply(plan, lambda h: alter(self.proof(h)))
            self.assertEqual(before, self.state())
        with self.assertRaises(TypeError):
            retirement.apply(self.db, plan['job_id'], self.repo, self.root / 'applied', **self.scope)

    def test_wrong_lane_wrong_role_and_forged_abandonment_fail_closed(self):
        plan = self.enqueue()
        self.finish(plan, profile='luna-edit')
        with self.assertRaisesRegex(ValueError, 'model|lane'):
            self.apply(plan)
        with closing(store.connect(self.db)) as db, db:
            with self.assertRaisesRegex(ValueError, 'wrong retirement'):
                retirement.retained_packet(db, plan['job_id'], self.repo, self.owner, 'b', 1)
            prior = repair.pending(db, self.epoch)
            store.record_event(db, 'epoch', self.epoch, retirement.ABANDONED, {'admission_event_id': prior['id']})
            self.assertEqual(repair.pending(db, self.epoch)['id'], prior['id'])

    def test_result_cannot_release_only_conflicts_or_oracle_or_grant_new_work(self):
        plan = self.enqueue()
        result, _ = self.finish(plan)
        for mutate in (lambda r: r['claims'].pop(), lambda r: r.update(replacements=[]),
                       lambda r: r.update(decision='repair'), lambda r: r['claims'][0].update(disposition='release')):
            altered = copy.deepcopy(result)
            mutate(altered)
            with self.assertRaises(ValueError):
                contract.parse_result(altered, plan)
        for mutate in (lambda r: r.update(decision='refused'), lambda r: r.update(snapshot_digest='f' * 64),
                       lambda r: r['claims'].pop(), lambda r: r['claims'][0].update(disposition='release')):
            original = copy.deepcopy(result)
            mutate(original)
            with self.assertRaises(ValueError):
                contract.preserve_result(original, result)
        corrected = copy.deepcopy(result)
        corrected['claims'][0]['reason'] = 'Clarified permanent tombstone rationale.'
        contract.preserve_result(result, corrected)

    def test_refusal_is_permanent_and_cannot_reset_proposal_allowance(self):
        plan = self.enqueue()
        self.finish(plan, decision='refused')
        self.assertEqual(retirement.collect(self.db, plan['job_id'], self.repo, **self.scope)['status'], 'refused')
        with self.assertRaisesRegex(ValueError, 'did not authorize'):
            self.apply(plan)
        self.assertEqual(self.enqueue(), plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE jobs SET automatic_edit_retries=1 WHERE id=?', (self.blocked,))
        with self.assertRaisesRegex(ValueError, 'stale'):
            self.enqueue()


class RetirementArtifactTests(unittest.TestCase):
    def test_repeated_unicode_preparation_keeps_bad_unregistered_staging_files(self):
        value = {'reason': 'Preserve the owner’s unpublished café history 🧙'}
        with tempfile.TemporaryDirectory() as directory:
            for suffix in ('-retirement.json', '-retirement-applied.json'):
                with self.subTest(suffix=suffix):
                    name = digest(value) + suffix
                    old_path = Path(directory) / name
                    old_bytes = store.canonical_json(value).encode()
                    old_path.write_bytes(old_bytes)
                    self.assertNotEqual(store.sha256(old_path), digest(value))
                    path = retirement.immutable(directory, name, value)
                    self.assertNotEqual(path, old_path)
                    self.assertEqual(store.sha256(path), digest(value))
                    self.assertEqual(retirement.immutable(directory, name, value), path)
                    self.assertEqual(old_path.read_bytes(), old_bytes)


if __name__ == '__main__':
    unittest.main()
