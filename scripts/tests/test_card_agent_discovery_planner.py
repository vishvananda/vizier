"""The discovery fix lane's planner turns sweep findings into card-less Luna fix packets, one per cause class."""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_contract as contract
import card_agent_discovery_intake as intake
import card_agent_discovery_planner as planner
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_release as release
import card_agent_optimistic_resources as resources
import card_agent_optimistic_driver as driver
import card_agent_provenance as provenance

OLD = 'b' * 40


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments), cwd=root,
                          check=True, capture_output=True, text=True).stdout.strip()


class PlannerTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name)
        repo = self.home / 'repo'
        repo.mkdir()
        git(repo, 'init', '-q')
        (repo / 'README').write_text('x\n')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'base')
        self.base = git(repo, 'rev-parse', 'HEAD')
        self.database = self.home / 'staging.sqlite'
        staging.initialize(self.database, repo, self.base)
        self.intake = self.home / 'intake'
        self.manifests = self.home / 'manifests'
        self.issues = {}
        # root/InvalidObservation on two cards (one class), payment/InvalidAction once, a stale and a budget family.
        self.add('root', 'InvalidObservation', None, [self.base] * 5)
        self.add('root', 'InvalidObservation', 'Embereth Shieldbreaker // Battle Display', [self.base, OLD])
        self.add('payment', 'InvalidAction', None, [self.base])
        self.add('engine', 'Rejected', None, [OLD, OLD])
        self.add('work_limit', 'Budget', None, [self.base], budget=True)

    def add(self, stage, error, card, commits, budget=False):
        family = {'stage': stage, 'error_kind': error, 'subject': None, 'source_card': card}
        issue = intake.digest(family)
        self.issues[(stage, card)] = issue
        with closing(intake.database(self.intake)) as db, db:
            db.execute("INSERT INTO issues VALUES (?, ?, 'pending', NULL)", (issue, json.dumps(family, sort_keys=True)))
            for index, commit in enumerate(commits):
                case_id = intake.digest([issue, index])
                descriptor = {'case_id': case_id, 'case': f'/intake/cases/{case_id}/case.json', 'case_sha256': 'c' * 64,
                              'source_commit': commit, 'runner': '/r', 'pack': '/p', 'runner_sha256': 'r' * 64,
                              'pack_sha256': 'p' * 64, 'artifacts': {}, 'stage': stage, 'budget': budget,
                              'replayable': True}
                db.execute('INSERT INTO occurrences VALUES (?, ?, ?, NULL)', (case_id, issue, json.dumps(descriptor)))

    def tick(self, max_fixes=2):
        return planner.tick(self.database, self.intake, max_fixes, manifests=self.manifests)

    def packets(self):
        with closing(staging.connect(self.database)) as db:
            return {row[0]: (row[1], json.loads(row[2])) for row in db.execute('SELECT id, status, job FROM packets')}

    def test_the_largest_class_at_the_current_base_becomes_one_card_less_luna_fix_packet(self):
        report = self.tick()
        self.assertEqual(report['status'], 'admitted')
        status, job = self.packets()[report['job_id']]
        contract.parse_job(job)
        self.assertEqual((status, job['job_kind'], job['cards'], job['set_code'], job.get('execution_profile', 'luna-edit')),
                         ('queued', 'discovery-repair', [], contract.DISCOVERY_SET, 'luna-edit'))
        marker = job['discovery']
        # Both root/InvalidObservation families are one cause class and travel together; the stale OLD case is
        # frozen after the cases seen at this base.
        self.assertEqual(sorted(marker['issues']), sorted([self.issues[('root', None)],
                                                           self.issues[('root', 'Embereth Shieldbreaker // Battle Display')]]))
        self.assertEqual(marker['source_cards'], ['Embereth Shieldbreaker // Battle Display'])
        self.assertEqual(job['evidence']['foundation_cases'], [marker['case_id']])
        self.assertIn(marker['case_path'], job['path_grant']['required'])
        # Checkpoints go stale when the state codec moves; the contract must not demand they pass.
        self.assertIn('`inconclusive` when the occurrences it cannot pass are `stale` or `budget`', job['contract_spec'])
        self.assertNotIn('every frozen occurrence must pass', job['contract_spec'])
        self.assertEqual(provenance.prompt_kind(job), 'discovery-repair')
        frozen = json.loads(Path(marker['manifest']).read_text())
        self.assertEqual((frozen['batch_id'], frozen['base']), (job['job_id'], self.base))
        self.assertLessEqual(sum(len(issue['cases']) for issue in frozen['issues']), planner.MAX_CASES)
        with closing(intake.database(self.intake)) as db:
            statuses = {row['id']: row['status'] for row in db.execute('SELECT id, status FROM issues')}
        self.assertEqual(statuses[self.issues[('root', None)]], 'reserved')
        self.assertEqual(statuses[self.issues[('payment', None)]], 'pending')

    def test_one_packet_per_class_up_to_max_fixes_and_stale_or_budget_families_wait(self):
        first, second, third = self.tick(), self.tick(), self.tick()
        self.assertEqual((first['status'], second['status']), ('admitted', 'admitted'))
        self.assertNotEqual(first['class'], second['class'])
        self.assertEqual(third['status'], 'held')
        self.assertIn('max_fixes 2', third['reason'])
        fourth = self.tick(max_fixes=4)
        # engine/Rejected was seen only on an older base and the budget family never queues a fix.
        self.assertEqual(fourth['status'], 'held')
        self.assertIn('no pending family reproduces', fourth['reason'])
        with closing(staging.connect(self.database)) as db:
            keys = {row[0] for row in db.execute('SELECT key FROM reservations')}
        self.assertEqual(keys, {'discovery:' + first['class'], 'discovery:' + second['class']})

    def test_an_operator_released_fix_returns_its_families_to_the_queue_and_off_is_off(self):
        self.assertEqual(self.tick(max_fixes=0)['reason'], 'discovery fixes are off (max_fixes 0)')
        report = self.tick(max_fixes=1)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released' WHERE id=?", (report['job_id'],))
            db.execute("DELETE FROM reservations WHERE packet=?", (report['job_id'],))
            staging.record(db, 'packet-released-parked', {'job_id': report['job_id']})
        again = self.tick(max_fixes=1)
        self.assertEqual(again['freed'], [report['job_id']])
        # The same class at the same base gets the same packet ID, already taken; the next class is planned.
        self.assertEqual(again['status'], 'admitted')

    def test_a_landed_fix_keeps_its_families_until_the_sweep_settles_it(self):
        """A fix an operator landed on main outside staging published (card_agent_optimistic_release_landed)."""
        report = self.tick(max_fixes=1)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released' WHERE id=?", (report['job_id'],))
            db.execute("DELETE FROM reservations WHERE packet=?", (report['job_id'],))
            staging.record(db, release.LANDED_EVENT, {'job_id': report['job_id'], 'landed': {'commit': self.base}})
        self.assertIsNone(self.tick(max_fixes=1).get('freed'))
        with closing(intake.database(self.intake)) as db:
            status = db.execute('SELECT status FROM batches WHERE id=?', (report['job_id'],)).fetchone()[0]
        self.assertEqual(status, 'reserved')

    def test_a_published_fix_keeps_its_class_busy_until_the_sweep_settles_it(self):
        first = self.tick(max_fixes=1)
        with closing(staging.connect(self.database)) as db, db:   # published: released with no release event
            db.execute("UPDATE packets SET status='released' WHERE id=?", (first['job_id'],))
            db.execute("DELETE FROM reservations WHERE packet=?", (first['job_id'],))
            db.execute("UPDATE staging_config SET base=?", ('d' * 40,))
        # A new family of the same class reproduces at the new base: it waits for the published fix's replay.
        self.base = 'd' * 40
        self.add('root', 'InvalidObservation', 'Another Card', ['d' * 40] * 3)
        self.add('payment', 'InvalidAction', 'Elsewhere', ['d' * 40])
        report = self.tick(max_fixes=2)
        self.assertEqual(report['status'], 'admitted')
        self.assertNotEqual(report['class'], first['class'])
        self.assertIsNone(report.get('freed'))
        intake.settle(self.intake, first['job_id'], 'd' * 40, [
            {'case_id': case['case_id'], 'passed': False}
            for issue in json.loads(Path(self.packets()[first['job_id']][1]['discovery']['manifest']).read_text())['issues']
            for case in issue['cases']])
        self.assertEqual(self.tick(max_fixes=3)['class'], first['class'])   # returned: the class may go again

    def test_an_admitted_fix_carries_its_dispatch_approval_while_its_intake_batch_is_reserved(self):
        """A fix assigns no card, so no cohort intake approves it; its admission record does, while its batch holds."""
        identity = self.tick(max_fixes=1)['job_id']
        manifest = json.loads(Path(self.packets()[identity][1]['discovery']['manifest']).read_text())
        with closing(staging.connect(self.database)) as db:
            binding = dispatch.approved(db, identity)
        self.assertEqual((binding['job_id'], binding['approval'], binding['role']), (identity, manifest['digest'], 'implement'))
        intake.release(self.intake, identity)   # an operator release withdraws the intake batch, and the approval
        with closing(staging.connect(self.database)) as db:
            with self.assertRaisesRegex(ValueError, 'no longer reserved'):
                dispatch.approved(db, identity)
        with closing(staging.connect(self.database)) as db, db:   # a packet admitted without the record is refused
            db.execute("DELETE FROM history WHERE kind=?", (planner.APPROVED,))
        with closing(staging.connect(self.database)) as db:
            with self.assertRaisesRegex(ValueError, 'admission approval'):
                dispatch.approved(db, identity)

    def test_a_fix_is_fenced_to_the_resource_coordinator_every_stage_acquires_from(self):
        """On 2026-10-06 the first approved fix failed its editor start: no stage could find its assignment fence."""
        legacy = self.home / 'queue.sqlite'
        legacy.write_bytes(b'')
        identity = planner.tick(self.database, self.intake, 1, manifests=self.manifests, legacy=legacy)['job_id']
        with closing(staging.connect(self.database)) as db:
            jobs, fences = resources.scope(db, 'editor', identity)
        self.assertEqual([job['job_id'] for job in jobs], [identity])
        self.assertEqual((fences[0]['database'], fences[0]['cards'], fences[0]['discovery']),
                         (str(legacy.resolve()), [], True))
        cutover.require(None, fences[0])   # no card reservation to check
        with self.assertRaisesRegex(ValueError, 'card-less'):
            cutover.require(None, {**fences[0], 'cards': ['x']})
        # A fix admitted before fences existed is fenced on the next tick, once.
        with closing(staging.connect(self.database)) as db, db:
            db.execute("DELETE FROM history WHERE kind='legacy-canary-fence'")
        self.assertEqual(planner.tick(self.database, self.intake, 1, manifests=self.manifests, legacy=legacy)['fenced'],
                         [identity])
        self.assertNotIn('fenced', planner.tick(self.database, self.intake, 1, manifests=self.manifests, legacy=legacy))

    def test_a_fenced_fix_is_released_without_a_legacy_reservation(self):
        """On 2026-10-07 a refused fix could not be released: its discovery fence was read as a canary fence."""
        legacy = self.home / 'queue.sqlite'
        legacy.write_bytes(b'')
        first = planner.tick(self.database, self.intake, 1, manifests=self.manifests, legacy=legacy)
        release.release_queued(self.database, first['job_id'], approved_by='operator', reason='pulled')
        with closing(staging.connect(self.database)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?', (first['job_id'],)).fetchone()[0],
                             'released')
            self.assertEqual(db.execute('SELECT COUNT(*) FROM reservations').fetchone()[0], 0)
        # Its families return to the queue and the next class is planned.
        again = planner.tick(self.database, self.intake, 1, manifests=self.manifests, legacy=legacy)
        self.assertEqual((again['freed'], again['status']), ([first['job_id']], 'admitted'))

    def test_the_driver_accepts_only_a_bounded_discovery_setting(self):
        config = {'database': '/d', 'legacy': '/l', 'worktree': '/w', 'executor_commit': 'a' * 40, 'state_dir': '/s',
                  'owner_prefix': 'optimistic-canary-x', 'max_workers': 2, 'interval_seconds': 30}
        driver.configuration({**config, 'discovery': {'intake': '/i', 'max_fixes': 2}})
        for bad in ({'intake': 'i', 'max_fixes': 2}, {'intake': '/i', 'max_fixes': 9}, {'intake': '/i'}):
            with self.assertRaises(ValueError):
                driver.configuration({**config, 'discovery': bad})


