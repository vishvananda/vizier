"""Foundation and pioneer packets are edited by a Sol role; everything else stays on Luna."""

from contextlib import ExitStack, closing
import copy
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import Mock, patch

import card_agent_backend as backend
import card_agent_contract as contract
import card_agent_optimistic as staging
import card_agent_optimistic_capability as capability
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_execution as execution
import card_agent_optimistic_intake as intake
import card_agent_profiles as profiles
from card_agent_dashboard_optimistic import read
from card_agent_dashboard_staging import overlay
from card_agent_repair_watch_read import capacity_waits
import test_card_agent_class_dispatch as class_dispatch_tests
import test_card_agent_dashboard_staging as dashboard_tests
import test_card_agent_optimistic_capability as capability_tests
import test_card_agent_prompt_routing as prompt_routing_tests
from test_card_agent_store import parsed_job
from test_card_agent_workflow import implementation_job, investigation_job, runner

FOUNDATION = profiles.FOUNDATION_EDIT
SCRIPTS = Path(__file__).resolve().parents[1]


def bindings(root, roles, *, backend_name='codex', placements=None):
    """A deployment bindings file naming exactly `roles`, each on ralph unless `placements` says otherwise."""
    models = {'luna-edit': ('gpt-6-luna', 'max'), FOUNDATION: ('gpt-6.1-sol', 'high'),
              'opus-packet-review': ('gpt-6.1-sol', 'high')}
    path = Path(root) / 'bindings.json'
    path.write_text(json.dumps({'contract': profiles.BINDING_CONTRACT, 'bindings': {
        role: {'backend': backend_name, 'model': models[role][0],
               'reasoning_effort': models[role][1], 'placement': (placements or {}).get(role, 'ralph')}
        for role in roles}}))
    return {profiles.BINDINGS_ENV: str(path)}


def open_grant(job):
    job = copy.deepcopy(job)
    job['path_grant']['roots'] = list(contract.OPEN_GRANT_ROOTS)
    return job


def family_foundation(families=('protection',)):
    """The planner's foundation packet for `families`, with one exemplar."""
    return capability.foundation_packet('a' * 40, parsed_job()['cards'], sorted(families))


class FoundationProfileTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_the_role_defaults_to_sol_high_on_ralph_with_the_luna_timeout(self):
        value = profiles.resolve(FOUNDATION, environ={})
        self.assertEqual((value.model, value.reasoning_effort, value.placement, value.backend),
                         ('gpt-6.1-sol', 'high', 'ralph', 'codex'))
        self.assertEqual(value.timeout_seconds, profiles.PROFILES['luna-edit'].timeout_seconds)
        self.assertEqual(profiles.LANE_PROMPTS[FOUNDATION],
                         {'card-agent-foundation-prompt-v1.txt', 'card-agent-open-prompt-v1.txt',
                          'card-agent-family-foundation-prompt-v1.txt', 'card-agent-migration-prompt-v1.txt'})
        self.assertTrue(profiles.large_model_editor(FOUNDATION))
        self.assertFalse(profiles.large_model_editor('luna-edit'))

    def test_the_routing_rule(self):
        self.assertEqual(profiles.editor_role('typed-foundation'), FOUNDATION)
        self.assertEqual(profiles.editor_role('parsed-consumer', pioneer=True), FOUNDATION)
        for kind in ('parsed-consumer', 'compiler-cluster'):
            self.assertEqual(profiles.editor_role(kind), 'luna-edit')

    def test_foundation_receipts_validate_and_stay_distinct_from_luna(self):
        for prompt in sorted(profiles.FOUNDATION_PROMPTS):
            with self.subTest(prompt=prompt):
                receipt = profiles.lane_receipt(FOUNDATION, prompt=prompt)
                self.assertEqual(receipt['profile'], FOUNDATION)
                self.assertTrue(profiles.trusted_role_execution(FOUNDATION, receipt))
                self.assertFalse(profiles.trusted_role_execution('luna-edit', receipt))
                runtime = {**profiles.invocation(FOUNDATION, environ={}), 'prompt': prompt}
                self.assertTrue(profiles.trusted_runtime_execution(FOUNDATION, runtime))
        luna = profiles.lane_receipt('luna-edit', prompt='card-agent-open-prompt-v1.txt')
        self.assertFalse(profiles.trusted_role_execution(FOUNDATION, luna))
        with self.assertRaisesRegex(ValueError, 'not part of the sol-foundation-edit lane'):
            profiles.lane_receipt(FOUNDATION, prompt='card-agent-consumer-prompt-v1.txt')
        with self.assertRaisesRegex(ValueError, 'not part of the sol-foundation-edit lane'):
            profiles.lane_receipt(FOUNDATION)

    def test_a_bindings_file_without_the_role_fails_at_launch_instead_of_using_another_executor(self):
        environ = bindings(self.root, ['luna-edit'])
        with self.assertRaisesRegex(ValueError, 'binds no executor for sol-foundation-edit'):
            profiles.resolve(FOUNDATION, environ=environ)
        with self.assertRaisesRegex(ValueError, 'binds no executor'):
            profiles.invocation(FOUNDATION, environ=environ)
        self.assertEqual(profiles.resolve('luna-edit', environ=environ).model, 'gpt-6-luna')
        # Parsing a job records a role; only launching it needs the binding.
        job = open_grant(parsed_job())
        job['execution_profile'] = FOUNDATION
        with patch.dict(os.environ, environ):
            self.assertEqual(contract.parse_job(job)['execution_profile'], FOUNDATION)
            with self.assertRaisesRegex(ValueError, 'binds no executor'):
                runner.execution_timeout(job)

    def test_both_harnesses_can_serve_the_role(self):
        for name, agent in (('codex', backend.CODEX_AGENT), ('claude', backend.CLAUDE_AGENT)):
            with self.subTest(backend=name):
                environ = bindings(self.root, ['luna-edit', FOUNDATION], backend_name=name)
                value = profiles.resolve(FOUNDATION, environ=environ)
                self.assertEqual((value.backend, value.model, value.reasoning_effort),
                                 (name, 'gpt-6.1-sol', 'high'))
                self.assertEqual(backend.editor_agent({'runtime': profiles.invocation(FOUNDATION, environ=environ)}),
                                 agent)

    def test_the_example_bindings_name_the_role(self):
        example = json.loads((SCRIPTS / 'card-agent-execution-bindings.example.json').read_text())
        self.assertEqual(example['bindings'][FOUNDATION], {
            'backend': 'codex', 'model': 'gpt-6.1-sol', 'reasoning_effort': 'high', 'placement': 'ralph'})
        path = self.root / 'example.json'
        path.write_text(json.dumps(example))
        self.assertEqual(profiles.resolve(FOUNDATION, environ={profiles.BINDINGS_ENV: str(path)}).model,
                         'gpt-6.1-sol')


class FoundationJobContractTests(unittest.TestCase):
    def test_jobs_recorded_with_luna_still_validate(self):
        for job in (parsed_job(), implementation_job(), implementation_job('compiler-cluster'),
                    open_grant(parsed_job())):
            for profile in (None, 'luna-edit'):
                with self.subTest(kind=job['job_kind'], profile=profile):
                    value = copy.deepcopy(job)
                    if profile is not None:
                        value['execution_profile'] = profile
                    self.assertEqual(contract.parse_job(value), value)
        for name in ('card-agent-job.schema.json', 'card-edit-job.schema.json'):
            schema = json.loads((SCRIPTS / name).read_text())
            self.assertLessEqual({'luna-edit', FOUNDATION}, set(schema['properties']['execution_profile']['enum']))

    def test_the_role_edits_foundation_or_open_grant_packets_only(self):
        for job in (implementation_job(), open_grant(parsed_job())):
            with self.subTest(kind=job['job_kind']):
                self.assertEqual(contract.parse_job({**job, 'execution_profile': FOUNDATION})['execution_profile'],
                                 FOUNDATION)
        for job, message in ((parsed_job(), 'typed-foundation or open-grant'),
                             (implementation_job('compiler-cluster'), 'typed-foundation or open-grant'),
                             (investigation_job(), 'investigations')):
            with self.subTest(kind=job['job_kind']), self.assertRaisesRegex(ValueError, message):
                contract.parse_job({**job, 'execution_profile': FOUNDATION})


