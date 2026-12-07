"""A frozen `template` conversion the integration target no longer derives is released before any round runs.

Incident 3ea1c23d (2026-10-17): typed template bindings landed on main and reworded the characteristics case
title; the conversion batch retargeted onto that main could neither keep its frozen bytes nor regenerate them.
The fixture tree's conversion module renders that title from a file, so a target that changes the file is a
target whose generator renders the frozen conversion differently.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import card_agent_conversion_drift as drift
import card_agent_integrator_checkpoint as checkpoint
import card_agent_migration_conversion as conversion
import card_agent_migration_planner as planner
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_release as release
import card_agent_optimistic_retarget as retarget
from card_agent_fixtures import OPTIMISTIC as fixtures
from card_agent_profiles import lane_receipt
import test_card_agent_optimistic_integrator as integrator_tests
from test_card_agent_migration_conversion import CHECK, HAND, OID, OWN, REACH, plan_row, sha

TITLE = 'compliance/cases/foundation/title.txt'
BASE_TITLE = 'has its printed characteristics'
NEW_TITLE = 'in the place of the generic card of foundation.characteristics.printed_face'
CASES = 'compliance/cases/sets/ALA'
STUB = '''"""Fixture stand-in for the tree's conversion module: it renders the characteristics case from a title."""
import copy, hashlib
from pathlib import Path


def derive(root, jobs):
    root = Path(root)
    title = (root / "compliance/cases/foundation/title.txt").read_text().strip()
    found = {}
    for job in jobs:
        try:
            if title == "refuse":
                raise ValueError("the binder refuses this card")
            fresh = copy.deepcopy(job["migration"]["conversion"])
            for row in fresh.values():
                for path in row["files"]:
                    if path.endswith(".mtg"):
                        row["files"][path] = hashlib.sha256(f"title: {title}\\n".encode()).hexdigest()
            found[job["job_id"]] = {"conversion": fresh}
        except Exception as error:
            found[job["job_id"]] = {"error": f"{type(error).__name__}: {error}"}
    return found
