"""A round nobody started is retargeted when main moves; a running round finishes and supersedes at its submission."""

from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest.mock import patch
import uuid

import card_agent_baseline as baseline
import card_agent_conversion_drift as drift
import card_agent_integrator_cases_only as cases_only
import card_agent_integrator_checkpoint as checkpoint
import card_agent_integrator_lanes as lanes
import card_agent_integrator_lease as lease
import card_agent_integrator_preflight as preflight
import card_agent_integrator_resources as resources
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_retarget as retarget
import test_card_agent_conversion_drift as drift_fixtures
import test_card_agent_integrator_cases_only as cases_fixtures
import test_card_agent_integrator_lanes as lane_fixtures
import test_card_agent_optimistic_integrator as fixtures


class PendingRetargetTests(unittest.TestCase):
    """The serial coordinator with one model packet: its batch merges cleanly and waits for the worker."""

    def setUp(self):
        self.f = fixtures.Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        job = self.f.job()
        staging.admit(self.f.db, job)
        self.f.candidate(job, 'helper_a\n')

    def tick(self):
        return integrator.tick(self.config)

    def row(self, batch):
        with closing(staging.connect(self.f.db)) as db:
            return dict(db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone())

    def claim(self, request):
        """What a worker's turn leaves in the history when it reserves the round (resources.acquire)."""
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, retarget.CLAIMED, {'status': 'reserved', 'intent': {
                'request': {'batch': request['batch'], 'round': request['round']}}})

    def test_a_waiting_request_is_retargeted_when_main_moves_and_the_worker_never_runs_it(self):
        self.assertEqual(self.tick()['status'], 'requested')
        request = integrator.next_request(self.config)
        batch = request['batch']
        self.assertEqual(self.tick()['status'], 'waiting-for-integrator')
        main = self.f.advance_main()
        result = self.tick()
        self.assertEqual((result['retargeted_from'], result['withdrawn_round'], result['status'], result['cause']),
                         (batch, 1, 'requested', 'merge'))
        successor = result['batch']
        self.assertEqual(self.f.status(batch), 'target-superseded')
        manifest = json.loads(self.row(successor)['manifest'])
        amendment = manifest[retarget.KEY]
        self.assertEqual(manifest['target'], main)
        self.assertEqual(amendment[retarget.REQUEST], {'round': 1, 'head': request['head'], 'cause': 'merge'})
        self.assertEqual((amendment['prior_commit'], 'carried' in amendment), (None, False))
        self.assertIn(f'main moved from {self.f.base} to {main} before integration round 1 started', amendment['reason'])
        withdrawn = self.f.events(retarget.WITHDRAWN)
        self.assertEqual([{key: value[key] for key in ('batch', 'round', 'head', 'previous_target', 'target', 'successor')}
                          for value in withdrawn],
                         [{'batch': batch, 'round': 1, 'head': request['head'], 'previous_target': self.f.base,
                           'target': main, 'successor': successor}])
        # The worker is offered the successor's round on the new main, never the withdrawn one.
        offered = integrator.next_request(self.config)
        self.assertEqual((offered['batch'], offered['round'], offered['target'], offered['continuation_batches'],
                          offered['feedback']), (successor, 1, main, [batch], None))
        for commit in [main, *request['candidates']]:
            baseline.ancestor(self.f.repo, commit, offered['head'])
        config = integrator.configuration(self.config)
        with closing(staging.connect(self.f.db)) as db:
            self.assertIsNone(integrator.open_request(db, batch))
            # A worker that fetched the withdrawn request before the tick cannot reserve its turn.
            with self.assertRaisesRegex(ValueError, 'no longer has an active integration request'):
                preflight.require_request(config, db, request)
            self.assertEqual(retarget.require_history(db, manifest), [successor, batch])
        self.assertEqual(self.tick()['status'], 'waiting-for-integrator')
        commit, report = self.f.resolve(offered, 'integrated on the new main\n')
        self.assertEqual(integrator.submit(self.config, successor, 1, commit, report)['status'], 'sealed')
        self.assertEqual(self.f.status(successor), 'review-required')

    def checkpointed(self):
        """A round that started before the landing: claimed, so it finishes, and retains its checkpoint."""
        self.tick()
        request = integrator.next_request(self.config)
        self.claim(request)
        main = self.f.advance_main()
        self.assertEqual(self.tick()['status'], 'waiting-for-integrator')
        self.assertEqual(self.f.events(retarget.WITHDRAWN), [])
        self.assertEqual(self.f.status(request['batch']), 'merging')
        commit, _ = self.f.resolve(request, 'the running round\n')
        reply = {'continue_on_main': main, 'reason': 'Retain the repair across the landing.'}
        retained = checkpoint.retain(self.config, request['batch'], request['round'], commit, reply)
        self.assertEqual(retained['status'], 'checkpointed')
        return request, commit, retained

    def test_a_claimed_round_finishes_and_is_superseded_at_its_submission(self):
        request, commit, retained = self.checkpointed()
        result = self.tick()
        self.assertEqual((result['retargeted_from'], result['continued_checkpoint']),
                         (request['batch'], retained['checkpoint_digest']))
        successor = integrator.next_request(self.config)
        amendment = successor['manifest'][retarget.KEY]
        self.assertEqual(amendment['prior_checkpoint_digest'], retained['checkpoint_digest'])
        self.assertNotIn(retarget.REQUEST, amendment)
        self.assertEqual(self.f.events(retarget.WITHDRAWN), [])
        baseline.ancestor(self.f.repo, commit, successor['head'])

    def test_a_withdrawn_checkpoint_continuation_keeps_the_checkpoint(self):
        request, commit, retained = self.checkpointed()
        self.tick()
        first = integrator.next_request(self.config)
        self.assertIn('unverified local checkpoint', first['feedback'])
        newest = self.f.advance_main('a second landing\n')
        result = self.tick()
        self.assertEqual((result['retargeted_from'], result['withdrawn_round'], result['status']),
                         (first['batch'], 1, 'requested'))
        second = integrator.next_request(self.config)
        amendment = second['manifest'][retarget.KEY]
        self.assertEqual((amendment['prior_checkpoint_digest'], amendment['prior_commit'], amendment['carried']),
                         (retained['checkpoint_digest'], commit, {'batch': request['batch'], 'target': self.f.base}))
        self.assertEqual(amendment[retarget.REQUEST], {'round': 1, 'head': first['head'], 'cause': 'merge'})
        self.assertEqual((second['batch'], second['target'], second['continuation_batches']),
                         (result['batch'], newest, [first['batch'], request['batch']]))
        baseline.ancestor(self.f.repo, commit, second['head'])
        self.assertIn('unverified local checkpoint', second['feedback'])
        self.assertIn('retargeted this batch', second['feedback'])
        self.assertEqual(cases_only.ineligible(self.f.repo, second['manifest']),
                         'the batch continues an unverified model checkpoint')
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(retarget.require_history(db, second['manifest']),
                             [second['batch'], first['batch'], request['batch']])
        sealed_commit, report = self.f.resolve(second, 'continued on the newest main\n')
        self.assertEqual(integrator.submit(self.config, second['batch'], 1, sealed_commit, report)['status'], 'sealed')

    def test_a_withdrawn_repair_round_carries_the_sealed_proposal_and_its_feedback(self):
        self.tick()
        request = integrator.next_request(self.config)
        commit, report = self.f.resolve(request, 'the sealed proposal\n')
        self.assertEqual(integrator.submit(self.config, request['batch'], 1, commit, report)['status'], 'sealed')
        receipt = json.loads(self.row(request['batch'])['receipt'])
        patches = fixtures.failing_validation()
        with patches[0], patches[1], patches[2]:
            self.assertEqual(self.tick()['status'], 'validation-failed')
        reopened = self.tick()
        self.assertEqual((reopened['status'], reopened['round'], reopened['cause']), ('requested', 2, 'validation'))
        main = self.f.advance_main()
        result = self.tick()
        self.assertEqual((result['retargeted_from'], result['withdrawn_round'], result['status'], result['cause']),
                         (request['batch'], 2, 'requested', 'validation'))
        successor = integrator.next_request(self.config)
        amendment = successor['manifest'][retarget.KEY]
        self.assertEqual((amendment['prior_commit'], amendment['prior_receipt_digest'], amendment['carried']),
                         (commit, staging.digest(receipt), {'batch': request['batch'], 'target': self.f.base}))
        self.assertEqual(amendment[retarget.REQUEST]['cause'], 'validation')
        self.assertEqual((successor['round'], successor['cause'], successor['target']), (1, 'validation', main))
        self.assertIn('clippy: name too similar', successor['feedback'])
        self.assertIn('retargeted this batch', successor['feedback'])
        baseline.ancestor(self.f.repo, commit, successor['head'])
        self.assertIsNone(self.row(successor['batch'])['receipt'])
        self.assertEqual(self.f.events('consolidation-reopened')[-1]['batch'], request['batch'])

    def test_a_paused_staging_holds_the_retarget(self):
        self.tick()
        request = integrator.next_request(self.config)
        self.f.advance_main()
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        held = self.tick()
        self.assertEqual(held['status'], 'held', held)
        self.assertIn('pause', held['reason'])
        self.assertEqual(self.f.events(retarget.WITHDRAWN), [])
        self.assertEqual(self.f.status(request['batch']), 'merging')
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=0')
        self.assertEqual(self.tick()['retargeted_from'], request['batch'])
        self.assertEqual(self.f.events(integrator.FAILED), [])

    def test_the_lineage_proof_refuses_a_changed_withdrawal(self):
        self.tick()
        request = integrator.next_request(self.config)
        self.f.advance_main()
        successor = self.tick()['batch']
        manifest = json.loads(self.row(successor)['manifest'])
        with closing(staging.connect(self.f.db)) as db, db:
            retarget.require_history(db, manifest)
            changed = copy.deepcopy(manifest)
            changed[retarget.KEY]['prior_commit'] = request['head']
            with self.assertRaises(ValueError):
                retarget.require_history(db, changed)
            staging.record(db, retarget.CLAIMED, {'intent': {'request': {'batch': request['batch'], 'round': 1}}})
            with self.assertRaisesRegex(ValueError, 'withdrawn-round'):
                retarget.require_history(db, manifest)
            db.execute('DELETE FROM history WHERE kind IN (?,?)', (retarget.CLAIMED, retarget.WITHDRAWN))
            with self.assertRaisesRegex(ValueError, 'withdrawn-round'):
                retarget.require_history(db, manifest)

    def test_an_unmetered_turn_claims_its_round_and_the_coordinator_waits(self):
        self.tick()
        request = integrator.next_request(self.config)
        bindings = lane_fixtures.tools()['lease']
        intent = {'contract': resources.CONTRACT, 'token': 'integrator-' + uuid.uuid4().hex, 'stage': 'integrator',
                  'request': lease.request_binding(request), 'host': 'worker.test', 'executor': 'a' * 40,
                  'tooling_input_digest': bindings['input_digest'], 'backend': 'codex', 'model': 'gpt-6-astra'}
        with patch.object(resources, 'binding', return_value=bindings):
            reserved = resources.acquire(self.config, intent)
            self.assertEqual(reserved['status'], 'unmetered')
            # The turn's own full check rechecks the reservation; that claims nothing more.
            resources.require_parent(self.config, reserved)
            # A standalone preflight-stage lease (a full check outside a turn) is not a claim and writes nothing.
            standalone = resources.acquire(self.config, {**intent, 'token': 'integrator-' + uuid.uuid4().hex,
                                                         'stage': 'preflight'})
            self.assertEqual(standalone['status'], 'unmetered')
        with closing(staging.connect(self.f.db)) as db:
            self.assertTrue(retarget.claimed(db, request['batch'], request['round']))
        self.assertEqual([value['intent']['stage'] for value in self.f.events(retarget.CLAIMED)], ['integrator'])
        self.f.advance_main()
        self.assertEqual(self.tick()['status'], 'waiting-for-integrator')
        self.assertEqual(self.f.events(retarget.WITHDRAWN), [])