class FamilyFoundationContractTests(unittest.TestCase):
    def test_a_family_foundation_is_an_open_typed_foundation_that_must_register(self):
        job = contract.parse_job(family_foundation())
        self.assertEqual((job['job_kind'], job['route'], job['delivery_scope'], job['execution_profile']),
                         ('typed-foundation', 'B', 'engine-local', FOUNDATION))
        self.assertEqual(job['claims']['semantic'], ['feature:protection'])
        self.assertIn('policy/proven-features.json', job['path_grant']['required'])
        self.assertEqual(job['path_grant']['roots'], list(contract.OPEN_GRANT_ROOTS))
        # Nobody has designed the rule yet, so it declares no tests: the registry entry cites the cases it adds.
        self.assertEqual(job['evidence']['foundation_cases'] + job['evidence']['runtime_tests'], [])
        self.assertIn('add or extend the entry named "protection"', job['contract_spec'])

    def test_a_reviewed_route_b_contract_still_declares_its_tests(self):
        job = implementation_job()
        job['evidence']['runtime_tests'] = []
        with self.assertRaisesRegex(ValueError, 'requires runtime_tests'):
            contract.parse_job(job)
        cluster = open_grant(implementation_job('compiler-cluster'))
        cluster['evidence']['compiler_tests'] = []
        with self.assertRaisesRegex(ValueError, 'requires compiler_tests'):
            contract.parse_job(cluster)


class FoundationRunnerTests(unittest.TestCase):
    prepared = prompt_routing_tests.PromptRoutingTests.prepared
    assert_role = prompt_routing_tests.PromptRoutingTests.assert_role

    def test_typed_foundation_keeps_its_prompt_and_runs_on_sol(self):
        source = {**implementation_job(), 'execution_profile': FOUNDATION}
        job, prompt = self.assert_role(source, 'card-agent-foundation-prompt-v1.txt', 'gpt-6.1-sol', 'high')
        self.assertTrue(profiles.trusted_role_execution(FOUNDATION, job['execution']))
        self.assertEqual(job['runtime']['profile'], FOUNDATION)
        self.assertEqual(runner.execution_timeout(source), runner.TIMEOUTS['typed-foundation'])

    def test_a_family_foundation_gets_its_own_prompt_and_goal_on_sol(self):
        source = family_foundation()
        paths, job, rendered = self.prepared(source)
        self.assertEqual(runner.prompt_path(job), SCRIPTS / 'card-agent-family-foundation-prompt-v1.txt')
        self.assertEqual(job['prompt_version'], 'card-family-foundation-v1')
        self.assertIn('policy/proven-features.json', rendered)
        self.assertIn('add or extend the entry', rendered)
        self.assertEqual(runner.agent_environment(paths, job)['VIZIER_CARD_AGENT_GOAL_FILE'],
                         str(SCRIPTS / 'card-agent-family-foundation-goal-v1.txt'))
        self.assertIn('policy/proven-features.json', (SCRIPTS / 'card-agent-family-foundation-goal-v1.txt').read_text())
        # A keyword family also adds its class template, checked by template-check and check.
        for text in ('template:NAME', 'template-check', 'compatible_keywords', 'without the keyword'):
            self.assertIn(text, rendered)
        self.assertIn('template:NAME', (SCRIPTS / 'card-agent-family-foundation-goal-v1.txt').read_text())
        self.assertEqual((job['model'], job['reasoning_effort']), ('gpt-6.1-sol', 'high'))
        self.assertTrue(profiles.trusted_role_execution(FOUNDATION, job['execution']))
        self.assertEqual(runner.execution_timeout(source), runner.OPEN_GRANT_TIMEOUT)
        self.assertIn('foundation_family_sha256', job['executor_provenance'])

    def test_a_pioneer_gets_the_open_prompt_and_the_finishers_allowance(self):
        source = {**open_grant(parsed_job()), 'execution_profile': FOUNDATION}
        _, job, _ = self.prepared(source)
        self.assertEqual(runner.prompt_path(job), SCRIPTS / 'card-agent-open-prompt-v1.txt')
        self.assertEqual((job['model'], job['reasoning_effort']), ('gpt-6.1-sol', 'high'))
        self.assertTrue(profiles.trusted_role_execution(FOUNDATION, job['execution']))
        # The foundation editor finishes its own packet, so it keeps the open-grant ceiling Luna does not get.
        self.assertEqual(runner.execution_timeout(source), runner.OPEN_GRANT_TIMEOUT)
        self.assertEqual(runner.execution_timeout(open_grant(parsed_job())), runner.LUNA_OPEN_GRANT_TIMEOUT)


