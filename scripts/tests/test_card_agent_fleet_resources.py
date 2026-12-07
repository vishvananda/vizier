import json
import sqlite3
import tempfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import threading
import unittest
from unittest.mock import patch

import card_agent_fleet_resources as fleet
import card_agent_lane_claims as claims
import card_agent_workset_claim as worksets


class FleetResourcesTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(':memory:')
        self.db.row_factory = sqlite3.Row
        self.addCleanup(self.db.close)
        self.db.executescript('''
            CREATE TABLE events(id INTEGER PRIMARY KEY,entity_type TEXT,entity_id TEXT,event_type TEXT,payload_json TEXT,created_at TEXT);
            CREATE TABLE outbox(event_id INTEGER,status TEXT,created_at TEXT,updated_at TEXT);
            CREATE TABLE jobs(job_json TEXT,status TEXT);
            CREATE TABLE epoch_builds(status TEXT);
            CREATE TABLE queue_control(singleton INTEGER,lease_authority TEXT);
            CREATE TABLE canary_runs(id TEXT,config_json TEXT);
            INSERT INTO queue_control VALUES(1,'owner');
            INSERT INTO canary_runs VALUES('owner','{"workers":3,"validators":1}');
        ''')
        # Three workers: two shared model slots and the integrator's own.
        self.owner = dict(stage='edit', attempt='attempt-1', executor='pinned', host='ralph')

    def reserve(self, token='one', resources=None, **kwargs):
        if not self.db.in_transaction:
            self.db.execute('BEGIN IMMEDIATE')
        return fleet.reserve(self.db, token, self.owner, resources or {'model': 1}, authority='owner', **kwargs)

    def test_exact_idempotence_and_quiescence_only_release(self):
        receipt = self.reserve()
        self.assertEqual(receipt, self.reserve())
        self.assertEqual(len(fleet.active(self.db)), 1)
        for owner, proof in (({**self.owner, 'attempt': 'other'}, {'stopped': True, 'evidence': 'waitpid'}),
                             (self.owner, {'stopped': False, 'evidence': 'expired'})):
            with self.assertRaises(ValueError):
                fleet.release(self.db, 'one', owner, proof)
        proof = {'stopped': True, 'evidence': 'owned process group census empty'}
        result = fleet.release(self.db, 'one', self.owner, proof)
        self.assertEqual(result, fleet.release(self.db, 'one', self.owner, proof))
        self.assertEqual(fleet.active(self.db), [])
        with self.assertRaises(ValueError):
            self.reserve()

    def test_legacy_occupancy_blocks_new_reservations(self):
        self.db.execute("INSERT INTO jobs VALUES('{}','leased')")
        self.reserve()
        with self.assertRaisesRegex(ValueError, 'capacity'):
            self.reserve('two')
        self.db.execute("INSERT INTO jobs VALUES('{}','validating')")
        with self.assertRaisesRegex(ValueError, 'capacity'):
            self.reserve('validation', {'validator': 1})
        self.db.execute("INSERT INTO epoch_builds VALUES('building')")
        with self.assertRaisesRegex(ValueError, 'capacity'):
            self.reserve('build', {'integration': 1})

    def test_reservations_block_legacy_admission_hooks(self):
        self.reserve('one')
        self.reserve('two')
        self.reserve('validation', {'validator': 1})
        self.reserve('build', {'integration': 1})
        self.assertFalse(claims.capacity(self.db, 'owner', 'luna-edit'))
        self.assertFalse(claims.validation_capacity(self.db, 'owner'))
        self.assertFalse(worksets.background_astra_available(self.db))
        self.assertFalse(fleet.available(self.db, {'integration': 1}))

    def test_astra_limit_and_critical_reserve(self):
        self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({'workers': 12}),))
        # The packet reviewers hold theirs as background work and fill all but the last slot, which stays free
        # for critical work: a batch's own review, and the repair supervisor before it had a slot of its own.
        for index in range(fleet.DEFAULTS['astra'] - 1):
            self.assertTrue(fleet.available(self.db, {'model': 1, 'astra': 1}, background=True))
            self.reserve(f'background-{index}', {'model': 1, 'astra': 1}, background=True)
        self.assertFalse(fleet.available(self.db, {'model': 1, 'astra': 1}, background=True))
        self.assertTrue(fleet.available(self.db, {'model': 1, 'astra': 1}))
        self.reserve('critical', {'model': 1, 'astra': 1})
        self.assertFalse(fleet.available(self.db, {'model': 1, 'astra': 1}))

    def test_the_supervisor_has_its_own_slot_and_workers_cannot_fill_it(self):
        """Staging filled `model` and three reviewers `astra`; the supervisor waited for hours."""
        self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({'workers': 6}),))
        for name in ('r1', 'r2', 'r3'):
            self.reserve(name, {'model': 1, 'astra': 1}, background=True)
        for name in ('e1', 'e2'):
            self.reserve(name, {'model': 1})
        self.reserve('integrator', {**fleet.INTEGRATOR_MODEL, 'validator': 1, 'integration': 1})
        self.assertFalse(fleet.available(self.db, {'model': 1}))
        self.assertFalse(fleet.available(self.db, fleet.LEGACY_SUPERVISOR))   # what it used to ask for
        self.assertTrue(fleet.available(self.db, fleet.SUPERVISOR))
        self.reserve('turn', dict(fleet.SUPERVISOR))
        self.assertFalse(fleet.available(self.db, fleet.SUPERVISOR))          # one turn at a time
        self.assertEqual(fleet.usage(self.db)['supervisor'], 1)

    def test_the_integrator_has_its_own_model_slot_and_workers_cannot_fill_it(self):
        """On 2026-10-17 five editors and a packet review held all six model slots; the integrator waited."""
        self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({'workers': 6}),))
        self.assertEqual({key: fleet.limits(self.db)[key] for key in ('model', 'integration_model')},
                         {'model': 5, 'integration_model': 1})
        self.reserve('review', {'model': 1, 'astra': 1}, background=True)
        for index in range(4):
            self.reserve(f'editor-{index}', {'model': 1})
        with self.assertRaisesRegex(ValueError, r'capacity is occupied: model 5/5$'):
            self.reserve('editor-5', {'model': 1})
        turn = {**fleet.INTEGRATOR_MODEL, 'astra': 1, 'validator': 1, 'integration': 1}
        self.assertEqual(fleet.shortages(self.db, turn), {})
        self.reserve('integrator', turn)
        # One turn at a time: a second needs the integration slot and the integrator's model slot.
        self.assertEqual(fleet.describe(fleet.shortages(self.db, turn)), 'integration 1/1, integration_model 1/1')
        self.assertEqual(fleet.usage(self.db)['integration_model'], 1)

    def test_six_legacy_model_holders_leave_the_integrator_its_slot(self):
        """Six editors and reviews reserved before the split still count, and none of them is the integrator's."""
        self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({'workers': 6}),))
        for index in range(6):
            fleet.store.record_event(self.db, fleet.ENTITY, f'legacy-{index}', 'reserved', {
                'token': f'legacy-{index}', 'owner': self.owner, 'resources': {'model': 1},
                'authority': 'owner', 'background': False})
        self.assertEqual(fleet.usage(self.db)['model'], 6)
        self.assertEqual(fleet.describe(fleet.shortages(self.db, {'model': 1})), 'model 6/5')
        self.reserve('integrator', {**fleet.INTEGRATOR_MODEL, 'validator': 1, 'integration': 1})
        self.assertEqual({key: fleet.usage(self.db)[key] for key in ('model', 'integration_model')},
                         {'model': 6, 'integration_model': 1})

    def test_holds_name_each_short_resource(self):
        self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({'workers': 12}),))
        for index in range(fleet.DEFAULTS['astra'] - 1):
            self.reserve(f'background-{index}', {'model': 1, 'astra': 1}, background=True)
        self.assertEqual(fleet.describe(fleet.shortages(self.db, {'model': 1, 'astra': 1}, background=True)),
                         'astra 4/4 (background)')
        self.assertEqual(fleet.shortages(self.db, {'model': 1, 'astra': 1}), {})
        self.reserve('build', {'integration': 1})
        self.assertEqual(fleet.shortages(self.db, {'integration': 1, 'validator': 1}),
                         {'integration': {'used': 1, 'limit': 1}})
        # Large-model slots ride on a model slot of either kind; never on none.
        with self.assertRaisesRegex(ValueError, 'invalid'):
            self.reserve('astra-alone', {'astra': 1, 'validator': 1})

    def test_class_editors_hold_build_slots_outside_the_model_limit(self):
        self.assertEqual(fleet.limits(self.db)['class'], fleet.CLASS_EDITORS)
        for index in range(fleet.CLASS_EDITORS):
            self.reserve(f'class-{index}', {'class': 1})
        self.assertFalse(fleet.available(self.db, {'class': 1}))
        with self.assertRaisesRegex(ValueError, 'capacity'):
            self.reserve('class-more', {'class': 1})
        usage = fleet.usage(self.db)
        self.assertEqual((usage['class'], usage['model']), (fleet.CLASS_EDITORS, 0))
        self.assertTrue(fleet.available(self.db, {'model': 1}))
        self.db.execute("UPDATE canary_runs SET config_json=?",
                        (json.dumps({'fleet_limits': {'class': fleet.CLASS_EDITORS + 1}}),))
        with self.assertRaises(ValueError):
            fleet.limits(self.db)

    def test_owner_authority_and_configuration_are_bounded(self):
        self.db.execute('BEGIN IMMEDIATE')
        with self.assertRaises(ValueError):
            fleet.reserve(self.db, 'one', self.owner, {'model': 1}, authority='stale')
        with self.assertRaises(ValueError):
            self.reserve(resources={'astra': 1})
        self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({'fleet_limits': {'model': 13}}),))
        with self.assertRaises(ValueError):
            self.reserve()

    def test_retained_token_does_not_expire(self):
        self.reserve()
        self.db.execute("UPDATE events SET created_at='2000-01-01'")
        self.assertEqual(fleet.usage(self.db)['model'], 1)

    def test_actual_build_start_rechecks_resource_inside_transaction(self):
        from test_card_agent_epoch_build import builder
        self.reserve('build', {'integration': 1})
        self.db.commit()
        with patch.object(builder.store, 'connect', return_value=self.db), \
                patch.object(builder.store, 'create_schema'), \
                patch.object(builder, 'require_lane_epoch', side_effect=AssertionError('must not start')):
            with self.assertRaisesRegex(ValueError, 'integration slot'):
                builder.start_build(Path('/unused'), {'id': 'epoch'}, [], 'branch', Path('/unused'), 'executor')

    def test_scope_maintenance_cannot_bypass_global_capacity(self):
        from test_card_agent_repair_scope_proposal import ScopeProposalTests, bridge
        fixture = ScopeProposalTests()
        self.addCleanup(fixture.doCleanups)
        fixture.setUp()
        plan, _ = fixture.proposal()
        before = fixture.snapshot()
        with patch.object(fleet, 'available', return_value=False) as check:
            value = bridge.dispatch(fixture.db, fixture.root / 'artifacts',
                {'operation': 'claim', 'worker': 'maintenance-astra', 'scope_proposal': plan['job_id']})
        self.assertIsNone(value)
        self.assertEqual(fixture.snapshot(), before)
        self.assertEqual(check.call_args.args[1], {'model': 1, 'astra': 1})

    def test_concurrent_reservations_share_one_transactional_limit(self):
        self.db.execute("UPDATE canary_runs SET config_json='{\"workers\":1}'")
        self.db.commit()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'queue.db'
            target = sqlite3.connect(path)
            self.db.backup(target)
            target.close()
            barrier = threading.Barrier(2)
            def claim(token):
                db = sqlite3.connect(path)
                try:
                    barrier.wait()
                    with db:
                        db.execute('BEGIN IMMEDIATE')
                        fleet.reserve(db, token, self.owner, {'model': 1}, authority='owner')
                    return True
                except ValueError:
                    return False
                finally:
                    db.close()
            with ThreadPoolExecutor(2) as pool:
                self.assertEqual(sorted(pool.map(claim, ['one', 'two'])), [False, True])


if __name__ == '__main__':
    unittest.main()
