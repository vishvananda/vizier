"""Remote capacity and interruption keep one durable attempt owner."""

from contextlib import closing
import copy
import json
from pathlib import Path
import signal
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_integrator_lease as lease
import card_agent_integrator_resources as resources
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_process as process
from card_agent_process import OperationalFailure, bounded_run
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class IntegratorResourceTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.OptimisticResourceTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.f.batch('conflict')
        self.config = {'database': str(self.f.db), 'legacy_database': str(self.f.legacy),
                       'repo': str(self.f.repo), 'ledger': str(self.f.root / 'ledger'),
                       'state_dir': str(self.f.root / 'integrator')}
        manifest = {'target': self.f.base, 'packets': [
            {'job': job, 'candidate': {'commit': self.f.base}} for job in self.f.jobs]}
        self.request = {'batch': 'batch', 'round': 1, 'head': self.f.base, 'target': self.f.base,
                        'manifest_digest': staging.digest(manifest), 'manifest': manifest}
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE batches SET manifest=?', (json.dumps(manifest),))
            staging.record(db, integrator.REQUESTED, self.request)
        tested = {'commit': 'a' * 40, 'clean_inputs': True, 'input_digest': 'b' * 64}
        for module in (lease, resources):
            patcher = patch.object(module, 'binding', return_value=tested)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.intent = {'contract': resources.CONTRACT, 'token': 'integrator-' + 'c' * 32,
                       'stage': 'integrator', 'request': self.request, 'host': 'mac',
                       'executor': 'a' * 40, 'tooling_input_digest': 'b' * 64,
                       'backend': 'codex', 'model': 'gpt-6-astra'}
        self.path = self.f.root / 'local-resource.json'

    def own(self, **kwargs):
        return lease.owned(self.config, self.request, self.path, remote_authority=False, **kwargs)

    def ledger(self, **config):
        with closing(resources.store.connect(self.f.legacy)) as db, db:
            db.execute('UPDATE canary_runs SET config_json=?', (json.dumps(config),))

    def reserve(self, token, counts, owner=None, **kwargs):
        owner = owner or {'stage': f'optimistic-editor:{token}', 'attempt': token, 'executor': 'a' * 40,
                          'host': 'alpha'}
        with closing(resources.store.connect(self.f.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            return resources.fleet.reserve(db, token, owner, counts, authority='authority', **kwargs)

    def test_duplicate_acquisition_and_parent_check_do_not_allocate_more_capacity(self):
        first = resources.acquire(self.config, self.intent)
        self.assertEqual(resources.acquire(self.config, self.intent), first)
        self.assertEqual(resources.require_parent(self.config, first), first)
        self.assertEqual(len(self.f.active()), 1)
        self.assertEqual(first['reservation']['resources'],
                         {'integration_model': 1, 'astra': 1, 'validator': 1, 'integration': 1})
        preflight = {**self.intent, 'stage': 'preflight', 'token': 'integrator-' + 'd' * 32}
        held = resources.acquire(self.config, preflight)
        self.assertEqual(held['status'], 'held')
        self.assertEqual(held['reason'], 'shared fleet capacity is short of integration 1/1, validator 1/1 '
                                         '(in use/limit); nothing was started')
        with self.assertRaisesRegex(ValueError, 'not active'):
            resources.require_parent(self.config, {**first, 'intent': {**self.intent, 'token': preflight['token']}})
        self.assertEqual(len(self.f.active()), 1)

    def test_capacity_hold_reuses_its_intent_without_starting_a_model_or_round(self):
        with closing(resources.store.connect(self.f.legacy)) as db, db:
            db.execute("INSERT INTO epoch_builds VALUES('building')")
        with self.own() as result:
            self.assertEqual(result['status'], 'held')
            self.assertIn('short of integration 1/1', result['reason'])
        original = json.loads(self.path.read_text())
        self.assertEqual(original['phase'], 'intended')
        self.assertFalse(self.path.with_suffix('.groups.jsonl').exists())
        with closing(resources.store.connect(self.f.legacy)) as db, db:
            db.execute('DELETE FROM epoch_builds')
        with self.own() as result:
            self.assertEqual(result['intent'], original['intent'])
        self.assertEqual(self.f.active(), [])
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(len(integrator.payloads(db, integrator.REQUESTED, 'batch')), 1)
            self.assertEqual(integrator.payloads(db, integrator.SUBMITTED, 'batch'), [])

    def test_editors_and_reviews_filling_the_model_pool_leave_the_turn_its_slot(self):
        """2026-10-17: five editors and a packet review held all six model slots; the turn waited 17 minutes."""
        self.ledger(workers=6, validators=2)
        self.reserve('review', {'model': 1, 'astra': 1}, background=True)
        for index in range(4):
            self.reserve(f'editor-{index}', {'model': 1})
        with self.assertRaisesRegex(ValueError, 'capacity is occupied: model 5/5'):
            self.reserve('editor-5', {'model': 1})
        # A sixth reserved before the split still counts against the shared pool, not the integrator's slot.
        with closing(resources.store.connect(self.f.legacy)) as db, db:
            resources.fleet.store.record_event(db, resources.fleet.ENTITY, 'legacy-editor', 'reserved', {
                'token': 'legacy-editor', 'owner': {'stage': 'optimistic-editor:old', 'attempt': 'legacy-editor',
                                                    'executor': 'a' * 40, 'host': 'alpha'},
                'resources': {'model': 1}, 'authority': 'authority', 'background': False})
        turn = resources.acquire(self.config, self.intent)
        self.assertEqual(turn['status'], 'reserved')
        self.assertEqual(turn['reservation']['resources'],
                         {'integration_model': 1, 'astra': 1, 'validator': 1, 'integration': 1})
        # The cases-only lane's no-model lease holds a validator and its own slot beside the turn.
        cases = {**self.intent, 'stage': 'preflight', 'token': 'integrator-' + 'e' * 32,
                 'model': resources.CASES_ONLY_LEASE}
        lane = resources.acquire(self.config, cases)
        self.assertEqual(lane['reservation']['resources'], {'validator': 1, 'cases_only': 1})
        self.assertEqual(resources.require_parent(self.config, lane), lane)
        self.assertEqual(resources.require_parent(self.config, turn), turn)

    def test_holds_name_what_holds_the_turn(self):
        self.ledger(workers=6, validators=2)
        for index in range(5):
            self.reserve(f'review-{index}', {'model': 1, 'astra': 1})
        held = resources.acquire(self.config, self.intent)
        self.assertEqual(held['status'], 'held')
        self.assertEqual(held['reason'], 'shared fleet capacity is short of astra 5/5 (in use/limit); '
                                         'no model turn was started')
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        self.assertEqual(resources.acquire(self.config, self.intent)['reason'],
                         'staging is paused; no model turn was started')

    def test_a_turn_reserved_with_a_shared_model_slot_still_parents_and_releases(self):
        """A turn reserved before the integrator had its own slot survives a pin switch."""
        owner, counts = resources.identity(integrator.configuration(self.config), self.intent)
        legacy = {**{key: count for key, count in counts.items() if key != 'integration_model'}, 'model': 1}
        self.assertEqual(legacy, {'model': 1, 'astra': 1, 'validator': 1, 'integration': 1})
        first = {'status': 'reserved', 'intent': self.intent,
                 'reservation': self.reserve(self.intent['token'], legacy, owner)}
        self.assertEqual(resources.acquire(self.config, self.intent), first)
        self.assertEqual(resources.require_parent(self.config, first), first)
        proof = {'stopped': True, 'evidence': 'Mac owned group census: no live members'}
        resources.release(self.config, {'resource': first, 'quiescence': proof})
        self.assertEqual(self.f.active(), [])
        # Any other shape is not this turn's reservation.
        another = {**self.intent, 'token': 'integrator-' + 'f' * 32}
        self.reserve(another['token'], {'supervisor': 1}, {**owner, 'attempt': another['token']})
        with self.assertRaisesRegex(ValueError, 'changed or was already released'):
            resources.acquire(self.config, another)

    def test_lost_acquire_response_reuses_the_durable_nonce(self):
        invoke = lease.call
        def lose(config, verb, value, **kwargs):
            invoke(config, verb, value, **kwargs)
            raise RuntimeError('SSH response lost')
        with patch.object(lease, 'call', side_effect=lose), self.assertRaisesRegex(RuntimeError, 'response lost'):
            with self.own():
                self.fail('must not start a model without the response')
        first = self.f.active()[0]['token']
        self.assertEqual(json.loads(self.path.read_text())['phase'], 'intended')
        with self.own() as result:
            self.assertEqual(result['reservation']['token'], first)
            bounded_run([sys.executable, '-c', 'pass'], check=True)
        self.assertEqual(self.f.active(), [])
        state = json.loads(self.path.read_text())
        self.assertEqual(state['phase'], 'released')
        self.assertTrue(state['quiescence']['stopped'])
        self.assertEqual(len(json.loads(state['quiescence']['evidence'])['groups']), 1)

    def test_lost_release_response_replays_the_same_stop_evidence(self):
        invoke = lease.call
        def lose(config, verb, value, **kwargs):
            result = invoke(config, verb, value, **kwargs)
            if verb == 'release':
                raise RuntimeError('release response lost')
            return result
        with patch.object(lease, 'call', side_effect=lose), self.assertRaisesRegex(RuntimeError, 'release response lost'):
            with self.own():
                pass
        state = json.loads(self.path.read_text())
        self.assertEqual(state['phase'], 'finished')
        self.assertEqual(self.f.active(), [])
        self.assertIsNone(lease.recover_finished(self.config, self.path, remote_authority=False))
        self.assertEqual(json.loads(self.path.read_text())['quiescence'], state['quiescence'])

    def test_uncertain_cleanup_retains_ownership_and_blocks_another_turn(self):
        with self.assertRaises(OperationalFailure):
            with self.own():
                raise OperationalFailure('interrupted', ['model'], 'stop proof unavailable')
        self.assertEqual(json.loads(self.path.read_text())['phase'], 'retained')
        with self.own() as result:
            self.assertEqual(result['status'], 'held')
        self.assertEqual(len(self.f.active()), 1)

    def test_released_tokens_and_wrong_owner_or_request_cannot_authorize_preflight(self):
        resource = resources.acquire(self.config, self.intent)
        proof = {'stopped': True, 'evidence': 'Mac owned group census: no live members'}
        wrong = copy.deepcopy(resource)
        wrong['intent']['host'] = 'ralph'
        with self.assertRaisesRegex(ValueError, 'exact reservation'):
            resources.release(self.config, {'resource': wrong, 'quiescence': proof})
        with self.assertRaisesRegex(ValueError, 'quiescence evidence'):
            resources.release(self.config, {'resource': resource, 'quiescence': {**proof, 'stopped': False}})
        with self.assertRaisesRegex(ValueError, 'exact request'):
            lease.require_parent(self.config, {**self.request, 'round': 2, 'integration_resource': resource},
                                 remote_authority=False)
        resources.release(self.config, {'resource': resource, 'quiescence': proof})
        with self.assertRaisesRegex(ValueError, 'already released'):
            resources.require_parent(self.config, resource)

    def test_a_stop_request_retains_the_turn_and_refuses_another_reservation(self):
        """A unit stop killed a census tool mid-turn; that plain error must not read as a finished turn."""
        with process.stop_signals() as stopping:
            with self.assertRaises(subprocess.CalledProcessError):
                with self.own():
                    bounded_run([sys.executable, '-c', 'pass'], check=True)
                    process.request_stop(signal.SIGTERM)
                    raise subprocess.CalledProcessError(-15, ['ps'])
            state = json.loads(self.path.read_text())
            self.assertEqual(state['phase'], 'retained')
            evidence = json.loads(state['quiescence']['evidence'])
            self.assertEqual(evidence['stop_requested'], stopping())
            self.assertEqual(stopping()['signal'], 'SIGTERM')
            self.assertTrue(all(item['stopped'] for item in evidence['groups']))
            self.assertEqual(len(self.f.active()), 1)
            another = self.path.with_name('another-resource.json')
            with lease.owned(self.config, {**self.request, 'round': 2}, another, remote_authority=False) as result:
                self.assertEqual(result['status'], 'held')
                self.assertIn('stop requested', result['reason'])
            self.assertFalse(another.exists())
        self.assertEqual(len(self.f.active()), 1)

    def test_held_records_name_the_recovery_command_for_their_phase(self):
        for phase, needle in (('running', '--reason'), ('retained', '--apply')):
            lease.save(self.path, {'phase': phase, 'intent': self.intent})
            held = lease.recover_finished(self.config, self.path, remote_authority=False)
            self.assertEqual((held['status'], held['phase']), ('held', phase))
            self.assertIn('card-agent-optimistic-integrator-local.py recover', held['reason'])
            self.assertIn(needle, held['reason'])
        self.assertNotIn('--reason', held['reason'])

    def test_changed_tools_or_round_cannot_acquire_capacity(self):
        for change in ({'tooling_input_digest': 'e' * 64},
                       {'request': {**self.request, 'round': 2}}):
            with self.assertRaises(ValueError):
                resources.acquire(self.config, {**self.intent, **change})
        self.assertEqual(self.f.active(), [])


if __name__ == '__main__':
    unittest.main()