class FoundationRoutingTests(unittest.TestCase):
    """A family foundation records the Sol role; a consumer keeps the Luna default."""
    plan = capability_tests.CapabilityPlanTests.plan
    authority = class_dispatch_tests.ClassDispatchTests.authority

    def setUp(self):
        capability_tests.CapabilityPlanTests.setUp(self)
        value = self.plan()
        self.jobs = value['inputs']['jobs']
        self.pioneer, self.consumer = self.jobs
        intake.apply(self.database, value)

    def test_a_pioneer_records_the_foundation_role_and_a_consumer_stays_on_luna(self):
        self.assertEqual(capability.job_pioneers(self.pioneer), ['legend-rule'])
        self.assertEqual((self.pioneer['job_kind'], self.pioneer['execution_profile']),
                         ('typed-foundation', FOUNDATION))
        self.assertEqual(capability.job_pioneers(self.consumer), [])
        self.assertNotIn('execution_profile', self.consumer)
        # The role is part of the admitted assignment, so its digest and every later stage see it.
        with closing(staging.connect(self.database)) as db:
            rows = {row['id']: json.loads(row['job']) for row in db.execute('SELECT id,job FROM packets')}
        self.assertEqual(rows[self.pioneer['job_id']], self.pioneer)
        self.assertEqual(rows[self.consumer['job_id']], self.consumer)

    def status(self, identity):
        with closing(staging.connect(self.database)) as db:
            return db.execute('SELECT status FROM packets WHERE id=?', (identity,)).fetchone()[0]

    def history(self, kind):
        with closing(staging.connect(self.database)) as db:
            return [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=? ORDER BY id', (kind,))]

    def dispatch_patches(self, stack, host='ralph', hold=None):
        for target, name, value in ((dispatch.backend, 'capacity_hold', hold),
                                    (dispatch.profiles, 'logical_host', host),
                                    (dispatch, 'process_identity', {'pid': os.getpid(), 'boot': 'test',
                                                                    'start': '1', 'host': 'test'}),
                                    (dispatch.subprocess, 'Popen', Mock(pid=1234)),
                                    (dispatch.staging, 'git', 'a' * 40)):
            stack.enter_context(patch.object(target, name, return_value=value))

    def test_the_foundation_editor_holds_a_large_model_slot_like_a_reviewer(self):
        self.authority()
        with patch.object(execution, 'bounded_run', side_effect=OSError('stop here')), \
                patch.object(execution.backend, 'capacity_hold', return_value=None), \
                self.assertRaises(OSError):
            execution.run_packet(self.database, self.pioneer['job_id'], self.root / 'editor')
        editor, = self.history('fleet-resource-reserved')
        self.assertEqual((editor['stage'], editor['reservation']['resources'], editor['reservation']['background']),
                         ('editor', {'model': 1, 'astra': 1}, True))
        self.assertEqual(self.status(self.pioneer['job_id']), 'parked')
        with self.assertRaises(OSError):
            with patch.object(execution, 'bounded_run', side_effect=OSError('stop here')), \
                    patch.object(execution.backend, 'capacity_hold', return_value=None):
                execution.run_packet(self.database, self.consumer['job_id'], self.root / 'luna')
        _, luna = self.history('fleet-resource-reserved')
        self.assertEqual(luna['reservation']['resources'], {'model': 1})

    def test_an_unbound_role_stops_only_its_own_packets_at_launch(self):
        with ExitStack() as stack:
            stack.enter_context(patch.dict(os.environ, bindings(self.root, ['luna-edit'])))
            self.dispatch_patches(stack)
            result = dispatch.tick(self.database, self.root / 'dispatch', 2)
        self.assertEqual([item['job_id'] for item in result['launched']], [self.consumer['job_id']])
        stopped, = result['unlaunchable']
        self.assertEqual(stopped['job_id'], self.pioneer['job_id'])
        self.assertIn('binds no executor for sol-foundation-edit', result['reason'])

    def test_a_bound_foundation_editor_launches_as_an_editor(self):
        with ExitStack() as stack:
            stack.enter_context(patch.dict(os.environ, bindings(self.root, ['luna-edit', FOUNDATION])))
            self.dispatch_patches(stack)
            # Three workers: two model slots beside the integrator's.
            result = dispatch.tick(self.database, self.root / 'dispatch', 3)
        self.assertEqual({(item['job_id'], item['role']) for item in result['launched']},
                         {(self.pioneer['job_id'], 'implement'), (self.consumer['job_id'], 'implement')})
        self.assertNotIn('unlaunchable', result)

    def test_an_editor_placed_on_another_host_is_left_to_that_host(self):
        """Alpha (2026-09-30) claims the editors placed on it; the staging host's dispatcher starts the rest."""
        import card_agent_optimistic_remote_editor as remote
        environment = bindings(self.root, ['luna-edit', FOUNDATION], placements={FOUNDATION: 'alpha'})
        with ExitStack() as stack:
            stack.enter_context(patch.dict(os.environ, environment))
            self.dispatch_patches(stack)
            result = dispatch.tick(self.database, self.root / 'dispatch', 2)
            with closing(staging.connect(self.database)) as db:
                jobs = {row['id']: row['job'] for row in db.execute('SELECT id,job FROM packets')}
            self.assertTrue(remote.placed_on(jobs[self.pioneer['job_id']], 'alpha'))
            self.assertFalse(remote.placed_on(jobs[self.consumer['job_id']], 'alpha'))
        self.assertEqual([item['job_id'] for item in result['launched']], [self.consumer['job_id']])
        self.assertNotIn('unlaunchable', result)


class FoundationVisibilityTests(unittest.TestCase):
    setUp = dashboard_tests.StagingReaderTests.setUp

    def test_the_reader_names_each_packets_editing_role(self):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('p-sol', 'queued', json.dumps(
                {**dashboard_tests.job('p-sol', [4]), 'execution_profile': FOUNDATION}), None))
        packets = {p['id']: p for p in read(self.database)['packets']}
        self.assertEqual(packets['p-sol']['editor_profile'], FOUNDATION)
        self.assertEqual(packets['p-parked']['editor_profile'], 'luna-edit')

    def test_the_dashboard_names_the_foundation_editor(self):
        staging_view = {'read_at': '2026-09-22T20:00:00+00:00', 'batches': [], 'packets': [
            dashboard_tests.packet('p-editing', 'running', [1], editor_profile=FOUNDATION, model='gpt-6.1-sol',
                                   started_at='2026-09-22T19:00:00+00:00'),
            dashboard_tests.packet('p-luna', 'running', [3], editor_profile='luna-edit',
                                   started_at='2026-09-22T19:40:00+00:00')]}
        result = overlay(dashboard_tests.legacy(['Unscheduled'] * 4), staging_view)
        roles = {e['job']: (e['kind'], e['role'], e['model']) for e in result['executions'] if e.get('job')}
        self.assertEqual(roles['p-editing'], ('staging-editor', 'Sol foundation editor', 'gpt-6.1-sol'))
        self.assertEqual(roles['p-luna'][1], 'Luna editor')

    def test_capacity_waits_count_the_foundation_editor_as_large_model_work(self):
        staged = {'config': {}, 'batches': [], 'packets': [
            {'id': 'edit', 'status': 'queued'}, {'id': 'luna', 'status': 'queued'}]}
        capacity = {'usage': {'model': 0, 'astra': 5}, 'limits': {'model': 12, 'astra': 5},
                    'paused': False, 'supervisor_reserved': True}
        self.assertEqual(set(capacity_waits(staged, capacity, {'edit': FOUNDATION})), {'optimistic:packet:edit'})


if __name__ == '__main__':
    unittest.main()
