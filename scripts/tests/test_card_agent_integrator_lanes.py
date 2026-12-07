"""A cases-only lane beside the model lane: both open, either publishes first, the other is retargeted."""

from contextlib import closing, contextmanager
import json
from pathlib import Path
import sqlite3
import threading
import time
import unittest
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_fleet_resources as fleet
import card_agent_integrator_attestation as attestation
import card_agent_integrator_cases_only as cases_only
import card_agent_integrator_characterization as refresh
import card_agent_integrator_lanes as lanes
import card_agent_integrator_lease as lease
import card_agent_integrator_preflight as preflight
import card_agent_integrator_resources as resources
import card_agent_optimistic as staging
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_publication as publication
import card_agent_optimistic_retarget as retarget
import card_agent_preflight_adoption as adoption
import card_agent_reports as reports
from test_card_agent_integrator_cases_only import EVIDENCE, BASE_ROW, Fixture, evidence, row

TOOLS = {}
BASELINE = 'policy/card-scale-behavior.json'
NORMALIZATION = ('-c', 'user.name=Vizier Card Agent', '-c', 'user.email=card-agent@vizier.invalid')


def characterization(balance='target', channel='target'):
    """A characterization baseline of two cases, each hash on its own line as the real file has it."""
    return json.dumps({'schema': 1, 'hash_domains': {}, 'cases': [
        {'cluster': 'c', 'card': card, 'case': f'compliance/cases/sets/2ED/{card.lower()}.mtg',
         'command_trace_hash': 'trace', 'event_chain_hash': event}
        for card, event in (('Balance', balance), ('Channel', channel))]}, indent=2) + '\n'


def tools():
    """The committed workflow binding, read once: it lists the whole repository."""
    if not TOOLS:
        TOOLS['lease'] = {**lease.binding(), 'clean_inputs': True}
        TOOLS['attestation'] = {**attestation.tooling_binding(), 'clean_inputs': True}
    return TOOLS


