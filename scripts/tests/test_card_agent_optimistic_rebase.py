"""A reviewed packet the cutover triage refuses is superseded on the new base, seeded with its rebased candidate."""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_rebase as rebase
from card_agent_fixtures import OPTIMISTIC as fixtures

SCRIPTS = Path(__file__).resolve().parents[1]
VERDICT = {'candidate': 'c' * 40, 'classification': 'conflict', 'detail': 'compiler.rs conflicts'}


class RebaseReviewedTests(unittest.TestCase):
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job
    candidate = fixtures.OptimisticTests.candidate

    def setUp(self):
        fixtures.OptimisticTests.setUp(self)
        hold = patch.object(execution.backend, 'capacity_hold', return_value=None)
        hold.start()
        self.addCleanup(hold.stop)
        self.assignment = self.job()
        staging.admit(self.db, self.assignment)
        self.reviewed = self.candidate(self.assignment, 'reviewed edit\n')

    def advance(self, text, other=None):
        """Main moves on: the new base rewrites the packet's file (a conflict) or only another file (none)."""
        self.git('checkout', '--detach', self.base)
        if text is not None:
            (self.repo / self.path).write_text(text)
        if other is not None:
            (self.repo / 'README.md').write_text(other)
        self.git('add', '-A')
        self.git('commit', '-qm', 'main moved')
        new = self.git('rev-parse', 'HEAD')
        staging.advance_base(self.db, new)
        return new

    def rebase(self, base, **overrides):
        return rebase.rebase_reviewed(self.db, self.assignment['job_id'], base, 'PlayerView cutover triage', **{
            'verdict': VERDICT, 'directory': self.root / 'rebase', **overrides})

    def status(self, identity):
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,job,candidate FROM packets WHERE id=?', (identity,)).fetchone()
            reserved = {r[0] for r in db.execute('SELECT key FROM reservations WHERE packet=?', (identity,))}
        return row, reserved

    def test_the_successor_waits_on_the_new_base_with_its_rebased_candidate_as_seed(self):
        new = self.advance('main rewrote this line\n')
        result = self.rebase(new)
        successor = self.assignment['job_id'] + rebase.SUFFIX
        self.assertEqual((result['predecessor'], result['successor']), (self.assignment['job_id'], successor))
        seed = result['rebase']
        self.assertEqual((seed['base'], seed['review_base'], seed['predecessor_commit'], seed['conflicts']),
                         (new, self.base, self.reviewed['commit'], [self.path]))
        self.assertTrue(Path(seed['patch']).is_file() and Path(seed['bundle']).is_file())
        self.assertEqual(seed['verdict'], VERDICT)
        # The seed commit carries the conflict markers for the editor to resolve.
        self.git('fetch', '-q', seed['bundle'], seed['seed_commit'])
        seeded = self.git('show', f"{seed['seed_commit']}:{self.path}")
        self.assertIn('<<<<<<<', seeded)
        self.assertIn('reviewed edit', seeded)
        old, old_reserved = self.status(self.assignment['job_id'])
        row, reserved = self.status(successor)
        self.assertEqual((old['status'], old_reserved, row['status'], row['candidate']), ('released', set(), 'queued', None))
        job = json.loads(row['job'])
        self.assertEqual((job['base_ref'], job['claims'], job['path_grant'], job['cards']),
                         (new, self.assignment['claims'], self.assignment['path_grant'], self.assignment['cards']))
        self.assertIn('Rebased continuation', job['contract_spec'])
        self.assertEqual(reserved, {'oracle:' + c['oracle_id'] for c in self.assignment['cards']})
        self.assertIsNotNone(json.loads(old['candidate']))   # the predecessor's evidence stays
        with closing(staging.connect(self.db)) as db:
            event = json.loads(db.execute("SELECT payload FROM history WHERE kind='packet-superseded'").fetchone()[0])
            self.assertEqual((event['rebase']['seed_commit'], event['candidate_digest']),
                             (seed['seed_commit'], staging.digest(json.loads(old['candidate']))))
            self.assertEqual(rebase.seed_for(db, successor), event['rebase'])
            self.assertIsNone(rebase.seed_for(db, self.assignment['job_id']))

    def test_the_successors_editor_starts_from_the_seed_with_guidance(self):
        new = self.advance('main rewrote this line\n')
        self.rebase(new)
        successor = self.assignment['job_id'] + rebase.SUFFIX
        directory = self.root / 'attempt'
        directory.mkdir()
        started = execution.start_editor(self.db, successor, directory)
        self.assertEqual(started['status'], 'started')
        self.assertIn(self.path, started['guidance'])
        self.assertIn('git apply --3way --index ../../' + rebase.PATCH, started['guidance'])
        self.assertLessEqual(len(started['guidance'].encode()), 4096)
        self.assertEqual(started['seed_patch'], Path(self.root / 'rebase' / rebase.PATCH).read_bytes())
        arguments = execution.editor_inputs(directory, started['job'], started['guidance'], started['envelope'],
                                            seed_patch=started['seed_patch'])
        self.assertEqual(arguments, ['--guidance-file', str(directory / 'retry-guidance.txt')])
        self.assertEqual((directory / rebase.PATCH).read_bytes(), started['seed_patch'])
        # Applied onto the new base, the seed reproduces the conflict the editor is told about.
        worktree = self.root / 'worktree'
        self.git('worktree', 'add', '-q', '--detach', str(worktree), new)
        applied = subprocess.run(['git', 'apply', '--3way', '--index', str(directory / rebase.PATCH)], cwd=worktree,
                                 capture_output=True, text=True)
        self.assertNotEqual(applied.returncode, 0)
        self.assertIn('<<<<<<<', (worktree / self.path).read_text())

    def test_a_clean_rebase_records_no_conflicts(self):
        new = self.advance(None, other='docs moved\n')
        seed = self.rebase(new)['rebase']
        self.assertEqual(seed['conflicts'], [])
        self.assertIn('Nothing conflicted', rebase.guidance_text(seed))

    def test_it_refuses_the_wrong_base_other_statuses_and_a_bad_verdict(self):
        new = self.advance('main rewrote this line\n')
        with self.assertRaisesRegex(ValueError, 'staging base'):
            self.rebase(self.base)
        with self.assertRaisesRegex(ValueError, 'triage verdict'):
            self.rebase(new, verdict={'candidate': 'x'})
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='candidate' WHERE id=?", (self.assignment['job_id'],))
        with self.assertRaisesRegex(ValueError, 'only a reviewed packet'):
            self.rebase(new)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewed' WHERE id=?", (self.assignment['job_id'],))
            db.execute("INSERT INTO batches VALUES('b1',?,'frozen','/nonexistent',NULL)",
                       (json.dumps({'packets': [{'job': self.assignment}]}),))
        with self.assertRaisesRegex(ValueError, 'integration batch'):
            self.rebase(new, directory=self.root / 'rebase-2')
        row, reserved = self.status(self.assignment['job_id'])
        self.assertEqual(row['status'], 'reviewed')   # nothing moved on any refusal
        self.assertFalse((self.root / 'rebase-2').exists())

    def test_a_corrected_lineage_may_still_be_rebased_once(self):
        """The madness successors of 2026-10-03 were supersedes already; the lineage's one correction must not
        forbid moving them to the new base, and a rebased lineage is not rebased again."""
        import copy
        new = self.advance('main rewrote this line\n')
        # Treat the reviewed packet's own supersession record as the lineage's correction.
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'packet-superseded', {'predecessor': 'corpus-ev-origin', 'successor': self.assignment['job_id'],
                                                     'reason': 'assignment correction', 'job': self.assignment})
        result = self.rebase(new)
        successor = result['successor']
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewed',candidate=? WHERE id=?",
                       (json.dumps({'commit': self.reviewed['commit'], 'base_commit': new, 'bundle': self.reviewed['bundle']}), successor))
        with self.assertRaisesRegex(ValueError, 'rebased once'):
            rebase.rebase_reviewed(self.db, successor, new, 'again', verdict=VERDICT, directory=self.root / 'rebase-2')

    def test_the_command_line_rebases_a_reviewed_packet(self):
        new = self.advance('main rewrote this line\n')
        verdict = self.root / 'verdict.json'
        verdict.write_text(json.dumps(VERDICT))
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.db),
             'rebase-reviewed', self.assignment['job_id'], '--base', new, '--reason', 'PlayerView cutover triage',
             '--verdict', str(verdict), '--directory', str(self.root / 'rebase')],
            check=True, capture_output=True, text=True).stdout
        value = json.loads(output)
        self.assertEqual((value['successor'], value['rebase']['conflicts']),
                         (self.assignment['job_id'] + rebase.SUFFIX, [self.path]))


