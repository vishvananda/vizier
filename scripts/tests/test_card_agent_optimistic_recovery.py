from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import hashlib
import json
import subprocess
import sys
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_process as process
from card_agent_fixtures import OPTIMISTIC as fixtures
from card_agent_profiles import lane_receipt


class RecoveryTests(unittest.TestCase):
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job

    def setUp(self):
        fixtures.OptimisticTests.setUp(self)
        capacity = patch.object(execution.backend, 'capacity_hold', return_value=None)
        capacity.start()
        self.addCleanup(capacity.stop)

    def batch(self, status='awaiting-review'):
        receipt = {'commit': self.base, 'tree': 'tree', 'publishable': False,
                   'manifest': {'target': self.base, 'packets': []}}
        with closing(staging.connect(self.db)) as db, db:
            db.execute('INSERT INTO batches VALUES(?,?,?,?,?)',
                       ('batch', '{}', status, str(self.repo), json.dumps(receipt)))
        return receipt

    def status(self):
        with closing(staging.connect(self.db)) as db:
            return db.execute('SELECT status FROM batches').fetchone()[0]

    def history(self, kind):
        with closing(staging.connect(self.db)) as db:
            return [json.loads(r[0]) for r in db.execute(
                'SELECT payload FROM history WHERE kind=? ORDER BY id', (kind,))]

    def test_only_one_independent_review_can_start(self):
        self.batch()
        started, release = threading.Event(), threading.Event()
        def run(*args):
            started.set()
            if not release.wait(5):
                raise TimeoutError('test reviewer was not released')
            return {'result': 'retained'}
        with patch.object(execution, 'review_job', return_value={}), \
                patch.object(execution, 'module', return_value=SimpleNamespace(run=run)), \
                patch.object(execution.review, 'gate'), ThreadPoolExecutor(2) as pool:
            first = pool.submit(execution.independent_review, self.db, 'batch', self.root/'one')
            try:
                self.assertTrue(started.wait(5))
                with self.assertRaisesRegex(ValueError, 'already be started'):
                    execution.independent_review(self.db, 'batch', self.root/'two')
            finally:
                release.set()
            result = first.result(timeout=5)
        self.assertEqual(self.status(), 'validated-handoff')
        self.assertFalse(result['publishable'])
        self.assertEqual(len(self.history('independent-review-started')), 1)

    def test_validation_setup_failures_are_recoverable_and_retain_receipt(self):
        original = self.batch('review-required')
        with patch.object(execution.tempfile, 'mkdtemp', side_effect=OSError('disk full')):
            with self.assertRaisesRegex(OSError, 'disk full'):
                execution.validate(self.db, 'batch')
        self.assertEqual(self.status(), 'validation-failed')
        failure = self.history('combined-validation-failed')[0]
        self.assertIsNone(failure['evidence'])
        self.assertEqual(failure['receipt'], original)
        execution.retry(self.db, 'validation', 'batch', 'Disk space restored')
        with patch.object(execution.staging, 'git', side_effect=OSError('worktree failed')):
            with self.assertRaisesRegex(OSError, 'worktree failed'):
                execution.validate(self.db, 'batch')
        self.assertEqual(self.status(), 'validation-failed')
        self.assertEqual(len(self.history('combined-validation-failed')), 2)
        self.assertEqual(json.loads(self.history('stage-retry')[0]['previous']['receipt']), original)

    def test_review_setup_failure_retries_are_bounded(self):
        self.batch()
        with patch.object(execution, 'review_job', side_effect=OSError('unavailable')):
            for attempt in range(execution.MAX_ATTEMPTS):
                with self.assertRaisesRegex(OSError, 'unavailable'):
                    execution.independent_review(self.db, 'batch', self.root/str(attempt))
                self.assertEqual(self.status(), 'review-failed')
                if attempt < execution.MAX_ATTEMPTS - 1:
                    execution.retry(self.db, 'review', 'batch', 'Dependency restored')
        with self.assertRaisesRegex(ValueError, 'budget exhausted'):
            execution.retry(self.db, 'review', 'batch', 'One more')
        self.assertEqual(len(self.history('independent-review-failed')), 3)

    def test_semantic_rejection_cannot_be_retried(self):
        self.batch()
        result = {'result': {'decision': 'reject'}}
        with patch.object(execution, 'review_job', return_value={}), \
                patch.object(execution, 'module', return_value=SimpleNamespace(run=lambda *a: result)), \
                patch.object(execution.review, 'gate', side_effect=ValueError('did not approve')):
            with self.assertRaisesRegex(ValueError, 'did not approve'):
                execution.independent_review(self.db, 'batch', self.root/'rejected')
        self.assertEqual(self.status(), 'review-rejected')
        self.assertEqual(self.history('independent-review-failed')[0]['result'], result)
        with self.assertRaisesRegex(ValueError, 'semantic rejection'):
            execution.retry(self.db, 'review', 'batch', 'Try again')

    def test_editor_retry_keeps_previous_artifacts(self):
        job = self.job()
        staging.admit(self.db, job)
        with patch.object(execution, 'bounded_run', side_effect=RuntimeError('runner failed')):
            for index in range(2):
                with self.assertRaisesRegex(RuntimeError, 'runner failed'):
                    execution.run_packet(self.db, job['job_id'], self.root/f'attempt-{index}')
                if index == 0:
                    execution.retry(self.db, 'editor', job['job_id'], 'Runner repaired')
        self.assertTrue((self.root/'attempt-0/assignment.json').exists())
        self.assertTrue((self.root/'attempt-1/assignment.json').exists())
        self.assertEqual((self.root/'attempt-1/retry-guidance.txt').read_text(), 'Runner repaired')
        prior = self.history('stage-retry')[0]['previous']
        self.assertEqual(prior['attempt'], str((self.root/'attempt-0').resolve()))
        self.assertEqual(len(self.history('editor-parked')), 2)

    def test_packet_review_operational_failure_requeues_the_same_candidate(self):
        job = self.job()
        staging.admit(self.db, job)
        candidate = {'retained': 'exact-luna-candidate'}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed',candidate=? WHERE id=?",
                       (json.dumps(candidate), job['job_id']))
        result = execution.retry(self.db, 'packet-review', job['job_id'],
                                 'Opus transport is available again')
        self.assertEqual(result['status'], 'candidate')
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?',
                             (job['job_id'],)).fetchone()
        self.assertEqual(row['status'], 'candidate')
        self.assertEqual(json.loads(row['candidate']), candidate)
        self.assertEqual(self.history('stage-retry')[-1]['stage'], 'packet-review')

    def test_packet_review_runs_opus_on_the_retained_luna_diff(self):
        job = self.job()
        staging.admit(self.db, job)
        self.git('checkout', '--detach', self.base)
        (self.repo/self.path).write_text('luna implementation\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'Luna candidate')
        commit = self.git('rev-parse', 'HEAD')
        bundle = self.root/'luna.bundle'
        self.git('bundle', 'create', str(bundle), 'HEAD', '^'+self.base)
        implementation = {'contract':'card-edit-candidate-v1','schema_version':1,
            'job_id':job['job_id'],'base_commit':self.base,'commit':commit,
            'tree':self.git('rev-parse','HEAD^{tree}'),'bundle':str(bundle),
            'bundle_sha256':hashlib.sha256(bundle.read_bytes()).hexdigest(),
            'changed_paths':[self.path],'claims':job['claims'],'verification':'unverified',
            'executor_provenance':{},'execution':lane_receipt('luna-edit')}
        staging.candidate(self.db, job['job_id'], implementation)

        def finish(command, **_kwargs):
            self.assertIn('--seed-candidate', command)
            output = self.root/'opus-attempt'/'jobs'/job['job_id']
            output.mkdir(parents=True)
            reviewed = {**implementation, 'execution':lane_receipt('opus-packet-review')}
            (output/'candidate.json').write_text(json.dumps(reviewed))
            (output/'result.json').write_text(json.dumps({'decision':'completed'}))

        with patch.object(execution, 'bounded_run', side_effect=finish):
            result = execution.run_packet_review(
                self.db, job['job_id'], self.root/'opus-attempt')
        self.assertEqual(result['status'], 'reviewed')
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?',
                             (job['job_id'],)).fetchone()
        self.assertEqual(row['status'], 'reviewed')
        self.assertEqual(json.loads(row['candidate'])['execution']['profile'],
                         'opus-packet-review')

    def test_operator_guidance_is_bounded_and_preserves_assignment_authority(self):
        runner = execution.module('card-agent-runner')
        prompt, notes = self.root/'prompt.txt', self.root/'notes.txt'
        prompt.write_text('Original assignment\n')
        notes.write_text('Use the existing typed predicate from the named example.')
        runner.append_guidance(prompt, notes)
        self.assertTrue(prompt.read_text().startswith('Original assignment\n'))
        self.assertIn('does not expand the exact assignment', prompt.read_text())
        self.assertIn(notes.read_text(), prompt.read_text())
        notes.write_text('x' * 4097)
        with self.assertRaisesRegex(ValueError, 'bounded'):
            runner.append_guidance(prompt, notes)

    def test_editor_assignment_write_failure_does_not_leave_running(self):
        job = self.job()
        staging.admit(self.db, job)
        with patch('pathlib.Path.write_text', side_effect=OSError('disk full')):
            with self.assertRaisesRegex(OSError, 'disk full'):
                execution.run_packet(self.db, job['job_id'], self.root/'attempt')
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets').fetchone()[0], 'parked')
        execution.retry(self.db, 'editor', job['job_id'], 'Disk space restored')

    def test_editor_timeout_stops_owned_descendants_and_parks(self):
        job = self.job()
        staging.admit(self.db, job)
        pid_file = self.root/'child.pid'
        child_code = 'import signal,time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(60)'
        runner_code = ('import subprocess,sys,time; from pathlib import Path; '
                       f'p=subprocess.Popen([sys.executable,"-c",{child_code!r}]); '
                       f'Path({str(pid_file)!r}).write_text(str(p.pid)); time.sleep(60)')
        def run(command, **kwargs):
            kwargs['timeout'] = 1
            return process.bounded_run([sys.executable, '-c', runner_code], **kwargs)
        with patch.object(execution, 'bounded_run', side_effect=run):
            with self.assertRaises(process.OperationalFailure) as caught:
                execution.run_packet(self.db, job['job_id'], self.root/'timed-out')
        self.assertEqual(caught.exception.kind, 'timeout')
        pid = pid_file.read_text()
        listing = subprocess.run(['ps', '-p', pid, '-o', 'stat='], capture_output=True, text=True)
        self.assertTrue(not listing.stdout.strip() or listing.stdout.strip().startswith('Z'))
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets').fetchone()[0], 'parked')

    def test_validation_requires_complete_gate_for_exact_commit(self):
        self.batch('review-required')
        gate_path = self.root/'gate.json'
        def git(root, *args):
            return '' if args[0] in {'worktree', 'status'} else self.base
        with patch.object(execution.staging, 'git', side_effect=git), \
                patch('card_agent_snapshots.materialize'), \
                patch.object(execution, 'normalize_publication'), \
                patch.object(execution, 'validation_commands', return_value=[['gate']]), \
                patch.object(execution, 'bounded_run'), \
                patch.object(execution.reports, 'gate_report', return_value={'path': str(gate_path)}), \
                patch.object(execution.baseline, 'gate_proof') as proof:
            proof.side_effect = ValueError('incomplete gate')
            with self.assertRaisesRegex(ValueError, 'incomplete gate'):
                execution.validate(self.db, 'batch')
            self.assertEqual(self.status(), 'validation-failed')
            execution.retry(self.db, 'validation', 'batch', 'Gate repaired')
            proof.side_effect = None
            proof.return_value = {'tested_commit': 'older'}
            with self.assertRaisesRegex(ValueError, 'exact consolidated commit'):
                execution.validate(self.db, 'batch')
            self.assertEqual(self.status(), 'validation-failed')
            execution.retry(self.db, 'validation', 'batch', 'Gate rerun on proposal')
            proof.return_value = {'tested_commit': self.base}
            receipt = execution.validate(self.db, 'batch')
        self.assertEqual(self.status(), 'validated-handoff')
        self.assertEqual(receipt['validation']['gate_proof']['tested_commit'], self.base)
        self.assertEqual(proof.call_args.args[1:], (self.base, gate_path))
        self.assertEqual(proof.call_args.kwargs, {'base': self.base})


if __name__ == '__main__':
    unittest.main()