class LaneFixture(unittest.TestCase):
    """Staging with a model packet and cases-only packets, the signed preflight path and a fake publisher."""

    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        staging.set_capacity(self.f.db, 16)
        self.config = integrator.configuration({
            **self.f.config, 'parallel_lanes': True, 'adopt_preflight': True, 'require_preflight': True,
            'workflow_receipt': '/fixture-workflow-receipt.json'})
        bindings = tools()
        for module in (lease, resources):
            self.enterContext(patch.object(module, 'binding', return_value=bindings['lease']))
        for module in (attestation, adoption):
            self.enterContext(patch.object(module, 'tooling_binding', return_value=bindings['attestation']))
        self.enterContext(patch.object(integrator, 'tested_tooling', return_value=bindings['attestation']['input_digest']))
        self.enterContext(patch('card_agent_snapshots.materialize'))
        self.census, self.narrowed, self.published, self.normalizing = [], [], [], []
        self.during_narrow = None

        @contextmanager
        def observed():
            yield self.census
        self.enterContext(patch.object(cases_only, 'observe_groups', observed))
        self.enterContext(patch.object(preflight, 'narrow', side_effect=self.narrow))
        self.enterContext(patch.object(preflight, 'live_context', return_value={'fixture': 'live'}))
        self.enterContext(patch.object(preflight, 'full', side_effect=self.full))
        self.enterContext(patch.object(publication, 'publish', side_effect=self.publish))
        self.enterContext(patch.object(publication, 'settle', side_effect=self.settle))

    def narrow(self, root, evidence_dir, *, timeout=5400, environment=None, base=None, request=None, live=None):
        self.narrowed.append(staging.git(root, 'rev-parse', 'HEAD'))
        self.normalizing.append((request or {}).get('cause') if live else None)
        if self.during_narrow is not None:
            action, self.during_narrow = self.during_narrow, None
            action()
        return {'status': 'passed', 'failures': [], 'logs': []}

    def full(self, config, request, root, report, evidence_dir, *, remote_authority=False):
        """The executor's full check with only its builds replaced: a gate, logs and the live authority check."""
        directory = Path(evidence_dir).resolve() / 'check-fixture'
        directory.mkdir(parents=True, exist_ok=True)
        commit = staging.git(root, 'rev-parse', 'HEAD')
        tree = staging.git(root, 'rev-parse', 'HEAD^{tree}')
        log = directory / 'check.log'
        log.write_text('trusted normalization and validation output\n')
        gate = directory / 'gate.json'
        gate.write_text(json.dumps({'schema_version': 1, 'lane': 'required',
            'verification_lane': 'production-integration', 'failures': [], 'failed_stage': None,
            'worktree_changed': False, 'budgets_enforced': True, 'git': {'commit': commit},
            'stages': [{'name': name, 'result_code': 0} for name in sorted(baseline.STAGES)]}))
        binding = preflight.check_report(config, request, root, report)
        step = {'command': ['trusted-check'], 'log': reports.describe(log)}
        checks = [step] * (len(request['manifest']['packets']) + 2) + [
            {'command': ['scripts/verify.sh', '--report', str(gate)], 'log': reports.describe(log)}]
        result = {'contract': preflight.CONTRACT, 'check': 'full', 'status': 'passed', 'submitted': False,
                  'failures': [], 'binding': binding, 'report': report, 'logs': [reports.describe(log)],
                  'directory': str(directory), 'receipt': {
                      'commit': commit, 'tree': tree, 'manifest': request['manifest'],
                      'normalization': [{**step, 'commit': commit}] * 3, 'validation': {
                          'commit': commit, 'tree': tree, 'checks': checks, 'gate': reports.describe(gate),
                          'gate_proof': baseline.gate_proof(root, commit, gate)}}}
        (directory / 'result.json').write_text(json.dumps(result))
        self.census[:] = [{'pgid': 100 + index, 'stopped': True, 'command': entry['command'], 'evidence': 'fixture'}
                          for index, entry in enumerate([step] * 3 + checks)]
        return result

    def publish(self, database, batch, legacy, repo, ledger, *, expected_main, remote='origin'):
        """Push the validated delivery the way the publisher does, and record it."""
        self.assertEqual(integrator.publisher.remote_head(repo, remote), expected_main)
        receipt = json.loads(self.row(batch)['receipt'])
        staging.git(repo, 'push', '-q', remote, f"{receipt['commit']}:refs/heads/main")
        with closing(staging.connect(database)) as db, db:
            for kind in ('publication-intended', 'publication-completed'):
                staging.record(db, kind, {'batch': batch})
        self.published.append(batch)

    def settle(self, database, batch, legacy, repo, ledger, *, expected_main, remote='origin'):
        receipt = json.loads(self.row(batch)['receipt'])
        manifest = json.loads(self.row(batch)['manifest'])
        with closing(staging.connect(database)) as db, db:
            for packet in manifest['packets']:
                db.execute('DELETE FROM reservations WHERE packet=?', (packet['job']['job_id'],))
                db.execute("UPDATE packets SET status='released' WHERE id=?", (packet['job']['job_id'],))
            db.execute("UPDATE batches SET status='settled' WHERE id=?", (batch,))
            db.execute('UPDATE staging_config SET base=?', (receipt['commit'],))
            staging.record(db, 'batch-settled', {'batch': batch, 'next_base': receipt['commit']})
        return {'next_base': receipt['commit']}

    def row(self, batch):
        with closing(staging.connect(self.f.db)) as db:
            return dict(db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone())

    def lane_rows(self):
        with closing(staging.connect(self.f.db)) as db:
            return {lane: (dict(value) if value else None) for lane, value in lanes.rows(db).items()}

    def tick(self, lane):
        return integrator.tick(self.config, lane=lane)

    def admit_model(self, name='gamma', number=3, rows=()):
        """A packet that changes the compiler, optionally with its own rows of the set's evidence."""
        job = self.f.job(name, number)
        files = {self.f.path: f'helper for {name}\n'}
        if rows:
            job['path_grant'] = {'exact': [self.f.path, EVIDENCE], 'required': [self.f.path], 'max_changed_files': 2}
            files[EVIDENCE] = evidence(BASE_ROW, *rows)
        staging.admit(self.f.db, job)
        self.f.reviewed(job, files)
        return job

    def worker_turn(self, text='consolidated helper\n', normalized=None):
        """What the model worker does: merge, commit, run the signed full check and submit.

        `normalized` is a characterization baseline the turn's normalization re-records on its target."""
        request = integrator.next_request(self.config)
        self.assertEqual(request['kind'], 'integrate', request)
        commit, report = self.f.resolve(request, text)
        root = self.f.root / f"resolve-{request['batch']}-{request['round']}"
        if normalized is not None:
            (root / BASELINE).write_text(normalized)
            staging.git(root, 'add', BASELINE)
            staging.git(root, *NORMALIZATION, 'commit', '-qm', 'Normalize optimistic consolidation artifacts')
            commit = staging.git(root, 'rev-parse', 'HEAD')
            report = {**report, 'target': commit}
        task = {key: request[key] for key in ('batch', 'round', 'head', 'target', 'manifest_digest', 'manifest',
                                              'candidates', 'cause')}
        where = self.f.root / f"worker-{request['batch']}-{request['round']}"
        # The worker has no lane check of its own: a stale target is the coordinator's to retarget after the seal.
        with patch.object(cases_only, 'stale', return_value=None):
            signed, proof, _ = cases_only.produce(self.config, task, root, where, time.time(),
                                                  lambda root, manifest: report)
        with Path(proof['archive']['path']).open('rb') as stream:
            self.assertEqual(adoption.upload(self.config, stream)['status'], 'retained')
        return request, integrator.submit(self.config, request['batch'], request['round'], commit, signed)

    def events(self, kind, batch=None):
        return [value for value in self.f.events(kind) if batch is None or value.get('batch', value.get('id')) == batch]

    def run_until_settled(self, lane, batch, limit=8):
        """Tick one lane until `batch`'s lineage settles; returns the settled batch and each tick's result."""
        results = []
        for _ in range(limit):
            result = self.tick(lane)
            results.append(result)
            if result.get('status') == 'settled':
                return result['batch'], results
        self.fail(f'{lane} lane did not settle {batch}: {results}')


