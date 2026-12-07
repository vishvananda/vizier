from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import card_agent_draft as draft
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
from card_agent_profiles import credential_channel, lane_receipt, resolve
from card_agent_fixtures import OPTIMISTIC as fixtures


class DraftRetryTests(unittest.TestCase):
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job

    def setUp(self):
        fixtures.OptimisticTests.setUp(self)
        capacity = patch.object(execution.backend, 'capacity_hold', return_value=None)
        capacity.start()
        self.addCleanup(capacity.stop)

    def seed(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        (self.repo / self.path).write_text('retained unverified implementation\n')
        self.old = (self.root / 'original-attempt').resolve()
        self.checkpoint = self.retain(self.old, self.identity)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked',attempt=? WHERE id=?",
                       (str(self.old), self.identity))

    def retain(self, root, attempt_id):
        directory = root.resolve() / 'jobs' / self.identity
        directory.mkdir(parents=True)
        checkpoint = {'contract': draft.CONTRACT, 'schema_version': 1, 'verification': 'unverified',
            'binding': draft.job_binding(self.assignment), 'attempt_id': attempt_id, 'parent': None,
            'files': draft.snapshot(self.repo, self.assignment)['files'],
            'executor_provenance': {'test': 'retained-runner'},
            'notes': {key: None for key in ('result', 'state', 'tool_state', 'log')}}
        path = directory / 'draft-checkpoint.json'
        descriptor = {'verification': 'unverified', 'sha256': draft.write_json(path, checkpoint),
            'attempt_id': attempt_id, 'parent': None, 'path': str(path),
            'changed_paths': [self.path]}
        (directory / 'state.json').write_text(json.dumps({'stage': 'needs_review', 'draft_checkpoint': descriptor}))
        (directory / 'job.json').write_text(json.dumps({**self.assignment, 'attempt_id': attempt_id}))
        return path

    def row(self):
        with closing(staging.connect(self.db)) as db:
            return dict(db.execute('SELECT * FROM packets WHERE id=?', (self.identity,)).fetchone())

    def test_resumed_runner_receives_exact_unverified_draft_and_guidance(self):
        self.seed()
        before = self.checkpoint.read_bytes()
        execution.retry(self.db, 'editor', self.identity, 'Five passing tests satisfy the proof; finish the set case.', resume_draft=True)
        captured = []
        def run(command, **kwargs):
            attempt_id = command[command.index('--attempt-id') + 1]
            envelope = json.loads(Path(command[command.index('--resume-draft') + 1]).read_text())
            authorization, checkpoint = draft.validate_continuation(envelope, self.assignment, attempt_id)
            self.assertNotEqual(attempt_id, self.identity)
            self.assertEqual(authorization['parent_attempt_id'], self.identity)
            self.assertEqual(authorization['authorization']['event_type'], 'terminal-retry-authorized')
            self.assertEqual(checkpoint['verification'], 'unverified')
            self.assertEqual(draft.encode(checkpoint), before)
            captured.append(attempt_id)
            self.retain(self.root / 'second-attempt', attempt_id)
            raise RuntimeError('test terminal result')
        with patch.object(execution, 'bounded_run', side_effect=run):
            with self.assertRaisesRegex(RuntimeError, 'test terminal'):
                execution.run_packet(self.db, self.identity, self.root / 'second-attempt')
        self.assertEqual(self.row()['status'], 'parked')
        self.assertIsNone(self.row()['candidate'])
        self.assertEqual(self.row()['job'], json.dumps(self.assignment))
        self.assertEqual(self.checkpoint.read_bytes(), before)
        execution.retry(self.db, 'editor', self.identity, 'Resume the second retained attempt.', resume_draft=True)
        def second(command, **kwargs):
            attempt_id = command[command.index('--attempt-id') + 1]
            envelope = json.loads(Path(command[command.index('--resume-draft') + 1]).read_text())
            authorization, _ = draft.validate_continuation(envelope, self.assignment, attempt_id)
            self.assertNotEqual(attempt_id, captured[0])
            self.assertEqual(authorization['parent_attempt_id'], captured[0])
            raise RuntimeError('second terminal result')
        with patch.object(execution, 'bounded_run', side_effect=second):
            with self.assertRaisesRegex(RuntimeError, 'second terminal'):
                execution.run_packet(self.db, self.identity, self.root / 'third-attempt')
        with self.assertRaisesRegex(ValueError, 'budget exhausted'):
            execution.retry(self.db, 'editor', self.identity, 'No fourth attempt.', resume_draft=True)

    def test_packet_review_retry_restores_the_reviewers_cumulative_draft(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        review_assignment = {**self.assignment, 'execution_profile': 'opus-packet-review'}
        (self.repo / self.path).write_text('opus corrected implementation\n')
        old = (self.root / 'original-review').resolve()
        directory = old / 'jobs' / self.identity
        directory.mkdir(parents=True)
        parent = self.identity + '-opus-review-original'
        checkpoint = {'contract': draft.CONTRACT, 'schema_version': 1, 'verification': 'unverified',
            'binding': draft.job_binding(review_assignment), 'attempt_id': parent, 'parent': None,
            'files': draft.snapshot(self.repo, review_assignment)['files'],
            'executor_provenance': {'test': 'retained-opus-review'},
            'notes': {key: None for key in ('result', 'state', 'tool_state', 'log')}}
        checkpoint_path = directory / 'draft-checkpoint.json'
        descriptor = {'verification': 'unverified', 'sha256': draft.write_json(checkpoint_path, checkpoint),
            'attempt_id': parent, 'parent': None, 'path': str(checkpoint_path),
            'changed_paths': [self.path]}
        (directory / 'state.json').write_text(json.dumps(
            {'stage': 'needs_review', 'draft_checkpoint': descriptor}))
        (directory / 'job.json').write_text(json.dumps(
            {**review_assignment, 'attempt_id': parent}))
        candidate = {'retained': 'exact-luna-candidate'}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed',attempt=?,candidate=? WHERE id=?",
                       (str(old), json.dumps(candidate), self.identity))

        execution.retry(self.db, 'packet-review', self.identity,
                        'The compatible runtime now accepts the legacy baseline.', resume_draft=True)

        def run(command, **_kwargs):
            self.assertIn('--resume-draft', command)
            self.assertNotIn('--seed-candidate', command)
            attempt_id = command[command.index('--attempt-id') + 1]
            envelope = json.loads(Path(command[command.index('--resume-draft') + 1]).read_text())
            authorization, restored = draft.validate_continuation(
                envelope, review_assignment, attempt_id)
            self.assertEqual(authorization['parent_attempt_id'], parent)
            self.assertEqual(restored, checkpoint)
            raise RuntimeError('test terminal result')

        with patch.object(execution, 'bounded_run', side_effect=run):
            with self.assertRaisesRegex(RuntimeError, 'test terminal'):
                execution.run_packet_review(self.db, self.identity, self.root / 'continued-review')
        self.assertEqual(self.row()['status'], 'review-failed')

    def test_review_foundation_supersession_rebinds_the_exact_stopped_draft(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        review_assignment = {**self.assignment, 'execution_profile': 'opus-packet-review'}
        (self.repo / self.path).write_text('reviewer repaired implementation\n')
        old = (self.root / 'failed-review').resolve()
        directory = old / 'jobs' / self.identity
        directory.mkdir(parents=True)
        parent = self.identity + '-review-foundation'
        checkpoint = {'contract': draft.CONTRACT, 'schema_version': 1, 'verification': 'unverified',
            'binding': draft.job_binding(review_assignment), 'attempt_id': parent, 'parent': None,
            'files': draft.snapshot(self.repo, review_assignment)['files'],
            'executor_provenance': {'test': 'retained-review-foundation'},
            'notes': {key: None for key in ('result', 'state', 'tool_state', 'log')}}
        checkpoint_path = directory / 'draft-checkpoint.json'
        descriptor = {'verification': 'unverified', 'sha256': draft.write_json(checkpoint_path, checkpoint),
            'attempt_id': parent, 'parent': None, 'path': str(checkpoint_path),
            'changed_paths': [self.path]}
        (directory / 'state.json').write_text(json.dumps(
            {'stage': 'needs_foundation', 'draft_checkpoint': descriptor}))
        (directory / 'job.json').write_text(json.dumps(
            {**review_assignment, 'attempt_id': parent}))
        with closing(staging.connect(self.db)) as db, db:
            implementation = {'retained': 'original-candidate',
                'executor_provenance': {'test': 'retained-editor'},
                'execution': lane_receipt('luna-edit')}
            db.execute("UPDATE packets SET status='review-failed',attempt=?,candidate=? WHERE id=?",
                       (str(old), json.dumps(implementation), self.identity))
            staging.record(db, 'packet-review-started', {
                'job_id': self.identity, 'review_base': self.base,
                'attempt': str(old), 'attempt_id': parent})

        successor = copy.deepcopy(self.assignment)
        successor['job_id'] += '-codec'
        successor['claims']['serialized_boundaries'] = ['snapshot-codec']
        successor['path_grant']['exact'].append('proto/vizier/mtg/v2/private.proto')
        successor['path_grant']['exact'].sort()
        successor['contract_spec'] = 'Finish the retained packet and exact checkpoint codec.'
        prepared = execution.superseded_review_draft(
            self.db, self.identity, successor, self.root / 'rebound-review')

        candidate = prepared['candidate']
        self.assertEqual((prepared['review_base'], prepared['checkpoint_sha256'],
                          prepared['parent_attempt_id']),
                         (self.base, descriptor['sha256'], parent))
        self.assertEqual((candidate['job_id'], candidate['base_commit'], candidate['claims']),
                         (successor['job_id'], self.base, successor['claims']))
        self.assertEqual(candidate['changed_paths'], [self.path])
        self.git('bundle', 'verify', candidate['bundle'])
        staging.supersede(
            self.db, self.identity, successor, 'Add the exact stopped-review schema owner.',
            candidate=candidate, review_base=self.base)
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?',
                             (successor['job_id'],)).fetchone()
        self.assertEqual((row[0], json.loads(row[1])), ('candidate', candidate))

    def awaiting_review(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                       (json.dumps({'retained': 'exact-luna-candidate'}), self.identity))

    def advance_main(self):
        moves = self.repo / 'main-moved.txt'
        moves.write_text((moves.read_text() if moves.exists() else '') + 'main moved\n')
        self.git('add', '-A')
        self.git('commit', '-qm', 'Main moved')
        target = self.git('rev-parse', 'HEAD')
        staging.advance_base(self.db, target)
        return target

    def review_started(self):
        seen = {}
        def run(command, **_kwargs):
            seen['job'] = json.loads(Path(command[command.index('run') + 1]).read_text())
            seen['seeded'] = '--seed-candidate' in command
            raise RuntimeError('test terminal result')
        with patch.object(execution, 'bounded_run', side_effect=run):
            with self.assertRaisesRegex(RuntimeError, 'test terminal'):
                execution.run_packet_review(self.db, self.identity, self.root / f"review-{len(list(self.root.glob('review-*')))}")
        with closing(staging.connect(self.db)) as db:
            event = json.loads(db.execute("SELECT payload FROM history WHERE kind='packet-review-started' "
                                          "ORDER BY id DESC LIMIT 1").fetchone()[0])
        return seen, event

    def test_a_first_review_is_pinned_to_the_staging_base_of_its_start_and_stays_there(self):
        self.awaiting_review()
        assigned = self.assignment['base_ref']
        moved = self.advance_main()
        seen, event = self.review_started()
        self.assertEqual((seen['job']['base_ref'], event['review_base'], seen['seeded']), (moved, moved, True))
        self.assertEqual(self.row()['job'], json.dumps(self.assignment))   # the assignment itself never changes
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(staging.review_base(db, self.identity, self.assignment), moved)
        # Main moves again; a retry of this packet's review stays on the base it was pinned to.
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='candidate' WHERE id=?", (self.identity,))
        later = self.advance_main()
        seen, event = self.review_started()
        self.assertNotEqual(later, moved)
        self.assertEqual((seen['job']['base_ref'], event['review_base']), (moved, moved))
        self.assertEqual(assigned, self.assignment['base_ref'])

    def test_a_review_that_resumes_a_draft_stays_on_the_base_the_draft_was_made_on(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        review_assignment = {**self.assignment, 'execution_profile': 'opus-packet-review'}
        (self.repo / self.path).write_text('opus corrected implementation\n')
        old = (self.root / 'original-review').resolve()
        directory = old / 'jobs' / self.identity
        directory.mkdir(parents=True)
        parent = self.identity + '-opus-review-original'
        checkpoint = {'contract': draft.CONTRACT, 'schema_version': 1, 'verification': 'unverified',
            'binding': draft.job_binding(review_assignment), 'attempt_id': parent, 'parent': None,
            'files': draft.snapshot(self.repo, review_assignment)['files'],
            'executor_provenance': {'test': 'retained-opus-review'},
            'notes': {key: None for key in ('result', 'state', 'tool_state', 'log')}}
        checkpoint_path = directory / 'draft-checkpoint.json'
        descriptor = {'verification': 'unverified', 'sha256': draft.write_json(checkpoint_path, checkpoint),
            'attempt_id': parent, 'parent': None, 'path': str(checkpoint_path), 'changed_paths': [self.path]}
        (directory / 'state.json').write_text(json.dumps({'stage': 'needs_review', 'draft_checkpoint': descriptor}))
        (directory / 'job.json').write_text(json.dumps({**review_assignment, 'attempt_id': parent}))
        self.git('checkout', '--', self.path)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed',attempt=?,candidate=? WHERE id=?",
                       (str(old), json.dumps({'retained': 'exact-luna-candidate'}), self.identity))
        execution.retry(self.db, 'packet-review', self.identity, 'Resume the retained review.', resume_draft=True)
        self.advance_main()
        seen, event = self.review_started()
        self.assertEqual((seen['job']['base_ref'], event['review_base'], seen['seeded']),
                         (self.assignment['base_ref'], self.assignment['base_ref'], False))

    def started(self, attempt):
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-started', {'job_id': self.identity, 'attempt': str(attempt)})

    def crashed(self, name):
        """A launch that died before its runner wrote any state of its own."""
        directory = (self.root / name).resolve()
        (directory / 'jobs' / self.identity).mkdir(parents=True)
        self.started(directory)
        with closing(staging.connect(self.db)) as db, db:
            db.execute('UPDATE packets SET attempt=? WHERE id=?', (str(directory), self.identity))
        return directory

    def test_a_launch_that_died_before_writing_state_keeps_the_earlier_draft(self):
        """The 2026-09-13 fleet fault killed editors in 1s and orphaned drafts."""
        self.seed()
        self.started(self.old)
        self.crashed('crashed-attempt')

        execution.retry(self.db, 'editor', self.identity, 'Resume past the failed start.',
                        resume_draft=True)
        with closing(staging.connect(self.db)) as db:
            note = json.loads(db.execute("SELECT payload FROM history WHERE kind='stage-retry' "
                                         "ORDER BY id DESC LIMIT 1").fetchone()[0])
        self.assertEqual(note['draft_checkpoint']['attempt_id'], self.identity)
        self.assertEqual(note['draft_checkpoint']['path'], str(self.checkpoint))

    def exhausted(self, name):
        """An attempt whose runner died mid-work: its state names only what it resumed."""
        directory = (self.root / name).resolve()
        jobs = directory / 'jobs' / self.identity
        jobs.mkdir(parents=True)
        (jobs / 'state.json').write_text(json.dumps(
            {'stage': 'editing', 'draft_continuation': {'changed_paths': [self.path]}}))
        (jobs / 'job.json').write_text(json.dumps({**self.assignment, 'attempt_id': name}))
        self.started(directory)
        with closing(staging.connect(self.db)) as db, db:
            db.execute('UPDATE packets SET attempt=? WHERE id=?', (str(directory), self.identity))
        return directory

    def test_an_attempt_that_retained_no_checkpoint_keeps_the_earlier_draft(self):
        """A full disk on 2026-09-14 left state.json naming only the resumed draft."""
        self.seed()
        self.started(self.old)
        self.exhausted('out-of-space-attempt')

        execution.retry(self.db, 'editor', self.identity,
                        'Resume past the attempt that retained nothing.', resume_draft=True)
        with closing(staging.connect(self.db)) as db:
            note = json.loads(db.execute("SELECT payload FROM history WHERE kind='stage-retry' "
                                         "ORDER BY id DESC LIMIT 1").fetchone()[0])
        self.assertEqual(note['draft_checkpoint']['attempt_id'], self.identity)
        self.assertEqual(note['draft_checkpoint']['path'], str(self.checkpoint))

    def test_a_crashed_attempt_without_any_retained_draft_still_refuses(self):
        self.seed()
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='editor-started'")
        (self.old / 'jobs' / self.identity / 'state.json').unlink()
        self.crashed('crashed-only')
        with self.assertRaisesRegex(ValueError, 'retained its own state'):
            execution.retry(self.db, 'editor', self.identity, 'Nothing to resume.', resume_draft=True)

    def test_a_newer_attempt_that_kept_state_is_never_skipped_when_it_fails(self):
        """A present state file that fails any check must raise, not fall back."""
        self.seed()
        self.started(self.old)
        newer = (self.root / 'newer-attempt').resolve()
        self.retain(newer, 'newer-parent')
        self.started(newer)
        with closing(staging.connect(self.db)) as db, db:
            db.execute('UPDATE packets SET attempt=? WHERE id=?', (str(newer), self.identity))
        state = newer / 'jobs' / self.identity / 'state.json'
        value = json.loads(state.read_text())
        value['draft_checkpoint']['sha256'] = hashlib.sha256(b'different').hexdigest()
        state.write_text(json.dumps(value))

        with self.assertRaisesRegex(ValueError, 'digest changed'):
            execution.retry(self.db, 'editor', self.identity, 'Must not silently fall back.',
                            resume_draft=True)

    def test_a_blocked_editor_parks_with_its_reason_instead_of_failing(self):
        self.seed()
        execution.retry(self.db, 'editor', self.identity, 'Resume after the disk guard.', resume_draft=True)
        def blocked(command, **kwargs):
            directory = Path(command[command.index('--state-dir') + 1]) / 'jobs' / self.identity
            directory.mkdir(parents=True)
            (directory / 'result.json').write_text(json.dumps(
                {'decision': 'needs_review', 'reason': '4.3 GiB free (4.5%); requires at least 16 GiB or 5%.'}))
        with patch.object(execution, 'bounded_run', side_effect=blocked):
            result = execution.run_packet(self.db, self.identity, self.root / 'blocked-attempt')
        self.assertEqual((result['status'], result['decision']), ('parked', 'needs_review'))
        self.assertEqual(self.row()['status'], 'parked')
        with closing(staging.connect(self.db)) as db:
            parked = json.loads(db.execute("SELECT payload FROM history WHERE kind='editor-parked' "
                                           "ORDER BY id DESC LIMIT 1").fetchone()[0])
        self.assertIn('needs_review: 4.3 GiB free', parked['error'])

    def test_needs_review_checkpoint_is_handed_to_opus_as_unverified_candidate(self):
        self.seed()
        execution.retry(self.db, 'editor', self.identity, 'Resume for escalation.', resume_draft=True)
        attempt = (self.root / 'escalated-attempt').resolve()

        def blocked(command, **_kwargs):
            attempt_id = command[command.index('--attempt-id') + 1]
            output = attempt / 'jobs' / self.identity
            output.mkdir(parents=True)
            checkpoint = json.loads(self.checkpoint.read_text())
            checkpoint['attempt_id'] = attempt_id
            checkpoint['binding'] = draft.job_binding(self.assignment)
            checkpoint['executor_provenance'] = {'test': 'current-luna'}
            path = output / 'draft-checkpoint.json'
            descriptor = {'verification': 'unverified', 'sha256': draft.write_json(path, checkpoint),
                'attempt_id': attempt_id, 'parent': checkpoint['parent'], 'path': str(path),
                'changed_paths': [self.path]}
            job = {**self.assignment, 'attempt_id': attempt_id,
                   'base_commit': self.base, 'allowed_paths': [self.path],
                   'executor_provenance': {'test': 'current-luna'},
                   'execution': lane_receipt('luna-edit')}
            (output / 'job.json').write_text(json.dumps(job))
            result = {'decision': 'needs_review', 'reason': 'The focused proof still fails.'}
            (output / 'result.json').write_text(json.dumps(result))
            (output / 'state.json').write_text(json.dumps(
                {'stage': 'needs_review', 'result': result, 'draft_checkpoint': descriptor}))

        with patch.object(execution, 'bounded_run', side_effect=blocked):
            result = execution.run_packet(self.db, self.identity, attempt)
        self.assertEqual((result['status'], self.row()['status']), ('candidate', 'candidate'))
        candidate = json.loads(self.row()['candidate'])
        self.assertEqual(candidate['execution']['profile'], 'luna-edit')
        self.assertEqual(candidate['changed_paths'], [self.path])
        with closing(staging.connect(self.db)) as db:
            event = json.loads(db.execute(
                "SELECT payload FROM history WHERE kind='editor-escalated-to-review'"
            ).fetchone()[0])
        self.assertEqual(event['draft']['reason'], 'The focused proof still fails.')

    def stopped_editor(self, attempt, stage, *, retained=True):
        """A runner that ended at `stage` with no result, as a ceiling or a crash leaves it."""
        def run(command, **_kwargs):
            attempt_id = command[command.index('--attempt-id') + 1]
            output = attempt / 'jobs' / self.identity
            output.mkdir(parents=True)
            checkpoint = json.loads(self.checkpoint.read_text())
            checkpoint.update(attempt_id=attempt_id, binding=draft.job_binding(self.assignment),
                              executor_provenance={'test': 'current-luna'})
            path = output / 'draft-checkpoint.json'
            descriptor = {'verification': 'unverified', 'sha256': draft.write_json(path, checkpoint),
                'attempt_id': attempt_id, 'parent': checkpoint['parent'], 'path': str(path),
                'changed_paths': [self.path]}
            job = {**self.assignment, 'attempt_id': attempt_id, 'base_commit': self.base,
                   'allowed_paths': [self.path], 'executor_provenance': {'test': 'current-luna'},
                   'execution': lane_receipt('luna-edit')}
            (output / 'job.json').write_text(json.dumps(job))
            (output / 'state.json').write_text(json.dumps(
                {'stage': stage, **({'draft_checkpoint': descriptor} if retained else {})}))
            raise subprocess.CalledProcessError(1, command)
        return run

    def test_an_editor_that_ran_out_of_time_hands_its_draft_to_opus_at_once(self):
        self.seed()
        execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
        attempt = (self.root / 'ceiling-attempt').resolve()
        with closing(staging.connect(self.db)) as db:
            parks = db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-parked'").fetchone()[0]
        with patch.object(execution, 'bounded_run', side_effect=self.stopped_editor(attempt, 'agent-timeout')):
            result = execution.run_packet(self.db, self.identity, attempt)
        self.assertEqual((result['status'], self.row()['status']), ('candidate', 'candidate'))
        with closing(staging.connect(self.db)) as db:
            event = json.loads(db.execute(
                "SELECT payload FROM history WHERE kind='editor-escalated-to-review'").fetchone()[0])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-parked'").fetchone()[0], parks)
        self.assertEqual(event['draft']['decision'], 'unfinished')
        self.assertIn('agent-timeout', event['draft']['reason'])

    def test_a_first_crash_or_an_attempt_without_edits_still_parks(self):
        for name, stage, retained in (('crash', 'agent-failed', True), ('empty', 'agent-timeout', False),
                                      ('interrupted', 'editing', True)):
            with self.subTest(name):
                self.setUp()
                self.seed()
                with closing(staging.connect(self.db)) as db, db:
                    db.execute("DELETE FROM history WHERE kind='editor-parked'")
                execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
                attempt = (self.root / f'{name}-attempt').resolve()
                with patch.object(execution, 'bounded_run', side_effect=self.stopped_editor(attempt, stage, retained=retained)):
                    with self.assertRaises(subprocess.CalledProcessError):
                        execution.run_packet(self.db, self.identity, attempt)
                self.assertEqual(self.row()['status'], 'parked')

    def test_a_second_failed_attempt_goes_to_opus_instead_of_a_third_editor(self):
        self.seed()
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-parked', {'job_id': self.identity, 'error': 'earlier stop'})
        execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
        attempt = (self.root / 'second-attempt').resolve()
        with patch.object(execution, 'bounded_run', side_effect=self.stopped_editor(attempt, 'agent-failed')):
            result = execution.run_packet(self.db, self.identity, attempt)
        self.assertEqual((result['status'], self.row()['status']), ('candidate', 'candidate'))

    def test_a_spent_channel_refuses_a_retry_before_it_burns_the_attempt(self):
        """A hold is a start gate, not a verdict on the work.

        Requeuing into a spent channel would consume an attempt, then die and
        strand a fleet reservation that no recovery can reclaim, because a
        capacity death proves no cleanup. The driver dispatch path already
        waits this way; retry has to agree with it.
        """
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (self.identity,))
        channel = credential_channel(resolve('opus-packet-review').backend)
        held = {'until': 10 ** 12, 'kind': 'usage-limit', 'channel': channel,
                'message': 'weekly'}
        capacity = patch.object(execution.backend, 'capacity_hold', return_value=held)
        capacity.start()
        self.addCleanup(capacity.stop)
        with self.assertRaisesRegex(ValueError, f'cannot start while {channel} capacity is held'):
            execution.retry(self.db, 'packet-review', self.identity, 'Would burn the attempt.')
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute(
                "SELECT COUNT(*) FROM history WHERE kind='stage-retry'").fetchone()[0], 0)

    def test_a_grant_does_not_make_a_spent_channel_spendable(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (self.identity,))
        execution.grant_attempts(self.db, 'packet-review', self.identity, 9, 'Operator grant.')
        held = {'until': 10 ** 12, 'kind': 'usage-limit',
                'channel': credential_channel(resolve('opus-packet-review').backend), 'message': 'weekly'}
        with patch.object(execution.backend, 'capacity_hold', return_value=held):
            with self.assertRaisesRegex(ValueError, 'capacity is held'):
                execution.retry(self.db, 'packet-review', self.identity, 'Grant must not bypass.')

    def test_an_unheld_channel_still_retries_normally(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (self.identity,))
        result = execution.retry(self.db, 'packet-review', self.identity, 'Channel is free.')
        self.assertEqual(result['status'], 'candidate')

    def test_budget_exhaustion_is_explicit_and_recoverable_by_a_recorded_grant(self):
        """An operator grant raises one stage's ceiling, and only ever raises it.

        Attempts that died on host capacity say nothing about the work, so the
        lane needs the same retained exception the repair supervisor already
        grants its own incidents, rather than a hand edit of the staging
        database.
        """
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (self.identity,))

        # Exhaust the ordinary budget without granting anything.
        for _ in range(execution.MAX_ATTEMPTS - 1):
            execution.retry(self.db, 'packet-review', self.identity, 'Capacity death, not the work.')
            with closing(staging.connect(self.db)) as db, db:
                db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (self.identity,))
        with self.assertRaisesRegex(ValueError, 'budget exhausted'):
            execution.retry(self.db, 'packet-review', self.identity, 'One more.')

        granted = execution.grant_attempts(
            self.db, 'packet-review', self.identity, execution.MAX_ATTEMPTS + 2,
            'Host capacity killed the previous attempt; the work was not at fault.')
        self.assertEqual(granted['limit'], execution.MAX_ATTEMPTS + 2)
        self.assertIsNone(granted['prior_limit'])

        # The recorded exception is what unblocks it, not a reset of history.
        result = execution.retry(self.db, 'packet-review', self.identity, 'Resume under the grant.')
        self.assertEqual(result['status'], 'candidate')
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(len([r for r in db.execute(
                "SELECT payload FROM history WHERE kind='stage-retry'")]), execution.MAX_ATTEMPTS)
            self.assertEqual(db.execute(
                "SELECT COUNT(*) FROM history WHERE kind=?",
                (execution.ALLOWANCE_KIND,)).fetchone()[0], 1)

    def test_a_grant_never_lowers_an_earlier_grant_or_the_default(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        execution.grant_attempts(self.db, 'packet-review', self.identity, 8, 'First grant.')
        again = execution.grant_attempts(self.db, 'packet-review', self.identity, 4, 'A lower request.')
        self.assertEqual(again['limit'], 8)
        self.assertEqual(again['prior_limit'], 8)

    def test_a_grant_requires_a_bounded_reason_and_a_real_packet(self):
        self.assignment = self.job()
        self.identity = self.assignment['job_id']
        staging.admit(self.db, self.assignment)
        for reason in ('', '   ', 'x' * 2001):
            with self.subTest(reason=reason[:12]), self.assertRaisesRegex(ValueError, 'bounded'):
                execution.grant_attempts(self.db, 'packet-review', self.identity, 5, reason)
        with self.assertRaisesRegex(ValueError, 'known stage'):
            execution.grant_attempts(self.db, 'nonsense', self.identity, 5, 'ok')
        with self.assertRaisesRegex(ValueError, 'from 1 through 100'):
            execution.grant_attempts(self.db, 'packet-review', self.identity, 0, 'ok')
        with self.assertRaisesRegex(ValueError, 'admitted packet'):
            execution.grant_attempts(self.db, 'packet-review', 'no-such-packet', 5, 'ok')

    def test_existing_parked_checkpoint_can_be_handed_to_opus_without_luna_retry(self):
        self.seed()
        output = self.old / 'jobs' / self.identity
        job = json.loads((output / 'job.json').read_text())
        job.update(base_commit=self.base, allowed_paths=[self.path],
                   executor_provenance={'test': 'retained-luna'},
                   execution=lane_receipt('luna-edit'))
        (output / 'job.json').write_text(json.dumps(job))
        result = {'decision': 'needs_review', 'reason': 'Battle Cry still faults.'}
        (output / 'result.json').write_text(json.dumps(result))
        value = execution.handoff_parked_draft(
            self.db, self.identity, self.root / 'operator-handoff')
        self.assertEqual((value['status'], self.row()['status']), ('candidate', 'candidate'))
        self.assertEqual(value['handoff']['draft']['attempt'], str(self.old))

    def test_needs_foundation_checkpoint_is_handed_to_opus_for_reassessment(self):
        self.seed()
        output = self.old / 'jobs' / self.identity
        job = json.loads((output / 'job.json').read_text())
        job.update(base_commit=self.base, allowed_paths=[self.path],
                   executor_provenance={'test': 'retained-luna'},
                   execution=lane_receipt('luna-edit'))
        (output / 'job.json').write_text(json.dumps(job))
        result = {'decision': 'needs_foundation',
                  'reason': 'A reusable engine primitive is required.'}
        (output / 'result.json').write_text(json.dumps(result))
        value = execution.handoff_parked_draft(
            self.db, self.identity, self.root / 'foundation-handoff')
        self.assertEqual((value['status'], self.row()['status']), ('candidate', 'candidate'))
        self.assertEqual(value['handoff']['draft']['decision'], 'needs_foundation')

    def test_a_completed_result_without_its_candidate_still_fails(self):
        self.seed()
        execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
        def completed(command, **kwargs):
            directory = Path(command[command.index('--state-dir') + 1]) / 'jobs' / self.identity
            directory.mkdir(parents=True)
            (directory / 'result.json').write_text(json.dumps({'decision': 'completed'}))
        with patch.object(execution, 'bounded_run', side_effect=completed):
            with self.assertRaises(FileNotFoundError):
                execution.run_packet(self.db, self.identity, self.root / 'broken-attempt')
        self.assertEqual(self.row()['status'], 'parked')

    def test_changed_checkpoint_rejects_retry_without_state_change(self):
        self.seed()
        self.checkpoint.write_bytes(self.checkpoint.read_bytes() + b' ')
        with self.assertRaisesRegex(ValueError, 'digest changed'):
            execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
        self.assertEqual(self.row()['status'], 'parked')
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='stage-retry'").fetchone()[0], 0)

    def test_changed_checkpoint_after_authorization_never_starts_model(self):
        self.seed()
        execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
        self.checkpoint.write_bytes(self.checkpoint.read_bytes() + b' ')
        with patch.object(execution, 'bounded_run') as model:
            with self.assertRaisesRegex(ValueError, 'digest changed'):
                execution.run_packet(self.db, self.identity, self.root / 'new-attempt')
        model.assert_not_called()
        self.assertEqual(self.row()['status'], 'queued')

    def test_changed_parent_or_assignment_cannot_rebind_checkpoint(self):
        self.seed()
        job_path = self.checkpoint.parent / 'job.json'
        job = json.loads(job_path.read_text())
        job['attempt_id'] = 'another-parent'
        job_path.write_text(json.dumps(job))
        with self.assertRaisesRegex(ValueError, 'parent attempt changed'):
            execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)
        job['attempt_id'] = self.identity
        job['contract_spec'] = 'Changed semantic assignment.'
        job_path.write_text(json.dumps(job))
        with self.assertRaisesRegex(ValueError, 'original assignment changed'):
            execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)

    def test_resume_is_edit_stage_only_and_has_bounded_authorization(self):
        self.seed()
        for kind, reason in [('validation', 'Resume.'), ('review', 'Resume.'),
                             ('editor', 'x' * 501), ('packet-review', 'x' * 501)]:
            with self.assertRaisesRegex(ValueError, 'editor or packet-review retry reason'):
                execution.retry(self.db, kind, self.identity, reason, resume_draft=True)

    def test_ungranted_checkpoint_is_rejected_even_with_matching_hash(self):
        self.seed()
        checkpoint = json.loads(self.checkpoint.read_text())
        checkpoint['files'][0]['path'] = 'ungranted.rs'
        data = draft.encode(checkpoint)
        self.checkpoint.write_bytes(data)
        state_path = self.checkpoint.parent / 'state.json'
        state = json.loads(state_path.read_text())
        state['draft_checkpoint']['sha256'] = hashlib.sha256(data).hexdigest()
        state_path.write_text(json.dumps(state))
        with self.assertRaisesRegex(ValueError, 'ungranted'):
            execution.retry(self.db, 'editor', self.identity, 'Resume.', resume_draft=True)


if __name__ == '__main__':
    unittest.main()