class DriftTests(unittest.TestCase):
    def setUp(self):
        self.f = drift_fixtures.Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        self.alpha, self.conversion = self.f.job(), drift_fixtures.conversion_job(self.f.base)
        for job in (self.alpha, self.conversion):
            staging.admit(self.f.db, job)
        self.f.candidate(self.alpha, 'helper_a\n')
        self.f.conversion_candidate(self.conversion)

    def test_a_drifted_conversion_dissolves_the_waiting_batch_through_the_predictor(self):
        self.assertEqual(integrator.tick(self.config)['status'], 'requested')
        request = integrator.next_request(self.config)
        target = self.f.advance_main({drift_fixtures.TITLE: drift_fixtures.NEW_TITLE + '\n'})
        result = integrator.tick(self.config)
        self.assertEqual((result['status'], result['cause'], result['batch'], result['target'], result['withdrawn_round']),
                         ('dissolved', drift.CAUSE, request['batch'], target, 1))
        self.assertEqual((result['released'], result['kept']), ([self.conversion['job_id']], [self.alpha['job_id']]))
        self.assertEqual(self.f.batch(request['batch'])[0], 'dissolved')
        self.assertEqual(self.f.events(retarget.EVENT), [])
        self.assertEqual(self.f.events(retarget.WITHDRAWN), [])
        following = integrator.tick(self.config)
        self.assertEqual((following['status'], following['frozen']), ('requested', [self.alpha['job_id']]))
        self.assertEqual(self.f.batch(following['batch'])[1]['target'], target)