class LaneTests(LaneFixture):
    def test_both_lanes_open_a_batch_and_record_their_lane(self):
        model = self.admit_model()
        light = [self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2)]
        result = integrator.tick(self.config)
        self.assertEqual(set(result['lanes']), set(lanes.LANES))
        self.assertEqual((result['lanes']['model']['status'], result['lanes']['model']['kind']), ('requested', 'model'))
        self.assertEqual(result['lanes']['model']['frozen'], [model['job_id']])
        self.assertEqual((result['lanes']['cases-only']['status'], result['lanes']['cases-only']['kind']),
                         ('sealed', 'cases-only'))
        self.assertEqual(sorted(result['lanes']['cases-only']['frozen']), sorted(job['job_id'] for job in light))
        rows = self.lane_rows()
        self.assertEqual((rows['model']['status'], rows['cases-only']['status']), ('merging', 'review-required'))
        composed = {value['lane']: value for value in self.f.events(integrator.COMPOSED)}
        self.assertEqual((composed['model']['kind'], composed['cases-only']['kind']), ('model', 'cases-only'))
        self.assertIn('own lane', composed['model']['reason'])
        # The worker sees the model lane's request; the cases-only round never asked it for anything.
        request = integrator.next_request(self.config)
        self.assertEqual((request['kind'], request['lane'], request['batch']), ('integrate', 'model', rows['model']['id']))
        status = integrator.status(self.config)
        self.assertEqual({lane: value['active']['batch'] for lane, value in status['lanes'].items()},
                         {lane: rows[lane]['id'] for lane in lanes.LANES})
        self.assertEqual(status['active']['batch'], rows['model']['id'])
        # The cases-only lane's round held its own fleet slot, not the model lane's integration slot.
        record = json.loads((cases_only.directory(self.config, rows['cases-only']['id'], 1)
                             / 'turn-resource.json').read_text())
        self.assertEqual((record['phase'], record['intent']['model']), ('released', resources.CASES_ONLY_LEASE))
        self.assertEqual(resources.identity(self.config, record['intent'])[1], {'validator': 1, 'cases_only': 1})

    def test_cases_only_publishes_first_and_the_model_batch_revalidates_without_a_model(self):
        model = self.admit_model()
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        integrator.tick(self.config)
        cases_batch = self.lane_rows()['cases-only']['id']
        settled, _ = self.run_until_settled('cases-only', cases_batch)
        self.assertEqual(settled, cases_batch)
        main = integrator.publisher.remote_head(self.config['repo'], 'origin')
        # The model's turn runs on its frozen target: the other lane moved main, so no checkpoint is asked for.
        request, sealed = self.worker_turn()
        self.assertEqual(sealed['status'], 'sealed', sealed)
        self.assertNotEqual(request['target'], main)
        self.assertEqual(self.f.events('integration-checkpoint-retained'), [])
        result = self.tick('model')
        self.assertEqual(result['retargeted_from'], request['batch'])
        self.assertEqual((result['status'], result['executor']), ('sealed', integrator.COORDINATOR))
        successor = result['batch']
        reconciliation = json.loads(self.row(successor)['manifest'])[retarget.KEY]
        self.assertEqual((reconciliation['previous_target'], reconciliation['target']), (request['target'], main))
        self.assertIn(f'published by the other lane (batches {cases_batch})', reconciliation['reason'])
        chosen = self.events(cases_only.PATH, successor)
        self.assertEqual([value['path'] for value in chosen], ['no-model-revalidation'])
        opened = self.events(integrator.REQUESTED, successor)
        self.assertEqual([(value['cause'], value['executor']) for value in opened], [('revalidation', 'coordinator')])
        # Of the cases-only round, the model's turn and the revalidation, only the revalidation's narrow is given the
        # request and live context to normalize with: its tree holds main's copy of the batch's generated artifacts.
        self.assertEqual(self.normalizing, [None, None, 'revalidation'])
        # The prior reviewed report is kept, rebound to the merged tree, with this round's own signed preflight.
        prior_review = json.loads(self.row(request['batch'])['receipt'])['review']
        review = json.loads(self.row(successor)['receipt'])['review']
        self.assertEqual({key: value for key, value in review.items() if key not in ('target', 'manifest_digest', 'preflight')},
                         {key: value for key, value in prior_review.items() if key not in ('target', 'manifest_digest', 'preflight')})
        self.assertNotEqual(review['preflight'], prior_review['preflight'])
        self.assertEqual(self.tick('model')['status'], 'validated')
        proof = handoff.proof(self.config['database'], successor, self.config['repo'], main)
        self.assertEqual(proof['status'], 'accepted-handoff')
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(retarget.require_history(db, json.loads(self.row(successor)['manifest'])),
                             [successor, request['batch']])
        self.assertEqual(self.tick('model')['status'], 'settled')
        self.assertEqual(self.published, [cases_batch, successor])
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')
        self.assertEqual(self.row(successor)['status'], 'settled')
        staging.git(self.config['repo'], 'merge-base', '--is-ancestor', main,
                    integrator.publisher.remote_head(self.config['repo'], 'origin'))
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM packets WHERE id=?", (model['job_id'],)).fetchone()[0],
                             'released')

    def test_model_publishes_first_while_a_cases_only_round_runs_and_the_round_is_retargeted(self):
        self.admit_model()
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        self.assertEqual(self.tick('model')['status'], 'requested')
        model_batch = self.lane_rows()['model']['id']
        lock_was_free = []

        def publish_model():
            # The round's checks run without the operation lock: the worker submits and the model lane publishes.
            lock_was_free.append(True)
            request, sealed = self.worker_turn()
            self.assertEqual(sealed['status'], 'sealed', sealed)
            self.assertEqual(self.tick('model')['status'], 'validated')
            self.assertEqual(self.tick('model')['status'], 'settled')
        self.during_narrow = publish_model
        result = self.tick('cases-only')
        self.assertEqual(lock_was_free, [True])
        self.assertEqual(result['status'], 'sealed-for-retarget', result)
        self.assertEqual(result['siblings'], [model_batch])
        cases_batch = result['batch']
        self.assertEqual(self.events(lanes.SEALED_FOR_RETARGET, cases_batch)[0]['siblings'], [model_batch])
        self.assertNotIn('preflight', json.loads(self.row(cases_batch)['receipt'])['review'])
        main = integrator.publisher.remote_head(self.config['repo'], 'origin')
        # The next tick retargets and takes another no-model round on the model lane's delivery.
        result = self.tick('cases-only')
        self.assertEqual((result['retargeted_from'], result['status']), (cases_batch, 'sealed'), result)
        successor = result['batch']
        self.assertEqual(json.loads(self.row(successor)['manifest'])['target'], main)
        self.assertEqual([value['path'] for value in self.events(cases_only.PATH, successor)], ['no-model'])
        self.assertEqual(self.tick('cases-only')['status'], 'validated')
        proof = handoff.proof(self.config['database'], successor, self.config['repo'], main)
        self.assertEqual(proof['status'], 'accepted-handoff')
        self.assertEqual(self.tick('cases-only')['status'], 'settled')
        self.assertEqual(self.published, [model_batch, successor])
        self.assertEqual(self.f.events(integrator.REQUESTED)[-1].get('executor'), 'coordinator')

    def test_the_model_lane_publishes_first_once_it_is_past_its_seal(self):
        self.admit_model()
        self.tick('model')
        request, sealed = self.worker_turn()
        self.assertEqual(sealed['status'], 'sealed')
        # Sealed on the current main: the cases-only lane freezes nothing that the model lane would move.
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        held = self.tick('cases-only')
        self.assertEqual((held['status'], held['batch']), ('waiting-for-model-lane', request['batch']))
        self.assertEqual(self.lane_rows()['cases-only'], None)
        self.assertEqual(self.tick('model')['status'], 'validated')
        self.assertEqual(self.tick('cases-only')['status'], 'waiting-for-model-lane')
        self.assertEqual(self.tick('model')['status'], 'settled')
        self.assertEqual(self.tick('cases-only')['status'], 'sealed')

    def test_a_cases_only_batch_waits_at_its_handoff_while_the_model_lane_is_past_its_seal(self):
        self.admit_model()
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        integrator.tick(self.config)
        self.assertEqual(self.tick('cases-only')['status'], 'validated')
        cases_batch = self.lane_rows()['cases-only']['id']
        request, sealed = self.worker_turn()
        self.assertEqual(sealed['status'], 'sealed')
        held = self.tick('cases-only')
        self.assertEqual(held['status'], 'held')
        self.assertIn('publishes first', held['reason'])
        self.assertEqual(self.published, [])
        # A blocked model batch gives no precedence.
        integrator.block(self.config, request['batch'], 'operator investigation')
        self.assertEqual(self.tick('cases-only')['status'], 'settled')
        self.assertEqual(self.published, [cases_batch])

    def test_no_lane_publishes_while_another_publication_is_unsettled(self):
        self.admit_model()
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        integrator.tick(self.config)
        self.assertEqual(self.tick('cases-only')['status'], 'validated')
        cases_batch = self.lane_rows()['cases-only']['id']
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'publication-completed', {'batch': 'f' * 24})
            db.execute("INSERT INTO batches VALUES(?,?,'validated-handoff',?,NULL)", ('f' * 24, '{}', '/elsewhere'))
        self.assertIn('published but not settled', lanes.publication_hold(self.config, cases_batch))
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='settled' WHERE id=?", ('f' * 24,))
        self.assertIsNone(lanes.publication_hold(self.config, cases_batch))

    def test_both_lanes_add_rows_to_one_sets_evidence_and_the_forward_merge_keeps_both(self):
        self.admit_model(rows=[row(3)])
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        integrator.tick(self.config)
        cases_batch = self.lane_rows()['cases-only']['id']
        self.run_until_settled('cases-only', cases_batch)
        request, sealed = self.worker_turn()
        self.assertEqual(sealed['status'], 'sealed')
        result = self.tick('model')
        successor = result['batch']
        # The plain forward merge stopped on the set's evidence; the pre-merge kept both lanes' rows.
        self.assertEqual(self.events('merge-prepared', successor)[-1]['status'], 'conflict')
        self.assertEqual((result['status'], result.get('executor')), ('sealed', integrator.COORDINATOR), result)
        premerge = self.events(integrator.REQUESTED, successor)[0]['evidence']['premerge']
        self.assertEqual([entry['candidate'] for entry in premerge['merged']], ['retargeted proposal'])
        self.assertEqual(list(premerge['merged'][0]['evidence_rows_unioned']), [EVIDENCE])
        tree = self.row(successor)['worktree']
        self.assertEqual(staging.git(tree, 'show', 'HEAD:' + EVIDENCE) + '\n',
                         evidence(BASE_ROW, row(1), row(2), row(3)))
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')

    def test_a_conflicting_forward_merge_goes_to_a_model_round(self):
        self.admit_model()
        self.tick('model')
        request, sealed = self.worker_turn('the model lane helper\n')
        self.assertEqual(sealed['status'], 'sealed')
        # Someone else changed the same line on main: not the other lane, and not mechanical.
        self.f.advance_main('an upstream helper\n', self.f.path)
        result = self.tick('model')
        successor = result['batch']
        self.assertEqual((result['status'], result['cause']), ('requested', 'merge'), result)
        self.assertNotIn('published by the other lane', json.loads(self.row(successor)['manifest'])[retarget.KEY]['reason'])
        self.assertEqual(self.events(cases_only.FALLBACK, successor)[-1]['stage'], 'merge')
        self.assertIn(self.f.path, result['feedback'])
        task = integrator.next_request(self.config)
        self.assertEqual((task['kind'], task['batch'], task['lane']), ('integrate', successor, 'model'))

    def test_a_round_asks_for_a_checkpoint_when_main_moved_for_another_reason(self):
        self.admit_model()
        self.tick('model')
        request = integrator.next_request(self.config)
        task = {key: request[key] for key in ('batch', 'round', 'head', 'target', 'manifest_digest', 'manifest')}
        self.assertNotIn('moved_by_siblings', preflight.context(self.config, task))
        self.f.advance_main()
        live = preflight.context(self.config, task)
        self.assertNotIn('moved_by_siblings', live)
        with self.assertRaises(preflight.MainAdvanced):
            preflight.current_target(task, live)

    def test_a_cases_only_packet_starved_by_a_stuck_lane_goes_to_the_model_lane(self):
        self.f.admit_cases('alpha', 1)
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, integrator.COMPOSED, {'batch': 'elsewhere', 'kind': 'model', 'lane': 'model', 'packets': []})
        ready = self.ready()
        now = time.time() + 60
        config = {**self.config, 'max_kind_wait_seconds': 0}
        self.assertEqual(lanes.compose(ready, config, now, {integrator.CASES_ONLY: 1}, lanes.MODEL)['kind'],
                         integrator.CASES_ONLY)
        self.assertIsNone(lanes.compose(ready, self.config, now, {integrator.CASES_ONLY: 1}, lanes.MODEL)['kind'])
        # The cases-only lane takes a lone packet once it has waited max_kind_wait_seconds.
        self.assertIsNone(lanes.compose(ready, self.config, now, {}, lanes.CASES_ONLY)['kind'])
        self.assertEqual(lanes.compose(ready, config, now, {}, lanes.CASES_ONLY)['kind'], integrator.CASES_ONLY)

    def ready(self):
        with closing(staging.connect(self.f.db)) as db:
            ready = integrator.candidates(db)
        for value in ready:
            value['cases_only'] = cases_only.is_cases_only(self.config['repo'], value['candidate'])
        return ready

    def test_the_service_runs_each_lane_and_writes_each_lanes_status(self):
        result = integrator.run(self.config, once=True)
        self.assertEqual({lane: value['status'] for lane, value in result['lanes'].items()},
                         {'model': 'idle', 'cases-only': 'idle'})
        state = Path(self.config['state_dir'])
        self.assertEqual(json.loads((state / 'integrator.json').read_text())['report']['lane'], 'model')
        self.assertEqual(json.loads((state / 'integrator-cases-only.json').read_text())['report']['lane'], 'cases-only')
        self.assertEqual(set(integrator.status(self.config)['lanes']['cases-only']), {'active', 'last_tick'})

    def test_the_service_ends_when_a_lane_loop_ends(self):
        started = []

        def loop(config, lane, *, once=False, sleep=time.sleep):
            started.append(lane)
            if lane == 'cases-only':
                raise RuntimeError('lane failed')
            threading.Event().wait(5)
        with patch.object(integrator, 'loop', side_effect=loop), \
                self.assertRaisesRegex(RuntimeError, 'cases-only lane loop ended: RuntimeError: lane failed'):
            integrator.run_lanes(self.config, lanes.LANES, time.sleep)
        self.assertEqual(sorted(started), sorted(lanes.LANES))

    def test_a_lane_tick_is_exclusive(self):
        with lanes.lane_lock(self.config, 'model'):
            with self.assertRaisesRegex(ValueError, 'model lane is busy'):
                self.tick('model')
            self.assertEqual(self.tick('cases-only')['status'], 'idle')