'''


def render(title):
    return f'title: {title}\n'


def conversion_job(base):
    row = plan_row()
    row['outputs']['files'] = {f'{CASES}/court-archers.mtg': sha(render(BASE_TITLE)),
                               f'{CASES}/court-archers.check': sha(CHECK)}
    unit = planner.conversions({'cards': [row]})[0]
    return planner.conversion_job(base, unit, '/m.json', 'c' * 64)


class Fixture:
    """Staging with a bare origin, whose base tree carries the fixture conversion module and a hand-cased card."""

    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job
    candidate = fixtures.OptimisticTests.candidate
    resolve = integrator_tests.Fixture.resolve

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.name', 'Test')
        self.git('config', 'user.email', 'test@example.invalid')
        self.path = 'crates/vizier-content-magic-compiler/src/oracle/shared.rs'
        self.write({self.path: 'base\n', 'scripts/card_agent_migration_conversion.py': STUB, TITLE: BASE_TITLE + '\n',
                    f'{CASES}/court-archers-reach.mtg': 'hand\n', f'{CASES}/court-archers-reach.check': 'hand\n',
                    conversion.support_path('ALA', OID): json.dumps({'oracle_id': OID, 'set_cases': [HAND]})})
        self.git('add', '.')
        self.git('commit', '-qm', 'base')
        self.base = self.git('rev-parse', 'HEAD')
        self.db = self.root / 'staging.sqlite'
        staging.initialize(self.db, self.repo, self.base, 4)
        self.origin = self.root / 'origin.git'
        subprocess.run(('git', 'init', '-q', '--bare', str(self.origin)), check=True)
        self.git('remote', 'add', 'origin', str(self.origin))
        self.git('push', '-q', 'origin', f'{self.base}:refs/heads/main')
        self.config = {'database': str(self.db), 'legacy_database': str(self.root / 'legacy.sqlite'),
                       'repo': str(self.repo.resolve()), 'ledger': str(self.root / 'ledger'),
                       'state_dir': str(self.root / 'integrator'), 'min_wait_seconds': 0}

    def doCleanups(self):
        self.temp.cleanup()

    def write(self, files):
        for relative, text in files.items():
            path = self.repo / relative
            if text is None:
                path.unlink()
                continue
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)

    def advance_main(self, files):
        """Main moves by one commit changing `files` ({path: text, or None to delete})."""
        self.git('checkout', '-q', '--detach', self.base)
        self.write(files)
        self.git('add', '-A')
        self.git('commit', '-qm', 'Upstream change')
        commit = self.git('rev-parse', 'HEAD')
        self.git('push', '-q', 'origin', f'{commit}:refs/heads/main')
        return commit

    def conversion_candidate(self, job):
        """The conversion's reviewed candidate: the generated case written, the hand case deleted, the record listing
        the instance (what `card_agent_migration_conversion.generate` leaves)."""
        self.git('checkout', '-q', '--detach', self.base)
        record = {'oracle_id': OID, 'set_cases': [HAND],
                  'instances': [{'case_id': REACH, 'template': 'foundation.combat.reach_blocks_flyer', 'bindings': {}}]}
        self.write({f'{CASES}/court-archers-reach.mtg': None, f'{CASES}/court-archers-reach.check': None,
                    f'{CASES}/court-archers.mtg': render(BASE_TITLE), f'{CASES}/court-archers.check': CHECK,
                    conversion.support_path('ALA', OID): json.dumps(record)})
        self.git('add', '-A')
        self.git('commit', '-qm', job['job_id'])
        commit = self.git('rev-parse', 'HEAD')
        bundle = self.root / (job['job_id'] + '.bundle')
        self.git('bundle', 'create', str(bundle), 'HEAD', '^' + self.base)
        implementation = {'job_id': job['job_id'], 'base_commit': self.base, 'commit': commit,
                          'tree': self.git('rev-parse', 'HEAD^{tree}'), 'bundle': str(bundle),
                          'bundle_sha256': hashlib.sha256(bundle.read_bytes()).hexdigest()}
        staging.candidate(self.db, job['job_id'], implementation)
        value = {**implementation, 'contract': 'card-edit-candidate-v1', 'schema_version': 1,
                 'changed_paths': sorted(job['path_grant']['exact']), 'claims': job['claims'],
                 'verification': 'unverified', 'executor_provenance': {}, 'execution': lane_receipt('opus-packet-review')}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewing' WHERE id=?", (job['job_id'],))
            staging.record(db, 'packet-review-started', {'job_id': job['job_id'],
                                                         'implementation_digest': staging.digest(implementation)})
        receipt = {'contract': 'card-packet-review-v1', 'job_id': job['job_id'],
                   'implementation_digest': staging.digest(implementation), 'reviewed_digest': staging.digest(value),
                   'result': {'decision': 'completed'}, 'execution': value['execution']}
        staging.reviewed_candidate(self.db, job['job_id'], implementation, value, receipt)
        return value

    def events(self, kind):
        with closing(staging.connect(self.db)) as db:
            return [json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=? ORDER BY id', (kind,))]

    def packet(self, identity):
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?', (identity,)).fetchone()
            reserved = db.execute('SELECT COUNT(*) FROM reservations WHERE packet=?', (identity,)).fetchone()[0]
        return row['status'], row['candidate'] is not None, reserved

    def batch(self, identity):
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,manifest FROM batches WHERE id=?', (identity,)).fetchone()
        return row['status'], json.loads(row['manifest'])


class CompareTests(unittest.TestCase):
    def job(self):
        return conversion_job('a' * 40)

    def test_an_identical_derivation_is_no_drift_and_a_refusal_is(self):
        job = self.job()
        self.assertIsNone(drift.compare(job, {'conversion': job['migration']['conversion']}))
        self.assertEqual(drift.compare(job, {'error': 'ValueError: no row'}), {'error': 'ValueError: no row'})

    def test_the_drift_names_the_files_instances_and_cases_that_moved(self):
        job = self.job()
        fresh = json.loads(json.dumps(job['migration']['conversion']))
        key = f'ALA:{OID}'
        fresh[key]['files'][f'{CASES}/court-archers.mtg'] = sha(render(NEW_TITLE))
        fresh[key]['files'][f'{CASES}/court-archers.flying.mtg'] = sha('new')
        del fresh[key]['instances'][REACH]
        fresh[key]['case_ids'] = [OWN]
        found = drift.compare(job, {'conversion': fresh})
        self.assertEqual(found, {'printings': {key: {
            'files': {'changed': [f'{CASES}/court-archers.mtg'], 'added': [f'{CASES}/court-archers.flying.mtg'],
                      'removed': []},
            'instances': {'changed': [], 'added': [], 'removed': [REACH]},
            'case_ids': {'added': [], 'removed': [REACH]}}}})
        record = drift.record(job, found, 'b' * 40, batch='batch1', previous_target='c' * 40)
        self.assertEqual((record['job_id'], record['base'], record['target'], record['batch'], record['contract']),
                         (job['job_id'], 'a' * 40, 'b' * 40, 'batch1', drift.CONTRACT))
        self.assertIn(f'{key} files changed {CASES}/court-archers.mtg', drift.summary(record))
        self.assertTrue(drift.reason(record).startswith(f"conversion {job['migration']['subject']} drifted"))
        self.assertEqual(drift.summary({**record, 'printings': None, 'error': 'x'}).startswith('the target refuses'),
                         True)

    def test_only_conversion_jobs_are_members(self):
        job = self.job()
        self.assertEqual(drift.members([{'job_kind': 'parsed-consumer'}, job]), [job])


class DeriveTests(unittest.TestCase):
    """The tree-side entry point the predictor calls: the editor's own re-derivation, per job, never raising."""

    def test_derive_reports_each_jobs_conversion_or_its_refusal(self):
        job = conversion_job('a' * 40)
        fresh = dict(plan_row()['outputs'])
        fresh['files'] = dict(job['migration']['conversion'][f'ALA:{OID}']['files'])
        other = {**job, 'job_id': 'migration-other'}
        with mock.patch('card_agent_template_conversion.candidates',
                        return_value={OID: {'oracle_id': OID, 'name': 'Court Archers'}}), \
                mock.patch('card_agent_template_conversion.outputs',
                           side_effect=[fresh, ValueError('binder refused')]), \
                mock.patch('card_class_cases.foundation_cases', return_value={}) as indexed:
            found = conversion.derive(Path('/root'), [job, other])
        indexed.assert_called_once()
        self.assertEqual(found, {job['job_id']: {'conversion': job['migration']['conversion']},
                                 'migration-other': {'error': 'ValueError: binder refused'}})


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.job = conversion_job(self.f.base)
        staging.admit(self.f.db, self.job)
        self.identity = self.job['job_id']

    def record(self, **changes):
        return {'contract': drift.CONTRACT, 'job_id': self.identity, 'subject': self.job['migration']['subject'],
                'base': self.f.base, 'target': 'b' * 40, 'batch': None, 'previous_target': None,
                'printings': {f'ALA:{OID}': {'files': {'changed': [f'{CASES}/court-archers.mtg'], 'added': [],
                                                       'removed': []}}}, **changes}

    def release(self, **changes):
        return release.release_drifted(self.f.db, self.identity, drift=self.record(**changes),
                                       approved_by='staging-integrator', reason='the title moved')

    def test_only_a_reviewed_or_dissolved_conversion_with_its_candidate_is_released_as_drifted(self):
        with self.assertRaisesRegex(ValueError, 'reviewed or dissolved conversion'):
            self.release()
        self.f.conversion_candidate(self.job)
        for broken in ({'job_id': 'other'}, {'target': 'main'}, {'printings': None, 'error': 'x'}, {'contract': 'v0'}):
            with self.assertRaisesRegex(ValueError, 'drift record'):
                self.release(**broken)
        result = self.release()
        self.assertEqual((result['status'], result['drift']['target']), ('released', 'b' * 40))
        self.assertEqual(self.f.packet(self.identity), ('released', True, 0))
        event = self.f.events(release.DRIFTED_EVENT)[0]
        self.assertEqual((event['contract'], event['job_id'], event['drift']['base']),
                         (release.DRIFTED_CONTRACT, self.identity, self.f.base))
        with closing(staging.connect(self.f.db)) as db:
            self.assertIn(self.identity, release.retired(db))
        # The planner reads a `packet-released-%` event as a release, not a publication, so it re-plans the subject.
        self.assertTrue(release.DRIFTED_EVENT.startswith('packet-released-'))

    def test_a_drift_dissolution_needs_consolidating_members_of_a_live_batch_and_completes_on_rerun(self):
        self.f.conversion_candidate(self.job)
        alpha = self.f.job()
        staging.admit(self.f.db, alpha)
        self.f.candidate(alpha, 'edit\n')
        batch = staging.freeze(self.f.db, [alpha['job_id'], self.identity], self.f.base, self.f.root / 'batch')
        drifts = {self.identity: self.record(batch=batch, previous_target=self.f.base)}
        with self.assertRaisesRegex(ValueError, 'one target'):
            release.dissolve_drifted(self.f.db, batch, {**drifts, alpha['job_id']: self.record(job_id=alpha['job_id'],
                                                                                             target='d' * 40)},
                                     approved_by='staging-integrator', reason='x')
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='settled' WHERE id=?", (batch,))
        with self.assertRaisesRegex(ValueError, 'awaiting its retarget'):
            release.dissolve_drifted(self.f.db, batch, drifts, approved_by='staging-integrator', reason='x')
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='review-required' WHERE id=?", (batch,))
        with mock.patch.object(release, '_release', side_effect=ValueError('release interrupted')):
            with self.assertRaisesRegex(ValueError, 'release interrupted'):
                release.dissolve_drifted(self.f.db, batch, drifts, approved_by='staging-integrator', reason='x')
        # The batch is dissolved and the kept member back in the pool; the drifted one waits for its release.
        self.assertEqual(self.f.batch(batch)[0], 'dissolved')
        self.assertEqual((self.f.packet(alpha['job_id'])[0], self.f.packet(self.identity)[0]),
                         ('reviewed', 'consolidating'))
        result = release.dissolve_drifted(self.f.db, batch, drifts, approved_by='staging-integrator', reason='x')
        self.assertEqual((result['status'], result['cause'], result['kept'], result['released'][0]['status']),
                         ('dissolved', drift.CAUSE, [alpha['job_id']], 'released'))
        dissolution = self.f.batch(batch)[1]['dissolution']
        self.assertEqual((dissolution['cause'], dissolution['target'], dissolution['released'], dissolution['kept']),
                         (drift.CAUSE, 'b' * 40, [self.identity], [alpha['job_id']]))
        self.assertEqual(dissolution['drift'][self.identity]['batch'], batch)
        self.assertEqual(self.f.events(release.BATCH_EVENT)[0]['cause'], drift.CAUSE)
        # A rerun completes nothing more, and the dissolved lineage still reads (the watcher strips the dissolution).
        again = release.dissolve_drifted(self.f.db, batch, drifts, approved_by='staging-integrator', reason='x')
        self.assertEqual(again['released'], [{'job_id': self.identity, 'status': 'released'}])
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(retarget.transition(db, self.f.batch(batch)[1]), (None, None))


class IntegratorTests(unittest.TestCase):
    """The predictor in the integrator: at compose, and at a retarget, on a real worktree of the target."""

    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        self.alpha, self.conversion = self.f.job(), conversion_job(self.f.base)
        for job in (self.alpha, self.conversion):
            staging.admit(self.f.db, job)
        self.f.candidate(self.alpha, 'helper_a\n')
        self.f.conversion_candidate(self.conversion)

    def tick(self):
        return integrator.tick(self.config)

    def integrate(self):
        request = integrator.next_request(self.config)
        self.assertEqual(request['kind'], 'integrate')
        commit, report = self.f.resolve(request, 'round 1\n')
        return request, integrator.submit(self.config, request['batch'], request['round'], commit, report)

    def drift_check_worktrees(self):
        return [line for line in staging.git(self.f.repo, 'worktree', 'list').splitlines() if 'drift-checks' in line]

    def test_an_unchanged_generator_freezes_the_conversion_with_the_batch(self):
        result = self.tick()
        self.assertEqual((result['status'], sorted(result['frozen'])),
                         ('requested', sorted([self.alpha['job_id'], self.conversion['job_id']])))
        self.assertEqual(self.f.events(release.DRIFTED_EVENT), [])
        self.assertNotIn('released_drifted', self.f.events(integrator.COMPOSED)[0])
        self.assertEqual(self.drift_check_worktrees(), [])

    def test_a_conversion_the_target_renders_differently_is_released_at_compose(self):
        target = self.f.advance_main({TITLE: NEW_TITLE + '\n'})
        result = self.tick()
        self.assertEqual((result['status'], result['frozen']), ('requested', [self.alpha['job_id']]))
        self.assertEqual(self.f.packet(self.conversion['job_id']), ('released', True, 0))
        composed = self.f.events(integrator.COMPOSED)[0]
        self.assertEqual((composed['packets'], composed['released_drifted']),
                         ([self.alpha['job_id']], [self.conversion['job_id']]))
        event = self.f.events(release.DRIFTED_EVENT)[0]
        self.assertEqual((event['drift']['base'], event['drift']['target'], event['drift']['batch']),
                         (self.f.base, target, None))
        self.assertEqual(event['drift']['printings'][f'ALA:{OID}']['files']['changed'], [f'{CASES}/court-archers.mtg'])
        self.assertIn('court-archers.mtg', event['reason'])
        self.assertEqual(self.drift_check_worktrees(), [])

    def test_a_target_that_refuses_the_conversion_releases_it_with_the_refusal(self):
        self.f.advance_main({TITLE: 'refuse\n'})
        result = self.tick()
        self.assertEqual(result['frozen'], [self.alpha['job_id']])
        event = self.f.events(release.DRIFTED_EVENT)[0]
        self.assertEqual(event['drift']['error'], 'ValueError: the binder refuses this card')
        self.assertIn('the target refuses it', event['reason'])

    def test_a_batch_of_drifted_conversions_alone_freezes_nothing(self):
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE packets SET status='released' WHERE id=?", (self.alpha['job_id'],))
            db.execute('DELETE FROM reservations WHERE packet=?', (self.alpha['job_id'],))
        target = self.f.advance_main({TITLE: NEW_TITLE + '\n'})
        result = self.tick()
        self.assertEqual((result['status'], result['released'], result['target']),
                         ('released-drifted', [self.conversion['job_id']], target))
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM batches').fetchone()[0], 0)
        self.assertEqual(self.tick()['status'], 'idle')

    def test_an_evaluation_failure_releases_nothing(self):
        """A broken target tree is the predictor's failure, not the conversion's: the tick fails in the open."""
        self.f.advance_main({'scripts/card_agent_migration_conversion.py': 'raise RuntimeError("broken tree")\n'})
        with self.assertRaisesRegex(RuntimeError, 'broken tree'):
            self.tick()
        self.assertEqual(self.f.packet(self.conversion['job_id'])[0], 'reviewed')
        self.assertEqual(self.f.events(release.DRIFTED_EVENT), [])
        self.assertEqual(self.drift_check_worktrees(), [])

    def test_the_incident_a_retarget_across_a_generator_change_dissolves_the_batch_and_releases_the_conversion(self):
        """Incident 3ea1c23d: the batch's main moved under it to a generator that renders the frozen case's title
        differently. Instead of a successor that can neither keep nor regenerate the bytes, the batch dissolves."""
        self.tick()
        request, sealed = self.integrate()
        self.assertEqual(sealed['status'], 'sealed')
        batch = request['batch']
        target = self.f.advance_main({TITLE: NEW_TITLE + '\n'})
        result = self.tick()
        self.assertEqual((result['status'], result['cause'], result['batch'], result['target']),
                         ('dissolved', drift.CAUSE, batch, target))
        self.assertEqual((result['released'], result['kept']), ([self.conversion['job_id']], [self.alpha['job_id']]))
        self.assertEqual(self.f.batch(batch)[0], 'dissolved')
        self.assertEqual(self.f.packet(self.conversion['job_id']), ('released', True, 0))
        self.assertEqual(self.f.packet(self.alpha['job_id'])[0], 'reviewed')
        self.assertEqual(self.f.events(retarget.EVENT), [])
        event = self.f.events(release.DRIFTED_EVENT)[0]
        self.assertEqual((event['drift']['base'], event['drift']['target'], event['drift']['batch'],
                          event['drift']['previous_target']), (self.f.base, target, batch, self.f.base))
        self.assertEqual(event['drift']['printings'][f'ALA:{OID}']['files'],
                         {'changed': [f'{CASES}/court-archers.mtg'], 'added': [], 'removed': []})
        dissolution = self.f.events(release.BATCH_EVENT)[0]
        self.assertEqual((dissolution['batch'], dissolution['cause'], dissolution['target'], dissolution['kept']),
                         (batch, drift.CAUSE, target, [self.alpha['job_id']]))
        # The kept member continues in the next batch, composed on the new main.
        following = self.tick()
        self.assertEqual((following['status'], following['frozen']), ('requested', [self.alpha['job_id']]))
        self.assertEqual(self.f.batch(following['batch'])[1]['target'], target)
        self.assertEqual(self.drift_check_worktrees(), [])

    def test_a_retarget_without_drift_carries_the_conversion_into_the_successor(self):
        self.tick()
        request, _ = self.integrate()
        batch = request['batch']
        target = self.f.advance_main({'README.md': 'unrelated\n'})
        result = self.tick()
        self.assertEqual((result['retargeted_from'], result['automatic']), (batch, True))
        self.assertEqual(self.f.batch(batch)[0], 'target-superseded')
        successor = result['batch']
        status, manifest = self.f.batch(successor)
        self.assertEqual((status, manifest['target']), ('review-required', target))
        self.assertIn(self.conversion['job_id'], [p['job']['job_id'] for p in manifest['packets']])
        self.assertEqual(self.f.packet(self.conversion['job_id'])[0], 'consolidating')
        self.assertEqual(self.f.events(release.DRIFTED_EVENT), [])
        self.assertEqual(self.f.events(release.BATCH_EVENT), [])

    def test_a_paused_staging_holds_the_drift_check_as_it_holds_the_retarget(self):
        self.tick()
        self.integrate()
        self.f.advance_main({TITLE: NEW_TITLE + '\n'})
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        self.assertEqual(self.tick()['status'], 'held')
        self.assertEqual(self.f.events(release.DRIFTED_EVENT), [])
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=0')
        self.assertEqual(self.tick()['status'], 'dissolved')

    def test_a_checkpointed_batch_dissolves_before_its_checkpoint_continues(self):
        self.tick()
        with closing(staging.connect(self.f.db)) as db:
            row = db.execute('SELECT * FROM batches').fetchone()
        dissolved = {'status': 'dissolved', 'batch': row['id'], 'cause': drift.CAUSE}
        with mock.patch.object(drift, 'before_retarget', return_value=dissolved) as checked, \
                mock.patch.object(retarget, 'retarget') as retargeted:
            result = checkpoint.advance(integrator.configuration(self.config), row,
                                        {'digest': 'd' * 64, 'checkpoint': {'report': {}}})
        self.assertEqual(result, {**dissolved, 'discarded_checkpoint': 'd' * 64})
        self.assertEqual(checked.call_args.args[1:], (row['id'], self.f.base))
        retargeted.assert_not_called()


if __name__ == '__main__':
    unittest.main()