class RebaseDroppedTests(unittest.TestCase):
    """A packet an integrator dropped is superseded on the staging base from its dropped candidate, and its
    editor is told why the integrator could not land it."""
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job
    candidate = fixtures.OptimisticTests.candidate
    advance = RebaseReviewedTests.advance
    status = RebaseReviewedTests.status
    REASON = 'Its paid special action has no recipient continuation; it needs a recipient foundation.'

    def setUp(self):
        RebaseReviewedTests.setUp(self)
        self.identity = self.assignment['job_id']

    def drop(self, reason=REASON):
        """Park the packet as card_agent_integrator_drop does: candidate cleared, kept in the drop row."""
        with closing(staging.connect(self.db)) as db, db:
            candidate = json.loads(db.execute('SELECT candidate FROM packets WHERE id=?', (self.identity,)).fetchone()[0])
            db.execute("UPDATE packets SET status='parked',candidate=NULL WHERE id=?", (self.identity,))
            staging.record(db, 'packet-dropped', {
                'job_id': self.identity, 'batch': 'b' * 24, 'successor': 'd' * 24, 'round': 1, 'reason': reason,
                'job_digest': staging.digest(self.assignment), 'candidate_digest': staging.digest(candidate),
                'candidate': candidate})
        return candidate

    def rebase(self, base, directory='rebase'):
        return rebase.rebase_dropped(self.db, self.identity, base, 'integrator dropped it for foundation work',
                                     directory=self.root / directory)

    def test_the_successor_starts_from_the_dropped_candidate_and_is_told_the_drop_reason(self):
        dropped = self.drop()
        new = self.advance('main rewrote this line\n')
        result = self.rebase(new)
        successor = self.identity + rebase.SUFFIX
        seed = result['rebase']
        self.assertEqual((seed['base'], seed['predecessor_commit'], seed['conflicts']),
                         (new, self.reviewed['commit'], [self.path]))
        self.assertEqual((seed['dropped']['batch'], seed['dropped']['reason']), ('b' * 24, self.REASON))
        old, old_reserved = self.status(self.identity)
        row, reserved = self.status(successor)
        self.assertEqual((old['status'], old_reserved, row['status']), ('released', set(), 'queued'))
        self.assertEqual(reserved, {'oracle:' + c['oracle_id'] for c in self.assignment['cards']})
        self.assertEqual(json.loads(row['job'])['base_ref'], new)
        with closing(staging.connect(self.db)) as db:
            event = json.loads(db.execute("SELECT payload FROM history WHERE kind='packet-superseded'").fetchone()[0])
            self.assertEqual(event['candidate_digest'], staging.digest(dropped))
        directory = self.root / 'attempt'
        directory.mkdir()
        started = execution.start_editor(self.db, successor, directory)
        self.assertIn('git apply --3way --index ../../' + rebase.PATCH, started['guidance'])
        self.assertIn(self.REASON, started['guidance'])
        self.assertIn('Build that support at its shared owner', started['guidance'])

    def test_a_long_drop_reason_is_shortened_and_the_instructions_kept(self):
        self.drop('x' * 6000)
        new = self.advance('main rewrote this line\n')
        guidance = rebase.guidance_text(self.rebase(new)['rebase'])
        self.assertLessEqual(len(guidance), rebase.MAX_GUIDANCE_CHARS)
        self.assertIn('git apply --3way', guidance)
        self.assertTrue(guidance.endswith('before you finish.'))

    def test_only_a_dropped_packet_that_has_not_started_since_is_rebased(self):
        new = self.advance('main rewrote this line\n')
        with self.assertRaisesRegex(ValueError, 'only a parked packet'):
            self.rebase(new)   # still reviewed: rebase-reviewed is its command
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked',candidate=NULL WHERE id=?", (self.identity,))
        with self.assertRaisesRegex(ValueError, 'not dropped by an integrator'):
            self.rebase(new)   # parked by its editor, not dropped
        self.assertFalse((self.root / 'rebase').exists())

    def test_a_retry_after_the_drop_or_a_changed_candidate_is_refused(self):
        self.drop()
        new = self.advance('main rewrote this line\n')
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'stage-retry', {'stage': 'editor', 'identity': self.identity, 'attempt_number': 2})
        with self.assertRaisesRegex(ValueError, 'started since its drop'):
            self.rebase(new)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='stage-retry'")
            payload = json.loads(db.execute("SELECT payload FROM history WHERE kind='packet-dropped'").fetchone()[0])
            payload['candidate']['commit'] = 'e' * 40
            db.execute("UPDATE history SET payload=? WHERE kind='packet-dropped'", (json.dumps(payload),))
        with self.assertRaisesRegex(ValueError, 'recorded digest'):
            self.rebase(new)
        row, _ = self.status(self.identity)
        self.assertEqual(row['status'], 'parked')

    def test_the_command_line_rebases_a_dropped_packet(self):
        self.drop()
        new = self.advance('main rewrote this line\n')
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.db),
             'rebase-dropped', self.identity, '--base', new, '--reason', 'integrator dropped it',
             '--directory', str(self.root / 'rebase')],
            check=True, capture_output=True, text=True).stdout
        value = json.loads(output)
        self.assertEqual((value['successor'], value['rebase']['dropped']['reason']),
                         (self.identity + rebase.SUFFIX, self.REASON))


if __name__ == '__main__':
    unittest.main()
