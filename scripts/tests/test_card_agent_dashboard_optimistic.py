from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from card_agent_dashboard_optimistic import read
from test_card_agent_dashboard import server, snapshot


class OptimisticDashboardTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.database = self.root/'staging.sqlite'
        with closing(sqlite3.connect(self.database)) as db, db:
            db.executescript('''
                CREATE TABLE staging_config(policy TEXT, repo TEXT, base TEXT, capacity INTEGER, paused INTEGER);
                INSERT INTO staging_config VALUES('card-optimistic-staging-v1', '/repo', 'base', 4, 0);
                CREATE TABLE packets(id TEXT,status TEXT,job TEXT,attempt TEXT);
                CREATE TABLE batches(id TEXT,status TEXT);
                CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT);
            ''')
            db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('canary-one','running',
                json.dumps({'cards':[{'name':'Test card'}], 'prompt':'SECRET'}), str(self.root/'attempt')))
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                       (100,'editor-started',json.dumps({'job_id':'canary-one','prompt':'SECRET'})))
        self.state = self.root/'attempt/jobs/canary-one/state.json'
        self.state.parent.mkdir(parents=True)

    def test_projection_reads_elapsed_and_only_safe_state_fields(self):
        self.state.write_text(json.dumps({'stage':'editing','model':'gpt-5.6-terra',
            'prompt':'SECRET','usage':{'input_tokens':10,'output_tokens':2,'rollout':'SECRET'}}))
        with patch('card_agent_dashboard_optimistic.time.time',return_value=160):
            result = read(self.database)
        packet = result['packets'][0]
        self.assertEqual(packet['elapsed_seconds'],60)
        self.assertEqual(packet['stage'],'editing')
        self.assertEqual(packet['usage'],{'input_tokens':10,'output_tokens':2})
        self.assertNotIn('SECRET',json.dumps(result))
        self.assertNotIn(str(self.root),json.dumps(result))
        self.assertNotIn('delivered', result)
        self.assertFalse(result['paused'])

    def test_capacity_names_both_lanes_and_the_standalone_lane_rule_agrees_with_staging(self):
        import card_agent_optimistic as staging
        from card_agent_dashboard_optimistic import CASES_ONLY_CAPACITY, packet_lane
        self.assertEqual(read(self.database)['capacity'], {'model': {'retained': 1, 'capacity': 4},
                                                           'cases-only': {'retained': 0, 'capacity': 192}})
        # The reader is piped to a remote interpreter, so it repeats staging's rule; hold the two equal.
        self.assertEqual(CASES_ONLY_CAPACITY, staging.CASES_ONLY_CAPACITY)
        jobs = [{'job_id': 'tst-class-1', 'job_kind': 'parsed-consumer', 'template_generation': {}},
                {'job_id': 'corpus-ev-' + 'a' * 32, 'job_kind': 'parsed-consumer'},
                {'job_id': 'corpus-cap-' + 'b' * 32, 'job_kind': 'parsed-consumer'},
                {'job_id': 'corpus-fnd-' + 'c' * 32, 'job_kind': 'typed-foundation'},
                {'job_id': 'discovery-x', 'job_kind': 'discovery-repair'}, {'job_id': 'other-0'},
                *({'job_id': f'migration-{kind}', 'job_kind': 'migration', 'migration': {'kind': kind}}
                  for kind in ('template', 'template-unit', 'text-form', 'definition'))]
        for job in jobs:
            self.assertEqual(packet_lane(job['job_id'], job), staging.lane(job), job['job_id'])
        self.assertEqual(sum(packet_lane(job['job_id'], job) == 'cases-only' for job in jobs), 3)

    def test_a_remote_start_names_the_host_it_runs_on(self):
        """Alpha (2026-09-30) runs editors and reviewers placed on it; the page names it as their worker."""
        self.state.write_text(json.dumps({'stage': 'editing', 'model': 'gpt-6.1-sol'}))
        self.assertNotIn('host', read(self.database)['packets'][0])   # a start on this host names none
        for payload, host in (({'mode': 'remote', 'host': 'alpha', 'token': 'a' * 32}, 'alpha'),
                              ({'mode': 'remote'}, 'remote'), ({'mode': 'remote', 'host': 'bad host!'}, 'remote')):
            with closing(sqlite3.connect(self.database)) as db, db:
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (120, 'editor-started', json.dumps({'job_id': 'canary-one', **payload})))
            self.assertEqual(read(self.database)['packets'][0]['host'], host)
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='candidate'")
        self.assertNotIn('host', read(self.database)['packets'][0])   # only a running job names a worker

    def test_finished_attempt_elapsed_stops_and_missing_artifact_is_visible(self):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='parked'")
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                       (130,'editor-parked',json.dumps({'job_id':'canary-one'})))
        with patch('card_agent_dashboard_optimistic.time.time',return_value=160):
            packet = read(self.database)['packets'][0]
        self.assertEqual(packet['elapsed_seconds'],30)
        self.assertEqual(packet['artifact_status'],'not recorded')
        self.state.write_text('{partial')
        self.assertEqual(read(self.database)['packets'][0]['artifact_status'],'unavailable')

    def test_missing_database_is_never_created(self):
        missing = self.root/'missing.sqlite'
        with self.assertRaises(sqlite3.OperationalError):
            read(missing)
        self.assertFalse(missing.exists())

    def test_retired_assignment_keeps_usage_without_appearing_active(self):
        self.state.write_text(json.dumps({'stage':'editing', 'usage':{'estimated_usd':0.25}}))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released'")
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['stage'], 'retired')
        self.assertEqual(packet['usage']['estimated_usd'], 0.25)

    def test_delivered_assignment_requires_settled_history_and_keeps_usage(self):
        self.state.write_text(json.dumps({'stage':'editing', 'usage':{'estimated_usd':0.25}}))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released'")
            db.execute("INSERT INTO batches VALUES('batch','settled')")
        self.assertEqual(read(self.database)['packets'][0]['stage'], 'retired')
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                       (140,'batch-settled',json.dumps({'batch':'batch','packets':['canary-one'],
                                                     'binding':{'private':'SECRET'}})))
        result = read(self.database)
        self.assertEqual(result['packets'][0]['stage'], 'delivered')
        self.assertEqual(result['packets'][0]['usage']['estimated_usd'], 0.25)
        self.assertNotIn('SECRET',json.dumps(result))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE batches SET status='validated-handoff'")
        self.assertEqual(read(self.database)['packets'][0]['stage'], 'retired')

    def test_settlement_does_not_mark_unrelated_or_running_packets_delivered(self):
        self.state.write_text(json.dumps({'stage':'editing'}))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("INSERT INTO batches VALUES('batch','settled')")
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                       (140,'batch-settled',json.dumps({'batch':'batch','packets':['other']})))
            db.execute("UPDATE packets SET status='released'")
        self.assertEqual(read(self.database)['packets'][0]['stage'], 'retired')
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='running'")
            db.execute("UPDATE history SET payload=? WHERE kind='batch-settled'",
                       (json.dumps({'batch':'batch','packets':['canary-one']}),))
        self.assertEqual(read(self.database)['packets'][0]['stage'], 'editing')

    def test_a_landed_release_is_delivered_when_it_was_released(self):
        # 2026-10-21: release-landed retired packets an operator landed on main outside a staging batch.
        self.state.write_text(json.dumps({'stage':'editing'}))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released'")
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                       (150,'packet-released-landed',json.dumps({'job_id':'canary-one','landed':{'commit':'a'*40}})))
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['stage'], 'delivered')
        self.assertIsNotNone(packet['delivered_at'])
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE history SET payload=? WHERE kind='packet-released-landed'",
                       (json.dumps({'job_id':'other','landed':{'commit':'a'*40}}),))
        self.assertEqual(read(self.database)['packets'][0]['stage'], 'retired')

    def test_parked_runner_does_not_look_like_a_live_result_correction(self):
        self.state.write_text(json.dumps({'stage':'correcting-result'}))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='parked'")
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['stage'], 'parked')
        self.assertEqual(packet['last_stage'], 'correcting-result')

    def test_staging_failure_does_not_replace_legacy_snapshot(self):
        legacy = server.SnapshotCache(self.root/'legacy.sqlite',None,5)
        canary = server.SnapshotCache(self.database,None,5,staging=True)
        with patch.object(server,'read',return_value=snapshot()):
            legacy_result = legacy.get()
        first = canary.get()
        canary.checked = 0
        with patch.object(server,'optimistic_status',side_effect=OSError('SECRET/path')):
            failed = canary.get()
        self.assertEqual(first['data'],failed['data'])
        self.assertIsNone(legacy_result['error'])
        self.assertNotIn('SECRET',failed['error'])
        self.assertNotIn('packets',legacy_result['data'])

    def test_ssh_sends_standalone_staging_reader_to_selected_host(self):
        cache = server.SnapshotCache(Path('/remote/canary.sqlite'),'worker-host',5,staging=True)
        with patch.object(server.subprocess,'run',return_value=subprocess.CompletedProcess([],0,'{"packets":[]}','')) as run:
            self.assertEqual(cache.get()['data'],{'packets':[]})
        self.assertEqual(run.call_args.args[0][-2:],[ 'worker-host', 'nice -n 10 python3 - /remote/canary.sqlite'])
        self.assertEqual(run.call_args.kwargs['input'],server.STAGING_READER.read_text())

    def test_malformed_assignment_becomes_isolated_source_error(self):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET job='[]'")
        result = server.SnapshotCache(self.database,None,5,staging=True).get()
        self.assertIsNone(result['data'])
        self.assertIn('Refresh failed',result['error'])

    def retain_retry(self, attempt, identity='canary-one', stage='editor'):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                (120,'stage-retry',json.dumps({'stage':stage,'identity':identity,
                                             'previous':{'attempt':str(attempt)}})))

    def test_retry_usage_accumulates_unique_attempts_and_keeps_current_model(self):
        self.state.write_text(json.dumps({'model':'gpt-5.6-terra',
            'usage':{'input_tokens':10,'output_tokens':2,'estimated_usd':0.08}}))
        self.retain_retry(self.root/'attempt')
        self.retain_retry(self.root/'attempt')
        current = self.root/'retry'
        current_state = current/'jobs/canary-one/state.json'
        current_state.parent.mkdir(parents=True)
        current_state.write_text(json.dumps({'model':'gpt-6-astra',
            'usage':{'input_tokens':20,'output_tokens':4,'estimated_usd':0.12}}))
        self.retain_retry(current)
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('UPDATE packets SET attempt=?',(str(current),))
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['usage'],{'input_tokens':30,'output_tokens':6,'estimated_usd':0.2})
        self.assertEqual(packet['model'],'gpt-6-astra')
        self.assertEqual(packet['attempts'],2)
        self.assertEqual(packet['usage_coverage'],{'recorded_attempts':2,'missing_attempts':0,'priced_attempts':2,
                                                 'no_model_attempts':0})

    def test_spend_stays_with_the_model_of_the_attempt_that_incurred_it(self):
        """A candidate awaiting review has no current model; its editor spend is still Luna's."""
        self.state.write_text(json.dumps({'model':'gpt-5.6-luna',
            'usage':{'input_tokens':10,'output_tokens':2,'estimated_usd':0.08}}))
        self.retain_retry(self.root/'attempt')
        review = self.root/'review/jobs/canary-one/state.json'
        review.parent.mkdir(parents=True)
        review.write_text(json.dumps({'model':'claude-opus-5','usage':{'input_tokens':20,'output_tokens':4,
            'estimated_usd':0.5,'models':[
                {'model':'claude-opus-5','input_tokens':15,'output_tokens':3,'estimated_usd':0.45},
                {'model':'claude-haiku-4-5-20251001','input_tokens':5,'output_tokens':1,'estimated_usd':0.05},
                {'model':'/etc/passwd','estimated_usd':-1}]}}))
        self.retain_retry(review.parents[2])
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('UPDATE packets SET attempt=?',(str(self.root/'not-started'),))
        packet = read(self.database)['packets'][0]
        self.assertNotIn('model', packet)
        self.assertEqual(packet['usage']['estimated_usd'], 0.58)
        self.assertEqual(packet['usage_models'], [
            {'model':None},
            {'model':'claude-haiku-4-5-20251001','input_tokens':5,'output_tokens':1,'estimated_usd':0.05},
            {'model':'claude-opus-5','input_tokens':15,'output_tokens':3,'estimated_usd':0.45},
            {'model':'gpt-5.6-luna','input_tokens':10,'output_tokens':2,'estimated_usd':0.08}])

    def test_integrator_spend_is_read_from_every_worker_and_named_by_model(self):
        def result(cost, usage=None):
            return json.dumps({'type':'result','total_cost_usd':cost,**({'modelUsage':usage} if usage else {})})+'\n'
        old = self.root/'integrator-worker/batches/one/claude-events.jsonl'
        new = self.root/'integrator-worker-ralph/batches/two/threads/claude-events.jsonl'
        for path in (old, new):
            path.parent.mkdir(parents=True)
        old.write_text(result(2.0))
        new.write_text(result(3.0, {'claude-opus-5':{'inputTokens':1,'cacheReadInputTokens':9,'outputTokens':4,'costUSD':2.75},
                                    'claude-haiku-4-5-20251001':{'inputTokens':2,'outputTokens':1,'costUSD':0.25}})
                       + result(1.0, {'claude-opus-5':{'costUSD':0.2}}))
        cost = read(self.database)['integration_cost']
        self.assertEqual((cost['estimated_usd'], cost['sessions']), (6.0, 3))
        self.assertEqual(cost['models'], [
            # No per-model report, or one that does not add up to the result, names no model.
            {'model':None,'estimated_usd':3.0,'input_tokens':0,'output_tokens':0},
            {'model':'claude-haiku-4-5-20251001','estimated_usd':0.25,'input_tokens':2,'output_tokens':1},
            {'model':'claude-opus-5','estimated_usd':2.75,'input_tokens':10,'output_tokens':4}])

    def test_a_packet_reports_when_it_last_changed_stage(self):
        """How long a packet has waited where it is, not how old it is."""
        with closing(sqlite3.connect(self.database)) as db, db:
            for at, kind in ((50, 'admitted'), (400, 'candidate-retained'), (900, 'stage-retry')):
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (at, kind, json.dumps({'job_id': 'canary-one', 'identity': 'canary-one', 'stage': 'editor'})))
            db.execute("UPDATE packets SET status='candidate'")
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['status_at'], '1970-01-01T00:06:40+00:00')  # retained at 400; a retry note moves nothing

    def test_missing_prior_telemetry_is_counted_without_inventing_spend(self):
        self.state.write_text(json.dumps({'usage':{'input_tokens':10,'output_tokens':2}}))
        self.retain_retry(self.root/'missing-attempt')
        self.retain_retry(self.root/'unrelated',identity='other-job')
        self.retain_retry(self.root/'validation',stage='validation')
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['attempts'],2)
        self.assertEqual(packet['usage'],{'input_tokens':10,'output_tokens':2})
        self.assertEqual(packet['usage_coverage'],{'recorded_attempts':1,'missing_attempts':1,'priced_attempts':0,
                                                 'no_model_attempts':0})

    def test_previous_spend_remains_when_new_attempt_has_no_telemetry(self):
        self.state.write_text(json.dumps({'usage':{'estimated_usd':0.08}}))
        self.retain_retry(self.root/'attempt')
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('UPDATE packets SET attempt=?',(str(self.root/'new-attempt'),))
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['usage']['estimated_usd'],0.08)
        self.assertEqual(packet['usage_coverage']['missing_attempts'],1)


    def template(self, job_id='leg-class-0123', cards=({'name': 'Test card'},), **fields):
        """Make the fixture packet a template packet whose editor started in the fixture attempt."""
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('UPDATE packets SET id=?,job=?', (job_id, json.dumps({
                'job_id': job_id, 'cards': list(cards), **fields,
                'template_generation': {'contract': 'card-class-assignment-v1', 'cards': {}}})))
            db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                       (100, 'editor-started', json.dumps({'job_id': job_id, 'attempt': str(self.root/'attempt')})))
        self.state = self.root/'attempt/jobs'/job_id/'state.json'
        self.state.parent.mkdir(parents=True)

    def test_packet_kind_names_the_template_lane(self):
        """A template packet is neither a model-edited capability nor a harvest."""
        self.assertEqual(read(self.database)['packets'][0]['kind'], 'capability')
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET id='leg-ev-1'")
        self.assertEqual(read(self.database)['packets'][0]['kind'], 'harvest')
        self.template()
        self.assertEqual(read(self.database)['packets'][0]['kind'], 'template')

    def test_a_class_packet_over_several_sets_is_a_template_packet_listing_each_cards_set(self):
        """Class packets span sets since 2026-09-24 and their ids name none: `class-TOKEN`."""
        cards = [{'name': f'Card {code}', 'oracle_id': f'{index}0000000-0000-4000-8000-000000000000',
                  'source': {'set': code}} for index, code in enumerate(('7ED', '6ED', '7ED'), 1)]
        self.template('class-0123', cards, set_code='7ED')
        packet = read(self.database)['packets'][0]
        self.assertEqual((packet['id'], packet['kind']), ('class-0123', 'template'))
        self.assertEqual(packet['card_sets'], ['7ED', '6ED', '7ED'])
        self.assertEqual(packet['set_code'], '7ED')

    def test_packet_kind_names_foundation_work(self):
        """A typed foundation, or a pioneer the foundation editor takes, is neither a capability nor a harvest."""
        from card_agent_dashboard_optimistic import packet_kind
        self.assertEqual(packet_kind('corpus-fnd-1', {'job_kind': 'typed-foundation'}), 'foundation')
        self.assertEqual(packet_kind('corpus-cap-1', {'job_kind': 'parsed-consumer',
                                                      'execution_profile': 'sol-foundation-edit'}), 'foundation')
        self.assertEqual(packet_kind('corpus-ev-1', {'job_kind': 'parsed-consumer'}), 'harvest')
        self.assertEqual(packet_kind('corpus-cap-1', {'job_kind': 'parsed-consumer'}), 'capability')
        self.assertEqual(packet_kind('corpus-ev-1', {'template_generation': {}, 'job_kind': 'parsed-consumer'}), 'template')

    def test_a_template_editor_costs_nothing_rather_than_missing_usage(self):
        """The runner records its profile's model, but no model ran and no receipt exists."""
        self.template()
        self.state.write_text(json.dumps({'stage': 'generating-templates', 'model': 'gpt-5.6-luna',
                                          'reasoning_effort': 'high'}))
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['usage'], {'input_tokens': 0, 'output_tokens': 0, 'estimated_usd': 0})
        self.assertEqual(packet['usage_coverage'], {'recorded_attempts': 0, 'missing_attempts': 0,
                                                    'priced_attempts': 0, 'no_model_attempts': 1})
        self.assertEqual(packet['usage_models'], [])
        self.assertTrue(packet['no_model'])
        self.assertNotIn('model', packet)
        self.assertNotIn('reasoning_effort', packet)
        self.assertEqual(packet['stage'], 'generating-templates')

    def test_a_template_packet_review_is_still_charged_to_its_model(self):
        """Only the editor is the no-model lane; a reviewer that ran a model keeps its spend."""
        self.template()
        self.state.write_text(json.dumps({'stage': 'candidate', 'generated_without_model': True,
                                          'model': 'gpt-5.6-luna'}))
        review = self.root/'review/jobs/leg-class-0123/state.json'
        review.parent.mkdir(parents=True)
        review.write_text(json.dumps({'model': 'gpt-5.6-sol', 'usage': {
            'input_tokens': 20, 'output_tokens': 4, 'estimated_usd': 0.5}}))
        missing = self.root/'lost-review'
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='reviewing',attempt=?", (str(review.parents[2]),))
            for attempt in (review.parents[2], missing):
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)', (200, 'packet-review-started',
                           json.dumps({'job_id': 'leg-class-0123', 'attempt': str(attempt)})))
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['usage'], {'input_tokens': 20, 'output_tokens': 4, 'estimated_usd': 0.5})
        # A review without a receipt is lost telemetry, even on a template packet.
        self.assertEqual(packet['usage_coverage'], {'recorded_attempts': 1, 'missing_attempts': 1,
                                                    'priced_attempts': 1, 'no_model_attempts': 1})
        self.assertFalse(packet['no_model'])
        self.assertEqual(packet['model'], 'gpt-5.6-sol')

    def test_a_flagged_attempt_is_no_model_without_its_start_event(self):
        """The packaged candidate's own flag is enough, whatever its packet looks like."""
        self.state.write_text(json.dumps({'stage': 'candidate', 'generated_without_model': True,
                                          'model': 'gpt-5.6-luna'}))
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['usage_coverage']['no_model_attempts'], 1)
        self.assertEqual(packet['usage_coverage']['missing_attempts'], 0)
        self.assertTrue(packet['no_model'])

    def test_gateway_model_is_reported_not_dropped_as_unrecorded(self):
        """A model the pipeline accepted must render, or running work looks absent.

        The dashboard pattern was narrower than the binding validator, so a
        gateway slug such as ~deepseek/deepseek-flash-latest silently vanished
        from the projection and the reviewer looked like it had never started.
        """
        self.state.write_text(json.dumps({'stage':'editing','profile':'opus-packet-review',
            'model':'~deepseek/deepseek-flash-latest','reasoning_effort':'high'}))
        result = read(self.database)
        packet = result['packets'][0]
        self.assertEqual(packet['model'], '~deepseek/deepseek-flash-latest')
        self.assertEqual(packet['reasoning_effort'], 'high')

    def test_an_unsafe_model_value_is_still_dropped(self):
        self.state.write_text(json.dumps({'stage':'editing','model':'<script>alert(1)</script>',
                                          'reasoning_effort':'high'}))
        packet = read(self.database)['packets'][0]
        self.assertNotIn('model', packet)
        self.assertEqual(packet['reasoning_effort'], 'high')

    def foundation(self):
        """A Sol foundation packet: its editor ran Sol, its review ran only the checks."""
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='reviewed',job=?", (json.dumps({
                'job_id': 'canary-one', 'cards': [{'name': 'Test card'}], 'execution_profile': 'sol-foundation-edit',
                'path_grant': {'roots': ['crates/']}}),))
            db.execute("DELETE FROM history")
            review = self.root/'review'
            for at, kind, payload in ((100, 'editor-started', {'attempt': str(self.root/'attempt')}),
                                      (400, 'candidate-retained', {}),
                                      (500, 'packet-review-started', {'attempt': str(review)}),
                                      (560, 'packet-reviewed', {})):
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (at, kind, json.dumps({'job_id': 'canary-one', **payload})))
            db.execute('UPDATE packets SET attempt=?', (str(review),))
        self.state.write_text(json.dumps({'stage': 'candidate', 'profile': 'sol-foundation-edit',
            'model': 'gpt-6-sol', 'reasoning_effort': 'high',
            'usage': {'input_tokens': 10, 'output_tokens': 2, 'estimated_usd': 0.3}}))
        state = self.root/'review/jobs/canary-one/state.json'
        state.parent.mkdir(parents=True)
        # The runner records its profile's model before the review knows no model will run.
        state.write_text(json.dumps({'stage': 'certified', 'profile': 'sol-foundation-edit', 'model': 'gpt-6-sol',
                                     'reasoning_effort': 'high', 'reviewed_without_model': True}))

    def test_each_attempt_records_its_own_role_model_and_timing(self):
        self.foundation()
        packet = read(self.database)['packets'][0]
        self.assertEqual(packet['editor_profile'], 'sol-foundation-edit')
        editor, review = packet['executions']
        self.assertEqual({key: editor[key] for key in ('role', 'profile', 'model', 'reasoning_effort', 'started_at',
                                                       'finished_at', 'failed', 'recorded')},
                         {'role': 'editor', 'profile': 'sol-foundation-edit', 'model': 'gpt-6-sol',
                          'reasoning_effort': 'high', 'started_at': '1970-01-01T00:01:40+00:00',
                          'finished_at': '1970-01-01T00:06:40+00:00', 'failed': False, 'recorded': True})
        self.assertEqual((review['role'], review['no_model'], review['stage']), ('review', True, 'certified'))
        self.assertNotIn('model', review)
        self.assertEqual(review['finished_at'], '1970-01-01T00:09:20+00:00')
        self.assertEqual(packet['usage_coverage']['no_model_attempts'], 1)
        self.assertEqual(packet['usage_coverage']['missing_attempts'], 0)

    def test_a_remote_review_names_its_transport_and_a_failure_is_marked(self):
        transport = self.root/'packet-review-transports'/('ab' * 16)
        with closing(sqlite3.connect(self.database)) as db, db:
            for at, kind, payload in ((200, 'editor-parked', {}),
                                      (300, 'packet-review-started', {'attempt': str(transport)}),
                                      (310, 'packet-review-failed', {'attempt': str(transport)})):
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (at, kind, json.dumps({'job_id': 'canary-one', **payload})))
        runs = read(self.database)['packets'][0]['executions']
        remote = next(run for run in runs if run['role'] == 'review')
        self.assertEqual((remote['transport'], remote['failed'], remote['recorded']), ('ab' * 16, True, False))
        self.assertNotIn(str(self.root), json.dumps(runs))

    def test_an_attempt_its_runner_never_prepared_ran_no_model(self):
        """Staging attempts that failed within seconds left a directory and no state: no model started."""
        bare, lost = self.root/'bare', self.root/'cleaned-up'
        bare.mkdir()
        (bare/'runner.log').write_text('failed before prepare')
        self.state.write_text(json.dumps({'model': 'gpt-6-luna', 'usage': {'input_tokens': 1, 'output_tokens': 1}}))
        with closing(sqlite3.connect(self.database)) as db, db:
            for at, kind, attempt in ((10, 'editor-started', bare), (11, 'editor-parked', bare),
                                      (20, 'editor-started', lost), (21, 'editor-parked', lost)):
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (at, kind, json.dumps({'job_id': 'canary-one', 'attempt': str(attempt)})))
        packet = read(self.database)['packets'][0]
        runs = {run['started_at']: run for run in packet['executions']}
        self.assertIs(runs['1970-01-01T00:00:10+00:00']['prepared'], False)
        # A directory that is gone proves nothing: its model stays unrecorded.
        self.assertNotIn('prepared', runs['1970-01-01T00:00:20+00:00'])
        self.assertEqual(packet['usage_coverage'], {'recorded_attempts': 1, 'missing_attempts': 1,
                                                    'priced_attempts': 0, 'no_model_attempts': 1})
        self.assertEqual(packet['model'], 'gpt-6-luna')

    def test_a_forked_sessions_unnamed_row_is_its_inherited_parent_total(self):
        """The 80.7M-token "Unrecorded model" line of 2026-09-22 was two forks' parent totals."""
        thread = '01a0c434-1a19-7011-8939-25e15912cd77'
        rollout = self.root/'codex/sessions/2026/09/21'/f'rollout-2026-09-21T13-42-24-{thread}.jsonl'
        rollout.parent.mkdir(parents=True)
        rollout.write_text(json.dumps({'type': 'session_meta', 'payload': {
            'id': thread, 'forked_from_id': '01a0c3a9-77b5-7261-ab8c-09dca8186c40'}}) + '\n')
        self.state.write_text(json.dumps({'model': 'gpt-5.6-sol', 'usage': {
            'source': 'codex-rollout', 'thread_id': thread, 'input_tokens': 97809848, 'output_tokens': 343061,
            'estimated_usd': 15.15, 'models': [
                {'model': None, 'input_tokens': 68336744, 'output_tokens': 258050, 'estimated_usd': 0.0},
                {'model': 'gpt-5.6-sol', 'input_tokens': 29473104, 'output_tokens': 85011, 'estimated_usd': 15.15}]}}))
        with patch.dict(os.environ, {'CODEX_HOME': str(self.root/'codex')}):
            packet = read(self.database)['packets'][0]
        self.assertEqual(packet['usage_models'][0], {'model': None, 'inherited': True, 'input_tokens': 68336744,
                                                     'output_tokens': 258050, 'estimated_usd': 0.0})
        self.assertEqual((packet['usage']['input_tokens'], packet['usage']['output_tokens']), (29473104, 85011))
        # Without the rollout's fork record the row stays an unrecorded model.
        rollout.write_text(json.dumps({'type': 'session_meta', 'payload': {'id': thread}}) + '\n')
        with patch.dict(os.environ, {'CODEX_HOME': str(self.root/'codex')}):
            packet = read(self.database)['packets'][0]
        self.assertNotIn('inherited', packet['usage_models'][0])


