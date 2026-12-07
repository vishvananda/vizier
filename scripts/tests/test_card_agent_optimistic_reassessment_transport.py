from contextlib import closing
import copy
import json
import os
import unittest
from unittest.mock import patch
from concurrent.futures import ThreadPoolExecutor
import threading

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_reassessment_transport as transport
import card_agent_optimistic_reassessment_receipt as receipt
import card_agent_profiles as profiles
import card_agent_store as store
import card_agent_usage as usage
import test_card_agent_optimistic_reassessment as fixtures


class TransportTests(unittest.TestCase):
    refresh = fixtures.ReassessmentTests.refresh
    result = fixtures.ReassessmentTests.result

    def setUp(self):
        fixtures.ReassessmentTests.setUp(self)
        self.plan = transport.reassessment.plan(self.original, self.approval)
        self.owner = self.original['approval']['owner']
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO artifacts VALUES('review','application/json',2,'file:///test','old')")
            db.execute("INSERT INTO workflow_reviews VALUES('review',?,?,'review','approved','{}','old','old')", (self.base, self.base))
            db.execute("INSERT INTO canary_runs VALUES('authority','running','review',?,?,10,0,?,NULL,NULL,'old','old',NULL)",
                       # Three workers: two shared model slots beside the integrator's own.
                       (self.base, self.base, json.dumps({'workers': 3, 'validators': 1, 'fleet_limits': {'astra': 2}})))
            db.execute("UPDATE queue_control SET lease_authority='authority'")
        self.budget = {'plan_digest': self.plan['plan_digest'], 'authority': 'authority', 'approved_by': 'trusted operator',
                       'reason': 'one bounded new historical decision allowance', 'max_attempts': 2}
        self.runner = {'host': 'test-mac', 'platform': 'Darwin', 'pid': 1234, 'started': 'Thu Sep 10 10:00:00 2026',
                       'executor': self.plan['workflow_commit']}

    def prepare(self, attempt='a' * 32, **kwargs):
        return transport.prepare(self.original, self.plan, self.budget, attempt, **kwargs)

    def register(self, start):
        return transport.register(self.legacy, self.database, self.owner, start['attempt'], self.runner, authenticated_host='test-mac')

    def payload(self, start, failure=False):
        if failure:
            return {'receipt': None, 'failure': {'kind': 'transport', 'reason': 'capacity interrupted model execution'}, 'usage': None}
        value = {'policy': receipt.POLICY, 'job_digest': start['job_digest'], 'commit': self.plan['base'],
            'tree': self.plan['tree'], 'execution': profiles.lane_receipt('astra-supervise'),
            'wall_seconds': 1.0, 'prompt_sha256': receipt.PROMPT_SHA256,
            'workflow_commit': self.plan['workflow_commit'], 'result': self.result(self.plan)}
        return {'receipt': value, 'failure': None, 'usage': None}

    def telemetry(self, start):
        attempt = start['attempt']
        counts = {**dict.fromkeys(usage.TOKENS, 0), 'input_tokens': 3000, 'output_tokens': 1000}
        return {'contract': 'card-agent-usage-v1', 'thread_id': '-'.join((attempt[:8], attempt[8:12], attempt[12:16], attempt[16:20], attempt[20:])),
            'source_sha256': staging.digest(attempt), 'source': usage.CLAUDE_SOURCE,
            'price_version': usage.CLAUDE_PRICE_VERSION, 'price_source': usage.CLAUDE_PRICE_SOURCE,
            'basis': usage.CLAUDE_BASIS,
            'status': 'recorded', **counts, 'estimated_usd': 0.08, 'unpriced_requests': 0,
            'models': [{'model': 'claude-opus-5', 'reasoning_effort': 'high', **counts,
                        'estimated_usd': 0.08, 'requests': 1}]}

    def proof(self, start, payload, stopped=True):
        return {'contract': receipt.ATTESTATION, 'attempt': start['attempt'], 'job_digest': start['job_digest'],
            'runner': self.runner, 'payload_digest': staging.digest(payload), 'token': start['reservation']['token'],
            'owner': start['reservation']['owner'], 'stopped': stopped, 'no_child_started': False,
            'groups': [{'pgid': 4321, 'stopped': stopped, 'evidence': 'owned process-group census: no live members' if stopped else 'cleanup unknown'}]}

    def finish(self, start, payload=None, proof=None):
        payload = payload or self.payload(start)
        return transport.finish(self.legacy, self.database, self.owner, start['attempt'], payload,
                                proof or self.proof(start, payload), authenticated_host='test-mac')

    def status(self):
        return transport.status(self.legacy, self.owner)

    def test_exact_prepare_register_accept_replay_never_admits_or_restarts(self):
        first = self.prepare()
        self.assertTrue(first['reservation']['background'])
        self.assertEqual(self.prepare()['status'], 'already-prepared')
        self.assertFalse(self.prepare()['model_start_authorized'])
        self.assertTrue(self.register(first)['model_start_authorized'])
        self.assertFalse(self.register(first)['model_start_authorized'])
        value = self.finish(first)
        self.assertEqual(value['status'], 'proposal-validated')
        self.assertEqual(value, self.finish(first))
        self.assertFalse(value['admission_authorized'])
        self.assertEqual(self.status()['consumed_attempts'], 1)
        self.assertEqual(self.status()['usage']['unknown_attempts'], 1)
        with closing(staging.connect(self.database)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM packets').fetchone()[0], 0)
        with closing(store.connect(self.legacy)) as db:
            self.assertEqual(fleet.active(db), [])
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0], 0)

    def test_pause_and_capacity_held_do_not_charge_attempt_or_approval(self):
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE queue_control SET leasing_paused=1')
        self.assertEqual(self.prepare()['status'], 'held')
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            db.execute('UPDATE queue_control SET leasing_paused=0')
            fleet.reserve(db, 'occupied', {'stage': 'other', 'attempt': 'owned', 'executor': 'pinned', 'host': 'host'},
                          {'model': 1, 'astra': 1}, authority='authority')
            fleet.reserve(db, 'occupied-peer', {'stage': 'other', 'attempt': 'peer', 'executor': 'pinned', 'host': 'host'},
                          {'model': 1}, authority='authority')
        self.assertEqual(self.prepare()['status'], 'held')
        self.assertEqual(self.status()['consumed_attempts'], 0)

    def test_astra_background_limit_does_not_gate_opus_reassessment(self):
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id='authority'").fetchone()[0])
            config['workers'] = 12
            db.execute("UPDATE canary_runs SET config_json=? WHERE id='authority'", (json.dumps(config),))
            # One background Astra reservation consumes the noncritical Astra
            # allowance at this fixture's limit of two while model capacity remains.
            for index in range(1):
                fleet.reserve(db, f'astra-{index}',
                    {'stage': 'other', 'attempt': f'astra-{index}', 'executor': 'pinned', 'host': 'host'},
                    {'model': 1, 'astra': 1}, authority='authority', background=True)
        self.assertEqual(self.prepare()['status'], 'prepared')

    def test_legacy_start_commit_mirror_crash_resumes_exact_budget(self):
        with patch.object(transport, 'mirror', side_effect=RuntimeError('mirror interrupted')):
            with self.assertRaises(RuntimeError):
                self.prepare()
        self.assertEqual(self.status()['consumed_attempts'], 1)
        with patch.object(fleet, 'reserve', side_effect=AssertionError('no second reservation')):
            start = self.prepare()
        self.assertEqual(start['status'], 'already-prepared')
        self.assertEqual(self.register(start)['status'], 'registered')

    def test_terminal_and_release_commit_mirror_crash_exact_recovery(self):
        start = self.prepare()
        self.register(start)
        with patch.object(transport, 'mirror', side_effect=RuntimeError('terminal mirror interrupted')):
            with self.assertRaises(RuntimeError):
                self.finish(start)
        self.assertTrue(self.status()['attempts'][0]['released'])
        with patch.object(fleet, 'release', side_effect=AssertionError('no second release')):
            self.assertEqual(self.finish(start)['status'], 'proposal-validated')

    def test_wrong_attribution_and_forged_attestations_leave_attempt_pending(self):
        start = self.prepare()
        self.register(start)
        original = self.payload(start)
        for key, value in (('tree', 'f' * 40), ('workflow_commit', 'f' * 40), ('job_digest', 'f' * 64)):
            payload = copy.deepcopy(original)
            payload['receipt'][key] = value
            with self.assertRaises(ValueError):
                self.finish(start, payload)
        for mutate in (lambda p: p.update(token='other'), lambda p: p.update(attempt='b' * 32),
                       lambda p: p.update(payload_digest='f' * 64), lambda p: p['runner'].update(pid=9999),
                       lambda p: p['groups'][0].update(stopped=False)):
            proof = copy.deepcopy(self.proof(start, original))
            mutate(proof)
            with self.assertRaises(ValueError):
                self.finish(start, original, proof)
        self.assertIsNone(self.status()['attempts'][0]['terminal'])

    def test_unknown_cleanup_retains_token_retry_waits_then_keeps_old_attempt(self):
        start = self.prepare()
        self.register(start)
        payload = self.payload(start, failure=True)
        payload['usage'] = self.telemetry(start)
        self.finish(start, payload, self.proof(start, payload, stopped=False))
        self.assertFalse(self.status()['attempts'][0]['released'])
        self.assertEqual(self.prepare('b' * 32, retry_reason='transport restored')['status'], 'held')
        transport.complete_resource(self.legacy, self.database, self.owner, start['attempt'], self.proof(start, payload), authenticated_host='test-mac')
        second = self.prepare('b' * 32, retry_reason='transport restored')
        self.assertEqual(second['number'], 2)
        self.assertNotEqual(second['job_digest'], start['job_digest'])
        self.register(second)
        second_payload = self.payload(second, failure=True)
        second_payload['usage'] = self.telemetry(second)
        self.finish(second, second_payload)
        with self.assertRaisesRegex(ValueError, 'budget exhausted'):
            self.prepare('c' * 32, retry_reason='another attempt')
        self.assertEqual(self.status()['usage']['recorded_attempts'], 2)
        self.assertEqual(self.status()['usage']['estimated_usd'], 0.16)

    def test_park_refusal_and_invalid_model_output_cannot_be_transport_retried(self):
        start = self.prepare()
        self.register(start)
        payload = self.payload(start)
        payload['receipt']['result'].update(decision='park', proposals=[])
        self.assertEqual(self.finish(start, payload)['status'], 'park')
        with self.assertRaisesRegex(ValueError, 'semantically terminal'):
            self.prepare('b' * 32, retry_reason='please reconsider')
        changed = self.payload(start, failure=True)
        with self.assertRaisesRegex(ValueError, 'cannot be replaced'):
            self.finish(start, changed)

    def test_registration_requires_authenticated_host_and_executor_but_not_a_pinned_platform(self):
        start = self.prepare()
        for change in ({'executor': 'f' * 40}, {'host': 'other-host'}):
            with self.assertRaises(ValueError):
                transport.register(self.legacy, self.database, self.owner, start['attempt'], {**self.runner, **change}, authenticated_host='test-mac')
        transport.register(self.legacy, self.database, self.owner, start['attempt'],
                           {**self.runner, 'platform': 'Linux'}, authenticated_host='test-mac')
        with self.assertRaises(ValueError):
            transport.finish(self.legacy, self.database, self.owner, start['attempt'],
                             self.payload(start), self.proof(start, self.payload(start)),
                             authenticated_host='other-host')

    def test_approval_cannot_reset_budget_under_new_owner(self):
        self.prepare()
        changed = {**self.budget, 'max_attempts': 3}
        with self.assertRaisesRegex(ValueError, 'immutable'):
            transport.prepare(self.original, self.plan, changed, 'b' * 32)
        original = copy.deepcopy(self.original)
        original['approval']['owner'] = 'optimistic-canary-new-decision-owner'
        original['plan_digest'] = staging.digest({k: v for k, v in original.items() if k != 'plan_digest'})
        plan = transport.reassessment.plan(original, {**self.approval, 'transfer_plan_digest': original['plan_digest']})
        with self.assertRaisesRegex(ValueError, 'historical Oracle decision budget'):
            transport.prepare(original, plan, {**self.budget, 'plan_digest': plan['plan_digest']}, 'b' * 32)

    def test_local_attestor_reprobes_groups_not_caller_stopped_flags(self):
        start = self.prepare()
        payload = self.payload(start)
        with patch.object(receipt, 'identity', return_value=self.runner), patch.object(receipt, 'inspect_group',
                return_value={'pgid': 4321, 'stopped': False, 'evidence': 'live members'}) as inspect:
            proof = receipt.attest(start, payload, [{'pgid': 4321, 'stopped': True}])
        inspect.assert_called_once_with(4321)
        self.assertFalse(proof['stopped'])

    def test_execution_failure_with_confirmed_stopped_groups_can_release(self):
        start = self.prepare()
        self.register(start)
        payload = self.payload(start, failure=True)
        with patch.object(receipt, 'identity', return_value=self.runner), patch.object(receipt, 'inspect_group',
                return_value={'pgid': 4321, 'stopped': True, 'evidence': 'owned process-group census: no live members'}):
            proof = receipt.attest(start, payload, [{'pgid': 4321}], error=RuntimeError('model failed'))
        self.assertTrue(proof['stopped'])
        self.finish(start, payload, proof)
        self.assertTrue(self.status()['attempts'][0]['released'])

    def test_exact_prompt_timeout_usage_and_observed_model_start_are_required(self):
        start = self.prepare()
        self.register(start)
        for key, value in (('timeout_seconds', 10), ('prompt', 'other-prompt'), ('model', 'other-model')):
            payload = self.payload(start)
            payload['receipt']['execution'][key] = value
            with self.assertRaises(ValueError):
                self.finish(start, payload)
        payload = self.payload(start)
        proof = self.proof(start, payload)
        proof.update(groups=[], no_child_started=True)
        with self.assertRaisesRegex(ValueError, 'observed model process'):
            self.finish(start, payload, proof)
        telemetry = self.telemetry(start)
        telemetry['source'] = '/private/rollout/path'
        with self.assertRaises(ValueError):
            receipt.telemetry(telemetry)

    def test_receipt_is_independent_of_backend_model_host_and_usage(self):
        start = self.prepare()
        stable = profiles.lane_receipt('astra-supervise')
        binding = self.root / 'bindings.json'
        binding.write_text(json.dumps({'contract': profiles.BINDING_CONTRACT, 'bindings': {
            'astra-supervise': {'backend': 'codex', 'model': 'gpt-5.6-sol',
                'reasoning_effort': 'high', 'placement': 'ralph'}}}))
        environment = {profiles.BINDINGS_ENV: str(binding)}
        self.assertEqual(profiles.lane_receipt('astra-supervise'), stable)
        self.assertEqual(profiles.invocation('astra-supervise', environ=environment)['model'],
                         'gpt-5.6-sol')
        value = {**self.payload(start)['receipt'], 'execution': stable}
        self.assertIs(receipt.check_receipt(start, self.plan, self.runner, value), True)
        for field, changed in (('model', 'gpt-5.6-sol'), ('host', 'other-host'),
                               ('backend', 'claude'), ('usage', self.telemetry(start))):
            forged = {**value, 'execution': {**stable, field: changed}}
            with self.assertRaises(ValueError):
                receipt.check_receipt(start, self.plan, self.runner, forged)
        with self.assertRaises(ValueError):
            receipt.telemetry({**self.telemetry(start), 'price_version': usage.PRICE_VERSION})

    def test_authenticated_invalid_model_result_preserves_spend_and_rejects_retry(self):
        start = self.prepare()
        self.register(start)
        payload = self.payload(start)
        payload['usage'] = self.telemetry(start)
        payload['receipt']['result'] = {'malformed': 'model result'}
        self.assertEqual(self.finish(start, payload)['status'], 'proposal-rejected')
        self.assertEqual(self.status()['usage']['estimated_usd'], 0.08)
        with self.assertRaisesRegex(ValueError, 'semantically terminal'):
            self.prepare('b' * 32, retry_reason='try again')

    def test_cancel_unregistered_is_exact_replay_and_spends_attempt(self):
        start = self.prepare()
        value = transport.cancel_prepared(self.legacy, self.database, self.owner, start['attempt'],
                                          authority='authority', reason='never launched')
        self.assertEqual(value, transport.cancel_prepared(self.legacy, self.database, self.owner, start['attempt'],
                                                         authority='authority', reason='never launched'))
        self.assertEqual(self.status()['consumed_attempts'], 1)
        self.assertTrue(self.status()['attempts'][0]['released'])
        with self.assertRaises(ValueError):
            self.register(start)
        self.assertEqual(self.prepare('b' * 32, retry_reason='new local wrapper')['number'], 2)

    def test_registration_cancel_race_cannot_grant_and_release(self):
        start = self.prepare()
        barrier = threading.Barrier(2)
        def operation(register):
            barrier.wait()
            try:
                if register:
                    self.register(start)
                else:
                    transport.cancel_prepared(self.legacy, self.database, self.owner, start['attempt'],
                                               authority='authority', reason='cancel before grant')
                return True
            except ValueError:
                return False
        with ThreadPoolExecutor(max_workers=2) as pool:
            outcomes = list(pool.map(operation, [True, False]))
        self.assertEqual(sum(outcomes), 1)
        with closing(store.connect(self.legacy)) as db:
            rows = transport.events(db, self.owner)
            registered = transport.one(rows, 'registered', start['attempt']) is not None
            released = transport.one(rows, 'resource-released', start['attempt']) is not None
        self.assertNotEqual(registered, released)

    def test_cancel_after_registration_is_forbidden(self):
        start = self.prepare()
        self.register(start)
        with self.assertRaisesRegex(ValueError, 'registered decision'):
            transport.cancel_prepared(self.legacy, self.database, self.owner, start['attempt'],
                                       authority='authority', reason='cannot waive owner')
        self.assertFalse(self.status()['attempts'][0]['released'])

    def test_registration_rechecks_active_fleet_owner_and_current_authority(self):
        start = self.prepare()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE queue_control SET lease_authority=NULL")
        with self.assertRaisesRegex(ValueError, 'exact current authority'):
            self.register(start)
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE queue_control SET lease_authority='authority'")
            fleet.release(db, start['reservation']['token'], start['reservation']['owner'],
                          {'stopped': True, 'evidence': 'trusted operator stopped an unregistered start'})
        with self.assertRaisesRegex(ValueError, 'active exact fleet'):
            self.register(start)


if __name__ == '__main__':
    unittest.main()