class BaselineRestoreTests(LaneFixture):
    """A revalidation round puts back the target's characterization baseline when normalization recorded HEAD's
    on the lineage's older target; anything else keeps today's fallback.

    Batches e27057adb6 and 7620b0549c (2026-10-19) each failed the round's narrow on that baseline alone and gave
    the model a turn of an hour or more to make the restore commit narrow's finding named."""

    def setUp(self):
        super().setUp()
        (self.f.repo / BASELINE).parent.mkdir(parents=True, exist_ok=True)
        (self.f.repo / BASELINE).write_text(characterization())
        self.f.git('add', BASELINE)
        self.f.git('commit', '-qm', 'Characterization baseline')
        base = self.f.git('rev-parse', 'HEAD')
        self.f.git('push', '-q', 'origin', f'{base}:refs/heads/main')
        staging.advance_base(self.f.db, base)
        self.f.case.base = base
        self.findings = []
        # The refresh's proof boundary needs the whole probe instrumentation; full proves it, not this path.
        self.enterContext(patch.object(refresh, 'boundary'))

    def narrow(self, root, evidence_dir, *, timeout=5400, environment=None, base=None, request=None, live=None):
        """The fixture's narrow with narrow's own Git-only baseline prediction, and `findings` besides."""
        self.narrowed.append(staging.git(root, 'rev-parse', 'HEAD'))
        stale = preflight.characterization_baseline(root, base)
        failures = ([stale] if stale else []) + self.findings
        if failures:
            return {'status': 'failed', 'failures': failures, 'failed_tests': 0, 'canceled_tests': 0, 'logs': []}
        return {'status': 'passed', 'failures': [], 'logs': []}

    def sealed_on_the_old_target(self, normalized):
        """A model batch sealed with a baseline its normalization recorded; returns its request."""
        self.admit_model()
        self.tick('model')
        request, sealed = self.worker_turn(normalized=normalized)
        self.assertEqual(sealed['status'], 'sealed', sealed)
        self.narrowed.clear()
        return request

    def test_a_baseline_normalization_recorded_on_the_old_target_is_restored_and_the_round_seals(self):
        self.sealed_on_the_old_target(characterization(balance='normalized on the old target'))
        main = self.f.advance_main()
        result = self.tick('model')
        successor = result['batch']
        self.assertEqual((result['status'], result.get('executor')), ('sealed', integrator.COORDINATOR), result)
        self.assertEqual(self.events(cases_only.FALLBACK, successor), [])
        opened = self.events(integrator.REQUESTED, successor)
        self.assertEqual([value['cause'] for value in opened], ['revalidation'])
        restored = opened[0]['evidence'][cases_only.BASELINE_RESTORED]
        tree = self.row(successor)['worktree']
        self.assertEqual(staging.git(tree, 'log', '-1', '--format=%an|%s', restored),
                         'Vizier Card Agent|Restore the target characterization baseline')
        self.assertEqual(staging.git(tree, 'diff', '--name-only', f'{restored}^', restored), BASELINE)
        self.assertEqual(staging.git(tree, 'diff', '--name-only', main, restored, '--', BASELINE), '')
        # The request's head is the restore, so narrow, the signed preflight and the seal all bind it.
        self.assertEqual(opened[0]['head'], restored)
        self.assertEqual(self.narrowed, [restored])
        seal = self.events(cases_only.SEALED, successor)
        self.assertEqual((len(seal), seal[0][cases_only.BASELINE_RESTORED], seal[0]['commit']), (1, restored, restored))
        self.assertEqual(json.loads(self.row(successor)['receipt'])['commit'], restored)
        self.assertEqual(self.tick('model')['status'], 'validated')
        proof = handoff.proof(self.config['database'], successor, self.config['repo'], main)
        self.assertEqual(proof['status'], 'accepted-handoff')

    def test_another_narrow_finding_still_falls_back_on_the_restored_tree(self):
        self.sealed_on_the_old_target(characterization(balance='normalized on the old target'))
        self.f.advance_main()
        self.findings = [{'check': 'workspace-tests', 'message': 'cards::balance_redistributes'}]
        result = self.tick('model')
        successor = result['batch']
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'merge'), result)
        self.assertEqual([value['stage'] for value in self.events(cases_only.FALLBACK, successor)], ['narrow'])
        self.assertIn('balance_redistributes', result['feedback'])
        self.assertNotIn('characterization-baseline', result['feedback'])
        restored = self.events(integrator.REQUESTED, successor)[0]['evidence'][cases_only.BASELINE_RESTORED]
        self.assertEqual(self.narrowed, [restored])
        self.assertEqual(self.events(cases_only.SEALED, successor), [])
        # The model's round starts from the restored tree, with only the finding it has to fix.
        task = integrator.next_request(self.config)
        self.assertEqual((task['kind'], task['batch'], task['round'], task['head']),
                         ('integrate', successor, 2, restored))

    def test_a_baseline_a_merge_resolved_is_not_restored_and_falls_back_as_before(self):
        """Main re-recorded one case and the old target's normalization another: Git merges them into a baseline
        nobody proved, which normalization did not write, so the restore rule leaves it to narrow's finding."""
        self.sealed_on_the_old_target(characterization(balance='normalized on the old target'))
        main = self.f.advance_main(characterization(channel='re-recorded on main'), BASELINE)
        result = self.tick('model')
        successor = result['batch']
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'merge'), result)
        opened = self.events(integrator.REQUESTED, successor)
        self.assertNotIn(cases_only.BASELINE_RESTORED, opened[0]['evidence'])
        tree = self.row(successor)['worktree']
        self.assertEqual(self.narrowed, [opened[0]['head']])
        self.assertNotEqual(staging.git(tree, 'log', '-1', '--format=%s', opened[0]['head']),
                            'Restore the target characterization baseline')
        self.assertNotEqual(staging.git(tree, 'diff', '--name-only', main, opened[0]['head'], '--', BASELINE), '')
        fell = self.events(cases_only.FALLBACK, successor)
        self.assertEqual([value['stage'] for value in fell], ['narrow'])
        self.assertIn('characterization-baseline', result['feedback'])
        self.assertIn('a merge resolved it', result['feedback'])
        self.assertEqual(integrator.next_request(self.config)['head'], opened[0]['head'])