class ContractTests(unittest.TestCase):
    def job(self):
        family = {'stage': 'root', 'error_kind': 'InvalidObservation', 'subject': None, 'source_card': None}
        manifest = {'issues': [{'issue_id': '1' * 64, 'family': family, 'cases': [{}]}]}
        return planner.build_job('a' * 40, planner.class_key(family), manifest, '/state/discovery/m.json')

    def test_a_discovery_fix_assigns_no_card_and_declares_only_its_own_case(self):
        contract.parse_job(self.job())
        for change in (lambda j: j.update(cards=[{}]), lambda j: j['claims'].update(serialized_boundaries=['codec']),
                       lambda j: j['evidence'].update(foundation_cases=['foundation.other']),
                       lambda j: j.update(execution_profile='sol-foundation-edit'),
                       lambda j: j['discovery'].update(base='c' * 40), lambda j: j.pop('discovery')):
            job = self.job()
            change(job)
            with self.assertRaises((ValueError, KeyError)):
                contract.parse_job(job)

    def test_only_a_discovery_fix_carries_the_marker(self):
        job = {**self.job(), 'job_kind': 'typed-foundation'}
        with self.assertRaisesRegex(ValueError, 'discovery marker belongs'):
            contract.parse_job(job)


if __name__ == '__main__':
    unittest.main()