class CasesOnlyRoundTests(unittest.TestCase):
    """The serial coordinator's own no-model round, with the checks replaced and main moved from inside them."""

    def setUp(self):
        self.f = cases_fixtures.Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        clean = {**lease.binding(), 'clean_inputs': True}
        for module in (lease, resources):
            self.enterContext(patch.object(module, 'binding', return_value=clean))
        self.enterContext(patch('card_agent_snapshots.materialize'))
        self.calls, self.during_narrow, self.during_full = [], None, None

    def narrow(self, root, evidence, *, timeout=5400, environment=None, base=None):
        self.calls.append('narrow')
        if self.during_narrow is not None:
            action, self.during_narrow = self.during_narrow, None
            action()
        return {'status': 'passed', 'failures': [], 'logs': []}

    def full(self, config, request, root, report, evidence, *, remote_authority=False):
        self.calls.append('full')
        if self.during_full is not None:
            action, self.during_full = self.during_full, None
            return action()
        directory = Path(evidence) / 'check-fixture'
        directory.mkdir(parents=True, exist_ok=True)
        return {'status': 'passed', 'report': report, 'directory': str(directory), 'failures': []}

    def tick(self):
        with patch.object(preflight, 'narrow', side_effect=self.narrow), patch.object(preflight, 'full', side_effect=self.full):
            return integrator.tick(self.config)

    def row(self, batch):
        with closing(staging.connect(self.f.db)) as db:
            return dict(db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone())

    def retargeted_round(self, batch, main):
        """After a seal for retarget: the next tick retargets and the successor takes another no-model round."""
        result = self.tick()
        self.assertEqual((result['retargeted_from'], result['status'], result['executor']), (batch, 'sealed', 'coordinator'))
        successor = result['batch']
        self.assertEqual(json.loads(self.row(successor)['manifest'])['target'], main)
        self.assertEqual([value['path'] for value in self.f.events(cases_only.PATH) if value['batch'] == successor],
                         ['no-model'])
        self.assertEqual(self.f.events(integrator.REQUESTED)[-1].get('executor'), 'coordinator')
        self.assertEqual(self.f.events(cases_only.FALLBACK), [])
        return successor

    def test_a_no_model_round_seals_for_retarget_when_main_moves_between_its_checks(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        moved = []
        self.during_narrow = lambda: moved.append(self.f.advance_main())
        result = self.tick()
        self.assertEqual((result['status'], result['siblings'], result['observed_main']),
                         ('sealed-for-retarget', [], moved[0]), result)
        batch = result['batch']
        self.assertEqual(self.calls, ['narrow'])
        self.assertEqual(self.f.status(batch), 'review-required')
        event = self.f.events(lanes.SEALED_FOR_RETARGET)[0]
        self.assertEqual((event['batch'], event['siblings'], event['observed_main']), (batch, [], moved[0]))
        self.retargeted_round(batch, moved[0])
        self.assertEqual(self.calls, ['narrow', 'narrow', 'full'])

    def test_a_no_model_round_whose_full_check_saw_main_move_seals_for_retarget_instead_of_the_model(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        moved = []

        def main_advanced():
            moved.append(self.f.advance_main())
            return {'status': 'held', 'failures': [], 'logs': [], 'directory': None,
                    'checkpoint_reply': {'continue_on_main': moved[0], 'reason': 'main advanced during the check'}}
        self.during_full = main_advanced
        result = self.tick()
        self.assertEqual((result['status'], result['siblings'], result['observed_main']),
                         ('sealed-for-retarget', [], moved[0]), result)
        self.assertEqual(self.calls, ['narrow', 'full'])
        self.retargeted_round(result['batch'], moved[0])
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')


class LaneTests(lane_fixtures.LaneFixture):
    def test_a_push_to_main_during_a_cases_only_round_seals_for_retarget_without_siblings(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        moved = []
        self.during_narrow = lambda: moved.append(self.f.advance_main())
        result = self.tick('cases-only')
        self.assertEqual((result['status'], result['siblings'], result['observed_main']),
                         ('sealed-for-retarget', [], moved[0]), result)
        batch = result['batch']
        result = self.tick('cases-only')
        self.assertEqual((result['retargeted_from'], result['status']), (batch, 'sealed'), result)
        reason = json.loads(self.row(result['batch'])['manifest'])[retarget.KEY]['reason']
        self.assertNotIn('published by the other lane', reason)
        settled, _ = self.run_until_settled('cases-only', result['batch'])
        self.assertEqual(settled, result['batch'])

    def test_a_waiting_model_request_is_retargeted_when_the_other_lane_publishes(self):
        self.admit_model()
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        integrator.tick(self.config)
        rows = self.lane_rows()
        model_batch, cases_batch = rows['model']['id'], rows['cases-only']['id']
        settled, _ = self.run_until_settled('cases-only', cases_batch)
        self.assertEqual(settled, cases_batch)
        main = integrator.publisher.remote_head(self.config['repo'], 'origin')
        result = self.tick('model')
        self.assertEqual((result['retargeted_from'], result['withdrawn_round'], result['status']),
                         (model_batch, 1, 'requested'), result)
        successor = result['batch']
        reconciliation = json.loads(self.row(successor)['manifest'])[retarget.KEY]
        self.assertEqual((reconciliation['previous_target'], reconciliation['target']), (self.f.base, main))
        self.assertIn(f'published by the other lane (batches {cases_batch})', reconciliation['reason'])
        self.assertEqual(self.events(retarget.WITHDRAWN, model_batch)[0]['successor'], successor)
        # The worker's round runs on the main the other lane published, so no revalidation round follows.
        request, sealed = self.worker_turn()
        self.assertEqual((request['batch'], request['target'], sealed['status']), (successor, main, 'sealed'))
        self.assertEqual(self.tick('model')['status'], 'validated')
        self.assertEqual(self.tick('model')['status'], 'settled')
        self.assertEqual(self.published, [cases_batch, successor])
        self.assertEqual([value['path'] for value in self.events(cases_only.PATH, successor)], ['model'])
        self.assertEqual(self.f.events('integration-checkpoint-retained'), [])


if __name__ == '__main__':
    unittest.main()