class SerialTests(LaneFixture):
    """Without `parallel_lanes` nothing about the serial integrator changes."""

    def test_the_setting_is_checked_and_defaults_off(self):
        base = {key: value for key, value in self.config.items() if key != 'parallel_lanes'}
        self.assertFalse(integrator.configuration(base)['parallel_lanes'])
        for broken in ({**base, 'parallel_lanes': 'yes'}, {**base, 'parallel_lanes': 1},
                       {**base, 'parallel_lanes': True, 'adopt_preflight': False, 'require_preflight': False}):
            with self.subTest(broken=broken), self.assertRaises(ValueError):
                integrator.configuration(broken)

    def test_the_serial_integrator_composes_without_a_lane_and_refuses_two_active_batches(self):
        config = {**self.config, 'parallel_lanes': False}
        self.admit_model()
        self.f.admit_cases('alpha', 1)
        result = integrator.tick(config)
        # One reviewed cases-only packet rides along with the model batch, as before.
        self.assertEqual((result['status'], result['kind']), ('requested', 'model'))
        self.assertEqual(len(result['frozen']), 2)
        self.assertNotIn('lane', self.f.events(integrator.COMPOSED)[-1])
        # A batch composed without a lane is the model lane's when the lanes are turned on.
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(lanes.lane_of(db, result['batch']), 'model')
        self.assertNotIn('lanes', integrator.status(config))
        with self.assertRaisesRegex(ValueError, 'need parallel_lanes'):
            integrator.tick(config, lane='model')
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("INSERT INTO batches VALUES(?,?,'frozen',?,NULL)", ('e' * 24, '{}', '/elsewhere'))
        with self.assertRaisesRegex(ValueError, 'more than one active batch'):
            integrator.tick(config)
        self.assertIsNone(lanes.publication_hold(config, 'e' * 24))
        self.assertEqual(lanes.lease_model(config, 'e' * 24, cases_only.MODEL), cases_only.MODEL)

    def test_a_serial_coordinator_round_holds_the_integration_slot(self):
        intent = {'contract': resources.CONTRACT, 'token': 'integrator-' + '0' * 32, 'stage': 'preflight',
                  'request': {'batch': 'b' * 24, 'round': 1}, 'host': 'ralph', 'executor': '0' * 40,
                  'tooling_input_digest': 'x', 'backend': 'codex', 'model': cases_only.MODEL}
        self.assertEqual(resources.identity(self.config, intent)[1], {'validator': 1, 'integration': 1})


