"""Stage 3 of the discovery fix lane: a published fix is replayed on a base that contains it and settled."""

from contextlib import closing
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_discovery_intake as intake
import card_agent_discovery_sweep as sweep

BASE, FIXED = 'a' * 40, 'c' * 40
FIX = 'discovery-fix-83cdf6dd3446-aaaaaaaaa'


class IntakeResolutionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'intake'
        self.issues = {}
        self.add('one', 'root', 'InvalidObservation', 3)
        self.add('two', 'root', 'InvalidObservation', 2)     # same class, not in the fix's manifest
        self.add('other', 'payment', 'InvalidAction', 1)     # another class
        self.manifest = intake.reserve_issues(self.root, BASE, FIX, [self.issues['one']], 8)

    def add(self, name, stage, error, count):
        family = {'stage': stage, 'error_kind': error, 'subject': None, 'source_card': name}
        issue = intake.digest(family)
        self.issues[name] = issue
        with closing(intake.database(self.root)) as db, db:
            db.execute("INSERT INTO issues VALUES (?, ?, 'pending', NULL)", (issue, json.dumps(family, sort_keys=True)))
            for index in range(count):
                case_id = intake.digest([name, index])
                descriptor = {'case_id': case_id, 'case': f'/c/{case_id}', 'source_commit': BASE, 'pack': '/p',
                              'replayable': True, 'budget': False, 'artifacts': {}}
                db.execute('INSERT INTO occurrences VALUES (?, ?, ?, NULL)', (case_id, issue, json.dumps(descriptor)))

    def frozen(self):
        return [case['case_id'] for issue in self.manifest['issues'] for case in issue['cases']]

    def status(self, name):
        with closing(intake.database(self.root)) as db:
            return db.execute('SELECT status FROM issues WHERE id=?', (self.issues[name],)).fetchone()[0]

    def test_the_plan_lists_only_published_fixes_with_samples_of_their_class(self):
        self.assertEqual(intake.resolution_plan(self.root, {}), [])
        plan = intake.resolution_plan(self.root, {FIX: FIXED})
        self.assertEqual((len(plan), plan[0]['batch_id'], plan[0]['published']), (1, FIX, FIXED))
        sampled = {case['case_id'] for case in plan[0]['samples']}
        self.assertEqual(sampled, {intake.digest(['two', 0]), intake.digest(['two', 1])})   # never the other class

    def test_the_staging_host_names_fixes_a_batch_published_or_an_operator_landed(self):
        import importlib.util
        import sqlite3
        spec = importlib.util.spec_from_file_location(
            'player_view_discovery', Path(__file__).resolve().parents[1] / 'player-view-discovery.py')
        script = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(script)
        landed, refused = 'discovery-fix-0123456789ab-aaaaaaaaa', 'discovery-fix-ba9876543210-aaaaaaaaa'
        database = self.root.parent / 'staging.sqlite'
        with closing(sqlite3.connect(database)) as db, db:
            db.execute('CREATE TABLE history(id INTEGER PRIMARY KEY, at REAL, kind TEXT, payload TEXT)')
            db.executemany('INSERT INTO history(at, kind, payload) VALUES (0, ?, ?)', [
                (kind, json.dumps(value)) for kind, value in (
                    ('batch-settled', {'packets': [FIX, 'corpus-cap-x'], 'next_base': FIXED}),
                    ('packet-released-landed', {'job_id': landed, 'landed': {'commit': BASE}}),
                    ('packet-released-reviewed', {'job_id': refused}))])
        self.assertEqual(script.published_fixes(database), {FIX: FIXED, landed: BASE})

    def test_a_fix_whose_frozen_cases_pass_resolves_and_closes_sampled_families(self):
        samples = [{'case_id': intake.digest(['two', n]), 'passed': True} for n in range(2)]
        reply = intake.settle(self.root, FIX, FIXED, [{'case_id': c, 'passed': True} for c in self.frozen()], samples)
        self.assertEqual((reply['status'], reply['passed'], reply['samples_resolved']), ('resolved', 3, [self.issues['two']]))
        self.assertEqual((self.status('one'), self.status('two'), self.status('other')), ('resolved', 'resolved', 'pending'))
        with self.assertRaisesRegex(ValueError, 'reserved fix batch'):
            intake.settle(self.root, FIX, FIXED, [])

    def test_a_fix_that_still_fails_returns_its_families_with_the_replay_kept(self):
        results = [{'case_id': c, 'passed': i > 0, 'error': 'InvalidObservation'} for i, c in enumerate(self.frozen())]
        reply = intake.settle(self.root, FIX, FIXED, results)
        self.assertEqual((reply['status'], reply['passed']), ('returned', 2))
        self.assertEqual(self.status('one'), 'pending')
        with closing(intake.database(self.root)) as db:
            row = db.execute('SELECT status, source_commit, result FROM replays').fetchone()
            batch = db.execute('SELECT status FROM batches WHERE id=?', (FIX,)).fetchone()[0]
        self.assertEqual((row['status'], row['source_commit'], batch), ('returned', FIXED, 'returned'))
        self.assertEqual(json.loads(row['result'])['results'][0]['error'], 'InvalidObservation')

    def stale(self):
        return [{'case_id': c, 'passed': False, 'status': 'stale'} for c in self.frozen()]

    def batch(self):
        with closing(intake.database(self.root)) as db:
            return db.execute('SELECT status FROM batches WHERE id=?', (FIX,)).fetchone()[0]

    def test_a_replay_that_proves_nothing_waits_for_a_clean_sweep(self):
        """On 2026-10-06 the first published fix replayed four stale checkpoints and was returned, though its
        class had stopped failing: 0 of 32 games on the fixed base, 28 of 32 before."""
        reply = intake.settle(self.root, FIX, FIXED, self.stale())
        self.assertEqual((reply['status'], self.batch(), self.status('one')), ('awaiting-sweep', 'awaiting-sweep', 'reserved'))
        self.assertEqual(intake.awaiting(self.root), [{'batch_id': FIX, 'replayed_at': FIXED}])
        self.assertEqual(intake.resolution_plan(self.root, {FIX: FIXED}), [])   # it is not replayed again
        # A short clean sweep is not enough; a whole one resolves every occurrence of the fix's families.
        short = intake.settle_sweep(self.root, FIXED, intake.MIN_CLEAN_GAMES - 1, [], [FIX])
        self.assertEqual((short, self.batch()), ([{'batch_id': FIX, 'status': 'awaiting-sweep'}], 'awaiting-sweep'))
        clean = intake.settle_sweep(self.root, FIXED, intake.MIN_CLEAN_GAMES, [self.issues['other']], [FIX])
        self.assertEqual(clean, [{'batch_id': FIX, 'status': 'resolved'}])
        self.assertEqual((self.batch(), self.status('one'), self.status('two')), ('resolved', 'resolved', 'pending'))
        with closing(intake.database(self.root)) as db:
            left = db.execute('SELECT COUNT(*) FROM occurrences WHERE issue=? AND resolved_by IS NULL',
                              (self.issues['one'],)).fetchone()[0]
        self.assertEqual((left, intake.settle_sweep(self.root, FIXED, 64, [], [FIX])), (0, []))

    def test_a_sweep_that_reproduces_the_class_returns_the_waiting_fix(self):
        intake.settle(self.root, FIX, FIXED, self.stale())
        # Another family of the same cause class reproduced on the fixed base: the class is not fixed.
        reply = intake.settle_sweep(self.root, FIXED, intake.MIN_CLEAN_GAMES, [self.issues['two']], [FIX])
        self.assertEqual((reply, self.batch(), self.status('one')), ([{'batch_id': FIX, 'status': 'returned'}], 'returned', 'pending'))
        self.assertEqual(intake.awaiting(self.root), [])   # a real failure is not reopened

    def test_a_fix_packets_replay_verdict_judges_stale_checkpoints_as_settlement_does(self):
        """discovery-fix-03c1bd8c1463 (2026-10-07) passed 2 of 4 occurrences; the other two checkpoints no longer
        loaded (UnsupportedVersion). Its contract demanded every occurrence pass, so the editor restarted seeded games
        and the reviewer, rightly refusing that, could not finish. Stale is inconclusive, never a failure or a pass."""
        passed = {'passed': True, 'status': 'passed'}
        stale = {'passed': False, 'status': 'stale', 'error': 'UnsupportedVersion'}
        failed = {'passed': False, 'status': 'failure', 'error': 'InvalidAction'}
        self.assertEqual(intake.replay_verdict([passed, passed]), 'passed')
        self.assertEqual(intake.replay_verdict([passed, stale, passed, stale]), 'inconclusive')
        self.assertEqual(intake.replay_verdict([stale, stale]), 'inconclusive')
        self.assertEqual(intake.replay_verdict([passed, stale, failed]), 'failed')
        self.assertEqual(intake.replay_verdict([]), 'failed')

    def test_a_mixed_replay_with_a_real_failure_is_still_returned(self):
        results = self.stale()
        results[0] = {**results[0], 'status': 'failure', 'error': 'InvalidObservation'}
        self.assertEqual(intake.settle(self.root, FIX, FIXED, results)['status'], 'returned')
        self.assertEqual(intake.awaiting(self.root), [])

    def test_a_fix_returned_on_stale_replays_before_this_rule_is_reopened(self):
        with closing(intake.database(self.root)) as db, db:   # what settle recorded before 2026-10-07
            db.execute("UPDATE batches SET status='returned' WHERE id=?", (FIX,))
            db.execute("UPDATE issues SET status='pending', owner=NULL WHERE owner=?", (FIX,))
            db.execute('INSERT INTO replays(batch_id, at, source_commit, status, result) VALUES (?, 1, ?, ?, ?)',
                       (FIX, FIXED, 'returned', json.dumps({'results': self.stale(), 'samples': []})))
        self.assertEqual(intake.awaiting(self.root), [{'batch_id': FIX, 'replayed_at': FIXED}])
        self.assertEqual((self.batch(), self.status('one')), ('awaiting-sweep', 'reserved'))

    def test_results_must_cover_exactly_the_frozen_cases(self):
        with self.assertRaisesRegex(ValueError, 'exactly the frozen cases'):
            intake.settle(self.root, FIX, FIXED, [{'case_id': self.frozen()[0], 'passed': True}])


class SweepResolutionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.state = Path(temporary.name)
        self.calls = []
        manifest = {'issues': [{'cases': [{'case_id': 'f1', 'case': '/c/f1', 'pack': '/p'}]}]}
        self.plan = {'plan': [{'batch_id': FIX, 'published': FIXED, 'manifest': manifest,
                               'samples': [{'case_id': 's1', 'case': '/c/s1', 'pack': '/p'}]},
                              {'batch_id': 'discovery-fix-later', 'published': 'd' * 40, 'manifest': manifest,
                               'samples': []}]}

    def execute(self, argv, *, timeout, input=None, cwd=None):
        self.calls.append((argv, input))
        joined = ' '.join(argv)
        if 'resolution-plan' in joined:
            return json.dumps(self.plan)
        if 'merge-base' in argv:
            if argv[-2] != FIXED:
                raise RuntimeError('not an ancestor')
            return ''
        if 'settle' in joined:
            request = json.loads(input)
            return json.dumps({'batch_id': request['batch_id'], 'status': 'resolved', 'passed': 1, 'cases': 1,
                               'samples_resolved': ['x']})
        raise AssertionError(joined)

    def test_a_waiting_fix_this_base_contains_is_settled_from_the_sweeps_games(self):
        def execute(argv, *, timeout, input=None, cwd=None):
            self.calls.append((' '.join(argv), input))
            joined = ' '.join(argv)
            if ' awaiting ' in joined:
                return json.dumps({'awaiting': [{'batch_id': FIX, 'replayed_at': FIXED},
                                                {'batch_id': 'discovery-fix-later', 'replayed_at': 'd' * 40}]})
            if 'merge-base' in argv:
                if argv[-2] != FIXED:
                    raise RuntimeError('not an ancestor')
                return ''
            if 'settle-sweep' in joined:
                request = json.loads(input)
                self.assertEqual(request, {'source_commit': BASE, 'games': 32, 'seen': ['i1'], 'batches': [FIX]})
                return json.dumps({'settled': [{'batch_id': FIX, 'status': 'resolved'}]})
            raise AssertionError(joined)

        settled = sweep.settle_awaiting(self.state / 'worktree', BASE, 32, ['i1'], ssh='ralph', ralph_runtime='/rt',
                                        ralph_root='/r', execute=execute)
        self.assertEqual(settled, [{'batch_id': FIX, 'status': 'resolved'}])

    def test_a_published_fix_in_this_base_is_replayed_and_settled_and_a_later_one_waits(self):
        replays = []

        def replay_one(runner, pack, case, destination, commit):
            replays.append((case['case_id'], commit))
            return True, {'verdict': {'status': 'passed'}}

        with mock.patch.object(sweep.run, 'replay_one', replay_one), \
                mock.patch.object(sweep.Path, 'is_file', return_value=True), \
                mock.patch.object(sweep.Path, 'exists', return_value=True):
            outcomes = sweep.resolve(self.state, self.state / 'worktree', '/runner', BASE, ssh='ralph',
                                     ralph_runtime='/rt', ralph_state='/st', ralph_root='/r', execute=self.execute)
        self.assertEqual(outcomes, [{'batch_id': FIX, 'status': 'resolved', 'passed': 1, 'cases': 1, 'samples_resolved': 1},
                                    {'batch_id': 'discovery-fix-later', 'status': 'waiting for a base with the fix'}])
        self.assertEqual(replays, [('f1', BASE), ('s1', BASE)])
        settle = next(json.loads(given) for argv, given in self.calls if 'settle' in ' '.join(argv))
        self.assertEqual((settle['source_commit'], settle['results'][0]['passed'], settle['samples'][0]['case_id']),
                         (BASE, True, 's1'))
        self.assertIn('--intake /r/intake', ' '.join(next(a for a, _ in self.calls if 'settle' in ' '.join(a))))

    def test_cases_missing_on_this_host_skip_settlement(self):
        with mock.patch.object(sweep.Path, 'is_file', return_value=False):
            outcomes = sweep.resolve(self.state, self.state / 'worktree', '/runner', BASE, ssh='ralph',
                                     ralph_runtime='/rt', ralph_state='/st', ralph_root='/r', execute=self.execute)
        self.assertEqual(outcomes[0]['status'], 'skipped: frozen cases are not on this host')
        self.assertFalse(any('settle' in ' '.join(argv) for argv, _ in self.calls))


if __name__ == '__main__':
    unittest.main()