if __name__ == '__main__':
    unittest.main()


class DriverStatusTests(unittest.TestCase):
    def test_a_tick_in_flight_shows_the_previous_complete_tick(self):
        # The driver clears completed_at and operations at the start of each tick and keeps the last complete
        # tick under `previous`; the dashboard showed an empty driver for most of every interval (2026-10-11).
        from card_agent_dashboard_optimistic import driver
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'driver').mkdir()
            complete = {'completed_at': 1791750000.0, 'sequence': 7,
                        'operations': {'campaign': {'ok': True, 'result': {'status': 'held', 'reason': 'staging-capacity'}},
                                       'dispatch': {'ok': True, 'result': {'status': 'ok', 'launched_count': 1}}}}
            (root / 'driver' / 'driver.json').write_text(json.dumps(
                {'started_at': 1791750020.0, 'completed_at': None, 'sequence': 8, 'operations': {}, 'previous': complete}))
            value = driver(root)
            self.assertEqual(sorted(value['operations']), ['campaign', 'dispatch'])
            self.assertEqual(value['operations']['campaign']['reason'], 'staging-capacity')
            self.assertIsNotNone(value['completed_at'])
            # A complete current tick is shown as before.
            (root / 'driver' / 'driver.json').write_text(json.dumps({**complete, 'previous': {'operations': {'stale': {'ok': False}}}}))
            self.assertEqual(sorted(driver(root)['operations']), ['campaign', 'dispatch'])

