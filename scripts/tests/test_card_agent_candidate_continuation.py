"""A reviewed failed candidate seeds one edit without validation or budget credit."""
from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest import mock

import test_card_agent_draft_queue as fixtures
from test_card_agent_draft_queue import coordinator, store
import card_agent_draft as draft
import card_agent_draft_queue as queue

REASON = 'Preserve until-source-leaves behavior; narrow the ended guard to tapped/condition intervals. Keep full replay at meaningful boundaries, not every inert priority pass. No budget or evidence reductions.'


class CandidateContinuationTests(unittest.TestCase):
    git = fixtures.DraftQueueTests.git
    lease = fixtures.DraftQueueTests.lease
    events = fixtures.DraftQueueTests.events

    def setUp(self):
        fixtures.DraftQueueTests.setUp(self)
        self.git('add', '.')
        self.git('commit', '-qm', 'Candidate with failed behavior')
        self.commit = self.git('rev-parse', 'HEAD').strip()
        bundle = self.root / 'candidate.bundle'
        self.git('bundle', 'create', str(bundle), 'HEAD', '^' + self.job['base_ref'])
        self.candidate = {'contract': 'card-edit-candidate-v1', 'schema_version': 1, 'job_id': self.job['job_id'],
                          'base_commit': self.job['base_ref'], 'commit': self.commit,
                          'tree': self.git('rev-parse', 'HEAD^{tree}').strip(), 'bundle': str(bundle),
                          'bundle_sha256': store.sha256(bundle), 'changed_paths': [self.relative],
                          'executor_provenance': {'workflow_commit': self.job['base_ref']}}
        path = self.root / 'candidate.json'
        path.write_text(json.dumps(self.candidate))
        result = {**self.result, 'decision': 'completed', 'reason': '', 'case_ids': self.job['evidence']['set_cases'],
                  'commit_message': 'Candidate with failed behavior'}
        result_path = self.root / 'candidate-result.json'
        result_path.write_text(json.dumps(result))
        coordinator.finish_job(self.database, self.job['job_id'], 'worker-parent', result_path, path,
                               'attempt-parent', attempt_state={'stage': 'candidate'})
        self.candidate_id = self.job['job_id'] + ':g1'
        self.validation_id = self.candidate_id + ':v3'
        self.log = self.root / 'verification.log'
        self.log.write_text('source-bounded-basic-land-type-source-departs failed; replay test exceeded 2 seconds\n')
        for number in range(3):
            if number:
                coordinator.retry_validation(self.database, self.job['job_id'], automatic_limit=1 if number == 1 else None)
            coordinator.claim_validation(self.database, 'validator', 300)
            coordinator.fail_validation(self.database, self.job['job_id'], 'validator', 'Full gate failed', logs=[self.log])
        store.set_leasing_paused(self.database, True, 'review failed candidate')
        # The fixture repo omits executor scripts; production uses the real historical pin validator.
        self.provenance = mock.patch('card_agent_provenance.validate')
        self.provenance.start()
        self.addCleanup(self.provenance.stop)

    def authorize(self, **changes):
        options = {'resume_candidate': self.candidate_id, 'validation_id': self.validation_id,
                   'reason': REASON, 'repo': self.repo, **changes}
        coordinator.retry_job(self.database, self.job['job_id'], **options)

    def claim(self, attempt='attempt-retry'):
        store.set_leasing_paused(self.database, False, 'run reviewed continuation')
        self.lease('worker-retry', attempt)
        return queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry', attempt, repo=self.repo)

    def history(self):
        with closing(store.connect(self.database)) as db:
            return {table: [dict(r) for r in db.execute('SELECT * FROM ' + table)]
                    for table in ('attempts', 'candidates', 'candidate_lifecycle', 'validations', 'claims', 'epochs', 'epoch_candidates')}

    def add_interrupted_recheck(self, status='expired'):
        with closing(store.connect(self.database)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO validations(id,candidate_id,validation_number,worker,status,created_at,updated_at,finished_at) "
                       "VALUES(?,?,4,'validator',?,?,?,?)",
                       (self.candidate_id + ':v4', self.candidate_id, status, stamp, stamp, stamp))
            db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?", (self.job['job_id'],))

    def test_interrupted_recheck_preserves_the_last_completed_failure(self):
        self.add_interrupted_recheck()
        before = self.history()
        self.authorize()
        self.assertEqual(self.history(), before)
        with closing(store.connect(self.database)) as db:
            event = db.execute("SELECT payload_json FROM events WHERE event_type='candidate-retry-authorized'").fetchone()
            receipt = json.loads(event[0])
            self.assertEqual(receipt['validation']['id'], self.validation_id)
            self.assertEqual([row['id'] for row in receipt['interrupted_validations']], [self.candidate_id + ':v4'])
        envelope = self.claim()
        self.assertEqual(draft.validate_continuation(envelope, self.job, 'attempt-retry')[1]['verification'], 'unverified')

    def test_completed_or_unfinished_recheck_cannot_be_ignored(self):
        self.add_interrupted_recheck('passed')
        with self.assertRaisesRegex(ValueError, 'latest failed validation'):
            self.authorize()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE validations SET status='expired',finished_at=NULL WHERE validation_number=4")
        with self.assertRaisesRegex(ValueError, 'latest failed validation'):
            self.authorize()
        with self.assertRaisesRegex(ValueError, 'only failed'):
            coordinator.retry_job(self.database, self.job['job_id'])

    def test_manual_retry_restores_exact_candidate_and_diagnostics_with_history(self):
        before = self.history()
        self.authorize()
        self.assertEqual(self.history(), before)
        with closing(store.connect(self.database)) as db:
            job = db.execute('SELECT * FROM jobs').fetchone()
            self.assertEqual(job['status'], 'queued')
            self.assertIsNone(job['candidate_json'])
            self.assertEqual((job['automatic_edit_retries'], job['automatic_validation_retries']), (0, 1))
        envelope = self.claim()
        auth, checkpoint = draft.validate_continuation(envelope, self.job, 'attempt-retry')
        self.assertEqual(auth['authorization']['event_type'], 'candidate-retry-authorized')
        self.assertEqual(auth['authorization']['reason'], REASON)
        self.assertIn('source-bounded-basic-land', checkpoint['notes']['log']['text'])
        self.assertEqual(checkpoint['verification'], 'unverified')
        retry = self.root / 'retry-tree'
        self.git('worktree', 'add', '--quiet', '--detach', str(retry), self.job['base_ref'])
        paths = {'worktree': retry, 'continuation': self.root / 'continued.json', 'continuation_notes': self.root / 'notes.json'}
        draft.restore(paths, {**self.job, 'base_commit': self.job['base_ref'], 'attempt_id': 'attempt-retry'}, envelope)
        self.assertEqual((retry / self.relative).read_bytes(), self.fixture.read_bytes())
        approval = self.events('candidate-retry-authorized')[0]
        self.assertEqual(approval['candidate']['id'], self.candidate_id)
        self.assertEqual(approval['validation']['id'], self.validation_id)
        self.assertEqual(approval['prior_job']['automatic_validation_retries'], 1)
        self.assertEqual(queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry', 'attempt-retry', repo=self.repo), envelope)
        self.assertEqual(len(self.events('draft-continuation-issued')), 1)

    def test_no_second_dispatch_or_automatic_budget_after_interruption(self):
        self.authorize()
        self.claim()
        coordinator.fail_job(self.database, self.job['job_id'], 'worker-retry', 'worker stopped', 'attempt-retry')
        with self.assertRaisesRegex(ValueError, 'another automatic editor retry'):
            coordinator.retry_job(self.database, self.job['job_id'], automatic_limit=1)
        coordinator.retry_job(self.database, self.job['job_id'])
        with self.assertRaisesRegex(ValueError, 'next attempt'):
            self.claim('attempt-not-authorized')
        self.assertEqual(len(self.events('draft-continuation-issued')), 1)

    def test_current_failure_reason_and_manual_complete_options_required(self):
        for options in ({'validation_id': self.candidate_id + ':v1'}, {'resume_candidate': self.job['job_id'] + ':g2'},
                        {'reason': ' '}, {'reason': 'x' * 501}, {'automatic_limit': 1}, {'validation_id': None}):
            with self.subTest(options=options), self.assertRaises(ValueError):
                self.authorize(**options)
        self.assertEqual(self.events('candidate-retry-authorized'), [])

    def test_unpaused_or_verified_candidate_cannot_be_edited(self):
        store.set_leasing_paused(self.database, False, 'not a retry boundary')
        with self.assertRaisesRegex(ValueError, 'paused, quiescent'):
            self.authorize()
        store.set_leasing_paused(self.database, True, 'boundary')
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE candidates SET status='verified'")
        with self.assertRaisesRegex(ValueError, 'current failed candidate'):
            self.authorize()

    def test_candidate_bundle_and_failed_log_tampering_rejected(self):
        for path in (Path(self.candidate['bundle']), self.log):
            data = path.read_bytes()
            path.write_bytes(data + b'changed')
            with self.assertRaisesRegex(ValueError, 'missing or corrupt'):
                self.authorize()
            path.write_bytes(data)

    def test_assignment_pin_and_checkpoint_changes_rejected_at_issuance(self):
        self.authorize()
        checkpoint_path = Path(self.events('candidate-retry-authorized')[0]['checkpoint_path'])
        data = checkpoint_path.read_bytes()
        checkpoint_path.write_bytes(data + b' ')
        with self.assertRaisesRegex(ValueError, 'missing or corrupt'):
            self.claim()
        checkpoint_path.write_bytes(data)
        self.git('commit', '--allow-empty', '-qm', 'Changed executor pin')
        with self.assertRaisesRegex(ValueError, 'executor pin'):
            queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry', 'attempt-retry', repo=self.repo)
        self.git('switch', '--quiet', '--detach', self.commit)
        with closing(store.connect(self.database)) as db, db:
            changed = copy.deepcopy(self.job)
            changed['contract_spec'] += ' Changed assignment.'
            db.execute('UPDATE jobs SET job_json=?', (json.dumps(changed),))
        with self.assertRaisesRegex(ValueError, 'changed its job'):
            queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry', 'attempt-retry', repo=self.repo)

    def test_prepare_apply_cas_rejects_concurrent_history_change(self):
        original = queue.prepare_candidate_retry
        def raced(*args):
            prepared = original(*args)
            with closing(store.connect(self.database)) as db, db:
                db.execute('UPDATE jobs SET automatic_edit_retries=1')
            return prepared
        with mock.patch.object(queue, 'prepare_candidate_retry', side_effect=raced):
            with self.assertRaisesRegex(ValueError, 'boundary changed'):
                self.authorize()
        self.assertEqual(self.events('candidate-retry-authorized'), [])

    def test_prepare_apply_cas_rejects_executor_pin_change(self):
        original = queue.prepare_candidate_retry
        def raced(*args):
            prepared = original(*args)
            self.git('commit', '--allow-empty', '-qm', 'Changed reviewed executor')
            return prepared
        with mock.patch.object(queue, 'prepare_candidate_retry', side_effect=raced):
            with self.assertRaisesRegex(ValueError, 'boundary changed'):
                self.authorize()
        self.assertEqual(self.events('candidate-retry-authorized'), [])

    def test_candidate_authorization_is_single_use_and_cli_is_manual(self):
        args = coordinator.argument_parser().parse_args(['retry', str(self.database), self.job['job_id'],
            '--resume-candidate', self.candidate_id, '--validation-id', self.validation_id, '--reason', REASON])
        self.assertIsNone(args.automatic_limit)
        self.assertEqual(args.resume_candidate, self.candidate_id)
        self.authorize()
        # A stale restore of the prior mutable job row cannot renew this event.
        prior = self.events('candidate-retry-authorized')[0]['prior_job']
        with closing(store.connect(self.database)) as db, db:
            db.execute('UPDATE jobs SET status=?,candidate_json=? WHERE id=?',
                       (prior['status'], prior['candidate_json'], self.job['job_id']))
        with self.assertRaisesRegex(ValueError, 'already spent'):
            self.authorize()
        self.assertEqual(len(self.events('candidate-retry-authorized')), 1)

    def test_new_candidate_generation_inherits_prior_lifetime(self):
        self.authorize()
        self.claim()
        with closing(store.connect(self.database)) as db, db:
            before = dict(db.execute('SELECT * FROM candidate_lifecycle WHERE candidate_id=?', (self.candidate_id,)).fetchone())
            new = store.record_candidate(db, self.job['job_id'], 'attempt-retry', self.candidate)
            after = dict(db.execute('SELECT * FROM candidate_lifecycle WHERE candidate_id=?', (new,)).fetchone())
            self.assertEqual(new, self.job['job_id'] + ':g2')
            self.assertEqual({k: v for k, v in after.items() if k != 'candidate_id'},
                             {k: v for k, v in before.items() if k != 'candidate_id'})

    def mutate_required_claim(self, defect):
        key, kind = store.job_requirement_rows(self.job)[0]
        with closing(store.connect(self.database)) as db, db:
            if defect == 'missing':
                db.execute('DELETE FROM claims WHERE claim_key=?', (key,))
            elif defect == 'transferred':
                db.execute("INSERT OR IGNORE INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                           "SELECT 'other-job',wave_id,kind,route,priority,'proposed',job_json,created_at,updated_at FROM jobs WHERE id=?",
                           (self.job['job_id'],))
                db.execute("UPDATE claims SET job_id='other-job' WHERE claim_key=?", (key,))
            elif defect == 'wrong-kind':
                db.execute("UPDATE claims SET claim_kind='path' WHERE claim_key=?", (key,))
            else:
                db.execute('INSERT OR REPLACE INTO claims VALUES(?,?,?)', (key, self.job['job_id'], kind))

    def test_missing_transferred_or_wrong_kind_claim_blocks_approval(self):
        for defect in ('missing', 'transferred', 'wrong-kind'):
            with self.subTest(defect=defect):
                self.mutate_required_claim(defect)
                with self.assertRaisesRegex(ValueError, 'every declared claim'):
                    self.authorize()
                self.mutate_required_claim('restore')
        self.assertEqual(self.events('candidate-retry-authorized'), [])

    def test_missing_transferred_or_wrong_kind_claim_blocks_issuance(self):
        self.authorize()
        store.set_leasing_paused(self.database, False, 'run authorized retry')
        self.lease('worker-retry', 'attempt-retry')
        for defect in ('missing', 'transferred', 'wrong-kind'):
            with self.subTest(defect=defect):
                self.mutate_required_claim(defect)
                with self.assertRaisesRegex(ValueError, 'every declared claim'):
                    queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry', 'attempt-retry', repo=self.repo)
                self.mutate_required_claim('restore')
        self.assertEqual(self.events('draft-continuation-issued'), [])

    def test_extra_retained_claim_is_allowed_and_preserved(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("INSERT INTO claims VALUES('semantic:retained-extra',?,'semantic')", (self.job['job_id'],))
        self.authorize()
        self.claim()
        self.assertIn('semantic:retained-extra', {r['claim_key'] for r in self.events('candidate-retry-authorized')[0]['claims']})

    def test_active_foreign_reservation_blocks_approval_and_issuance(self):
        key = store.job_requirement_rows(self.job)[0][0]
        with closing(store.connect(self.database)) as db, db:
            db.execute('INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)', (key, 'other-owner', 'reserved', None, store.now(), store.now()))
        with self.assertRaisesRegex(ValueError, 'every declared claim'):
            self.authorize()
        with closing(store.connect(self.database)) as db, db:
            db.execute('UPDATE owner_reservations SET expires_epoch=-1')
        self.authorize()
        store.set_leasing_paused(self.database, False, 'run authorized retry')
        self.lease('worker-retry', 'attempt-retry')
        with closing(store.connect(self.database)) as db, db:
            db.execute('UPDATE owner_reservations SET expires_epoch=NULL')
        with self.assertRaisesRegex(ValueError, 'every declared claim'):
            queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry', 'attempt-retry', repo=self.repo)


if __name__ == '__main__':
    unittest.main()