class FleetTests(unittest.TestCase):
    def test_the_cases_only_slot_is_bounded_beside_the_integration_slot(self):
        db = sqlite3.connect(':memory:')
        db.row_factory = sqlite3.Row
        self.addCleanup(db.close)
        db.executescript('''
            CREATE TABLE events(id INTEGER PRIMARY KEY,entity_type TEXT,entity_id TEXT,event_type TEXT,payload_json TEXT,created_at TEXT);
            CREATE TABLE outbox(event_id INTEGER,status TEXT,created_at TEXT,updated_at TEXT);
            CREATE TABLE jobs(job_json TEXT,status TEXT);
            CREATE TABLE epoch_builds(status TEXT);
            CREATE TABLE queue_control(singleton INTEGER,lease_authority TEXT);
            CREATE TABLE canary_runs(id TEXT,config_json TEXT);
            INSERT INTO queue_control VALUES(1,'owner');
            INSERT INTO canary_runs VALUES('owner','{"workers":6,"validators":2}');
        ''')
        owner = dict(stage='integrator', attempt='a', executor='pinned', host='ralph')
        db.execute('BEGIN IMMEDIATE')
        fleet.reserve(db, 'model-lane', owner, {'model': 1, 'validator': 1, 'integration': 1}, authority='owner')
        fleet.reserve(db, 'cases-lane', owner, {'validator': 1, 'cases_only': 1}, authority='owner')
        self.assertEqual({key: fleet.usage(db)[key] for key in ('validator', 'integration', 'cases_only')},
                         {'validator': 2, 'integration': 1, 'cases_only': 1})
        with self.assertRaisesRegex(ValueError, 'capacity'):
            fleet.reserve(db, 'second-cases-lane', owner, {'cases_only': 1}, authority='owner')
        with self.assertRaisesRegex(ValueError, 'capacity'):
            fleet.reserve(db, 'third-build', owner, {'validator': 1, 'integration': 1}, authority='owner')
        # A slot a newer executor reserved is counted, not a failure of every later reservation.
        import card_agent_store as store
        store.record_event(db, fleet.ENTITY, 'newer', 'reserved', {
            'token': 'newer', 'owner': owner, 'resources': {'future_slot': 1}, 'authority': 'owner', 'background': False})
        self.assertEqual(fleet.usage(db)['future_slot'], 1)
        self.assertTrue(fleet.available(db, {'model': 1}, authority='owner'))


if __name__ == '__main__':
    unittest.main()
