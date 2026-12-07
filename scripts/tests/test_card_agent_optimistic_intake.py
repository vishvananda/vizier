"""Fresh source intake retains exact grants and recoverable spent approvals."""
from contextlib import closing
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_intake as intake
import card_agent_store as store
from test_card_agent_lane_source_admission import source_files


def foundation(n):
    return {'job_id': f'corpus-fnd-{n:032x}', 'job_kind': 'typed-foundation', 'cards': []}


def rider(n):
    return {'job_id': f'corpus-ev-{n:032x}', 'job_kind': 'parsed-consumer', 'cards': []}


def class_packet(n):
    return {'job_id': f'tst-class-{n}', 'job_kind': 'parsed-consumer', 'template_generation': {}, 'cards': []}


def conversion(n):
    return {'job_id': f'migration-template-{n}', 'job_kind': 'migration', 'migration': {'kind': 'template'}, 'cards': []}


class IntakeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root/'repo'
        self.repo.mkdir()
        staging.git(self.repo,'init','-q')
        staging.git(self.repo,'config','user.name','Test')
        staging.git(self.repo,'config','user.email','test@example.invalid')
        packed, files = source_files()
        for name, contents in files.items():
            path = self.repo/name
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_text(contents)
        staging.git(self.repo,'add','.')
        staging.git(self.repo,'commit','-qm','Pinned source catalogs')
        self.base = staging.git(self.repo,'rev-parse','HEAD')
        self.snapshot = self.root/'snapshot.jsonl.gz'
        self.snapshot.write_bytes(packed)
        self.database, self.legacy = self.root/'staging.sqlite', self.root/'legacy.sqlite'
        staging.initialize(self.database,self.repo,self.base,4)
        with closing(store.connect(self.legacy)) as db, db:
            store.create_schema(db)
            for index in range(1,9):
                oracle = f'30000000-0000-4000-8000-{index:012d}'
                db.execute("INSERT INTO card_identities VALUES(?,?,'unsupported',NULL,'old','old')",(oracle,f'Card {index}'))
                db.execute("INSERT INTO card_sets VALUES(?,'TST','',NULL)",(oracle,))
        self.approval = {'sets':['TST'],'max_cards':8,'approved_by':'test owner','reason':'One bounded cohort'}
        self.owner = 'optimistic-canary-intake-test'

    def plan(self):
        return intake.plan(self.database,self.legacy,self.repo,self.snapshot,
                           base=self.base,owner=self.owner,approval=self.approval)

    def count(self, table, *, legacy=False):
        with closing(intake.readonly(self.legacy if legacy else self.database)) as db:
            return db.execute('SELECT COUNT(*) FROM '+table).fetchone()[0]

    def test_real_catalog_plan_preserves_generated_grants_and_admits_no_legacy_jobs(self):
        value = self.plan()
        self.assertEqual(self.count('packets'),0)
        self.assertEqual(self.count('owner_reservations',legacy=True),0)
        self.assertEqual(len(value['inputs']['jobs']),2)
        for job in value['inputs']['jobs']:
            self.assertTrue(any(p.startswith('fixtures/card-support/') for p in job['path_grant']['exact']))
            self.assertTrue(any(p.startswith('fixtures/cardpacks/') and p.endswith('.evidence')
                                for p in job['path_grant']['exact']))
        result = intake.apply(self.database,value)
        self.assertEqual(result['status'],'admitted')
        self.assertEqual(self.count('packets'),2)
        self.assertEqual(self.count('owner_reservations',legacy=True),8)
        self.assertEqual(self.count('jobs',legacy=True),0)
        self.assertEqual(self.count('attempts',legacy=True),0)
        for job in value['inputs']['jobs']:
            cutover.check_start(self.database,job['job_id'])
        history = self.count('history')
        self.assertEqual(intake.apply(self.database,value)['status'],'already-admitted')
        self.assertEqual(self.count('history'),history)

    def test_snapshot_base_pause_and_grant_tampering_fail_before_reservation(self):
        value = self.plan()
        changed = copy.deepcopy(value)
        changed['inputs']['jobs'][0]['path_grant']['exact'].append('arbitrary.rs')
        with self.assertRaisesRegex(ValueError,'exact generated'):
            intake.apply(self.database,changed)
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError,'paused'):
            intake.apply(self.database,value)
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET paused=0,base=?',('1'*40,))
        with self.assertRaisesRegex(ValueError,'base changed'):
            intake.apply(self.database,value)
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?',(self.base,))
        self.snapshot.write_bytes(b'changed snapshot')
        with self.assertRaisesRegex(ValueError,'exact pin'):
            intake.apply(self.database,value)
        self.assertEqual(self.count('owner_reservations',legacy=True),0)

    def test_new_legacy_owner_blocks_stale_plan(self):
        value = self.plan()
        card = value['inputs']['jobs'][0]['cards'][0]['oracle_id']
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES(?,'other','held',NULL,'old','old')",('oracle:'+card,))
        with self.assertRaises(ValueError):
            intake.apply(self.database,value)
        self.assertEqual(self.count('packets'),0)
        self.assertEqual(self.count('owner_reservations',legacy=True),1)

    def test_all_terminal_legacy_history_is_filtered_before_rebatching(self):
        value = self.plan()
        old = copy.deepcopy(value['inputs']['jobs'][0])
        old['job_id'] = 'old-retained-job'
        old['cards'] = old['cards'][:1]
        old['path_grant'] = intake.packets.sources.coordinator.parsed_path_grant('TST',old['cards'])
        old['evidence']['set_cases'] = [old['cards'][0]['case_id']]
        oracle = old['cards'][0]['oracle_id']
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO waves VALUES('old-wave','TST',?,1,'old')",(self.base,))
            intake.packets.sources.coordinator.insert_job(db,'old-wave',old)
        with self.assertRaisesRegex(ValueError,'Oracle history changed'):
            intake.apply(self.database,value)
        for status in ('planned','failed','needs_review','verified-candidate'):
            with self.subTest(status=status):
                with closing(store.connect(self.legacy)) as db, db:
                    db.execute('UPDATE jobs SET status=? WHERE id=?',(status,old['job_id']))
                planned = self.plan()
                self.assertIn(oracle,planned['excluded_oracles'])
                self.assertNotIn(oracle,[c['oracle_id'] for j in planned['inputs']['jobs'] for c in j['cards']])
                self.assertEqual(sum(len(j['cards']) for j in planned['inputs']['jobs']),7)
        self.assertEqual(self.count('owner_reservations',legacy=True),0)

    def retain(self, *jobs, status='reviewed'):
        with closing(staging.connect(self.database)) as db, db:
            for job in jobs:
                db.execute("INSERT INTO packets VALUES(?,?,?,?,NULL,NULL)",
                           (job['job_id'], json.dumps(job), staging.digest(job), status))

    def test_a_full_model_lane_holds_a_foundation_but_admits_class_and_compiled_packets(self):
        """2026-10-17: fifty reviewed foundations held the one bound at 64 for days while the cases-only lane,
        which integrates class cohorts, compiled-card riders and conversions in an hour, sat idle."""
        self.retain(*(foundation(n) for n in range(4)))   # the fixture's capacity of four, all model-lane
        with closing(intake.readonly(self.database)) as db:
            with self.assertRaises(intake.packets.Held) as held:
                intake.require_room(db, [foundation(9)])
            report = held.exception.report
            self.assertEqual((report['reason'], report['lane'], report['retained'], report['requested'],
                              report['capacity']), ('staging-capacity', 'model', 4, 1, 4))
            self.assertEqual(report['lanes'], {'model': {'retained': 4, 'requested': 1, 'capacity': 4},
                                               'cases-only': {'retained': 0, 'requested': 0, 'capacity': 192}})
            self.assertIn('model lane', report['message'])
            intake.require_room(db, [class_packet(1), class_packet(2), rider(3), conversion(4)])
            # Intake admits a cohort as one transaction: one foundation beside class packets holds them all.
            with self.assertRaisesRegex(ValueError, 'model lane'):
                intake.require_room(db, [class_packet(1), foundation(9)])
            self.assertEqual(staging.room(db), {'model': 0, 'cases-only': staging.CASES_ONLY_CAPACITY})

    def test_a_full_cases_only_lane_holds_a_class_cohort_but_admits_a_foundation(self):
        self.retain(*(class_packet(n) for n in range(staging.CASES_ONLY_CAPACITY)))
        with closing(intake.readonly(self.database)) as db:
            with self.assertRaises(intake.packets.Held) as held:
                intake.require_room(db, [class_packet(999)])
            report = held.exception.report
            self.assertEqual((report['lane'], report['retained'], report['requested'], report['capacity']),
                             ('cases-only', 192, 1, 192))
            intake.require_room(db, [foundation(1), {'job_id': 'corpus-cap-' + 'b' * 32,
                                                     'job_kind': 'parsed-consumer', 'cards': []}])
            self.assertEqual(staging.occupancy(db), {'model': {'retained': 0, 'capacity': 4},
                                                     'cases-only': {'retained': 192, 'capacity': 192}})

    def test_admission_predicts_each_kinds_integration_lane(self):
        """The integrator decides on the candidate's diff; admission, which cannot see it, predicts by kind."""
        def migration(kind):
            return {'job_id': f'migration-{kind}-1', 'job_kind': 'migration', 'migration': {'kind': kind}, 'cards': []}
        cases_only = [class_packet(1), rider(2), migration('template')]
        model = [foundation(3), {'job_id': 'corpus-cap-' + 'c' * 32, 'job_kind': 'parsed-consumer', 'cards': []},
                 migration('template-unit'), migration('text-form'), migration('definition'),
                 {'job_id': 'discovery-x', 'job_kind': 'discovery-repair', 'cards': []},
                 {'job_id': 'other-0', 'cards': []}]
        self.assertEqual([staging.lane(job) for job in cases_only], ['cases-only'] * 3)
        self.assertEqual([staging.lane(job) for job in model], ['model'] * 7)

    def test_status_reports_both_lanes_beside_the_configured_capacity(self):
        import subprocess, sys
        self.retain(foundation(1), rider(2), class_packet(3))
        cli = Path(intake.__file__).with_name('card-agent-optimistic.py')
        out = subprocess.run([sys.executable, str(cli), '--database', str(self.database), 'status'],
                             check=True, capture_output=True, text=True).stdout
        value = json.loads(out)
        self.assertEqual(value['config']['capacity'], 4)
        self.assertEqual(value['capacity'], {'model': {'retained': 1, 'capacity': 4},
                                             'cases-only': {'retained': 2, 'capacity': 192}})

    def test_capacity_change_fails_without_any_new_legacy_fence(self):
        value = self.plan()
        with closing(staging.connect(self.database)) as db, db:
            for index in range(3):
                job = {'job_id':f'other-{index}','cards':[]}
                db.execute("INSERT INTO packets VALUES(?,?,?,'running',NULL,NULL)",
                           (job['job_id'],json.dumps(job),staging.digest(job)))
        with self.assertRaisesRegex(ValueError,'capacity'):
            intake.apply(self.database,value)
        self.assertEqual(self.count('owner_reservations',legacy=True),0)

    def test_crash_after_fence_preserves_spent_approval_and_replays_exactly(self):
        value = self.plan()
        with patch.object(staging,'admit_in_transaction',side_effect=RuntimeError('simulated crash')):
            with self.assertRaisesRegex(RuntimeError,'simulated crash'):
                intake.apply(self.database,value)
        self.assertEqual(self.count('packets'),0)
        self.assertEqual(self.count('owner_reservations',legacy=True),8)
        changed = copy.deepcopy(value)
        changed['approval']['reason'] = 'A changed approval'
        with self.assertRaisesRegex(ValueError,'already spent'):
            intake.apply(self.database,changed)
        self.assertEqual(intake.apply(self.database,value)['status'],'admitted')
        with closing(store.connect(self.legacy)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM events WHERE event_type=?',(intake.INTENDED,)).fetchone()[0],1)

    def test_staging_batch_is_atomic_and_capacity_is_not_refunded(self):
        value = self.plan()
        original = staging.admit_in_transaction
        calls = []
        def crash(db,job):
            calls.append(job['job_id'])
            if len(calls) == 2:
                raise RuntimeError('second packet crash')
            return original(db,job)
        with patch.object(staging,'admit_in_transaction',side_effect=crash):
            with self.assertRaisesRegex(RuntimeError,'second packet'):
                intake.apply(self.database,value)
        self.assertEqual(self.count('packets'),0)
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError,'paused'):
            intake.apply(self.database,value)
        self.assertEqual(self.count('owner_reservations',legacy=True),8)

    def test_crash_after_staging_commit_repairs_only_completion_receipt(self):
        value = self.plan()
        original = store.record_event
        def crash(db,kind,identity,event,payload):
            if event == intake.COMPLETED:
                raise RuntimeError('completion crash')
            return original(db,kind,identity,event,payload)
        with patch.object(store,'record_event',side_effect=crash):
            with self.assertRaisesRegex(RuntimeError,'completion crash'):
                intake.apply(self.database,value)
        history = self.count('history')
        self.assertEqual(self.count('packets'),2)
        self.assertEqual(intake.apply(self.database,value)['status'],'already-admitted')
        self.assertEqual(self.count('history'),history)

    def test_reservation_helper_requires_exact_database_writer_boundary(self):
        jobs = self.plan()['inputs']['jobs']
        with closing(store.connect(self.legacy)) as db:
            with self.assertRaisesRegex(ValueError,'writer transaction'):
                cutover.reserve_in_transaction(db,self.legacy,jobs,self.owner)
            db.execute('BEGIN IMMEDIATE')
            with self.assertRaisesRegex(ValueError,'another database'):
                cutover.reserve_in_transaction(db,self.root/'wrong.sqlite',jobs,self.owner)
            db.rollback()
        self.assertEqual(self.count('owner_reservations',legacy=True),0)


if __name__ == '__main__':
    unittest.main()
