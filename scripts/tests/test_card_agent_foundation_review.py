"""A packet the foundation role edited skips the model review but keeps its deterministic checks."""

from contextlib import ExitStack, closing
import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_class_review as class_review
import card_agent_contract as contract
import card_agent_foundation_family as foundation_family
import card_agent_foundation_opt_out as opt_out
import card_agent_foundation_review as foundation_review
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_remote_packet_review as remote
import card_agent_profiles as profiles
from card_agent_dashboard_staging import overlay
from card_agent_repair_watch_read import capacity_waits
import test_card_agent_dashboard_staging as dashboard_tests
import test_card_agent_foundation_role as role_tests
import test_card_agent_optimistic_handoff as handoff_tests
from test_card_agent_store import parsed_job
from test_card_agent_workflow import runner

FOUNDATION = profiles.FOUNDATION_EDIT
bindings, open_grant = role_tests.bindings, role_tests.open_grant


class CertifySeedTests(unittest.TestCase):
    """The runner's no-model review runs every deterministic check on exactly the seeded tree."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.worktree = self.root / 'worktree'
        self.worktree.mkdir()
        for arguments in (('init', '-q'), ('config', 'user.name', 'Test'),
                          ('config', 'user.email', 'test@example.invalid')):
            runner.git(self.worktree, *arguments)
        (self.worktree / 'base.txt').write_text('base\n')
        runner.git(self.worktree, 'add', '--all')
        runner.git(self.worktree, 'commit', '-qm', 'base')
        (self.worktree / 'rule.rs').write_text('// shared rule\n')
        runner.git(self.worktree, 'add', '--all')
        self.tree = runner.git(self.worktree, 'write-tree')
        runner.git(self.worktree, 'reset', '-q')
        self.job = {**open_grant(parsed_job()), 'execution_profile': FOUNDATION}
        state = self.root / 'state'
        state.mkdir()
        (state / 'job.json').write_text(json.dumps(self.job))
        self.paths = {'worktree': self.worktree, 'directory': state, 'state': state / 'state.json',
                      'job': state / 'job.json', 'runtime_tool_state': state / 'runtime-tools.json',
                      'tool_state': state / 'tools.json'}
        self.seed = self.root / 'seed.json'

    def certify(self, tree):
        self.seed.write_text(json.dumps({'job_id': self.job['job_id'], 'tree': tree}))
        commands = []
        with patch.object(runner, 'seed_candidate') as seeded, \
                patch.object(runner, 'require_executor_tools'), \
                patch.object(runner, 'agent_environment', return_value={}), \
                patch.object(runner, 'run_tools', side_effect=lambda paths, env, command: commands.append(command)):
            try:
                return runner.certify_seeded(self.paths, self.job, self.seed, True), commands
            finally:
                seeded.assert_called_once_with(self.paths, self.job, self.seed, certify=True)

    def test_only_a_foundation_job_certifies_a_seed_and_only_that_seed(self):
        with tempfile.TemporaryDirectory() as directory:
            job_path = Path(directory) / 'job.json'
            job_path.write_text(json.dumps({**open_grant(parsed_job()), 'execution_profile': FOUNDATION}))
            paths = {'job': job_path, 'worktree': Path(directory) / 'absent'}
            with patch.object(runner, 'prepare', return_value=paths), \
                    self.assertRaisesRegex(ValueError, 'certifies one seeded candidate'):
                runner.run_attempt(job_path, Path(directory), None, certify_seed=True)
        job = {**open_grant(parsed_job()), 'execution_profile': 'luna-edit', 'base_commit': 'a' * 40}
        with self.assertRaisesRegex(ValueError, 'no-model review, may seed'):
            runner.seed_candidate({}, job, Path('/nonexistent'), certify=True)

    def test_check_gates_and_audit_certify_the_exact_tree(self):
        result, commands = self.certify(self.tree)
        self.assertEqual(commands, ['check', 'gates', 'audit'])
        self.assertEqual((result['status'], result['tree']), ('certified', self.tree))
        state = json.loads(self.paths['state'].read_text())
        self.assertEqual((state['stage'], state['reviewed_without_model'], state['certified_tree']),
                         ('certified', True, self.tree))
        self.assertEqual(foundation_review.certification(self.paths['state'], {'tree': self.tree})['tree'], self.tree)

    def test_a_tree_that_differs_from_the_seed_is_refused(self):
        with self.assertRaisesRegex(ValueError, "not the seeded candidate's tree"):
            self.certify('0' * 40)
        self.assertEqual(json.loads(self.paths['state'].read_text())['stage'], runner.NO_MODEL_REVIEW_STAGE)


def legend(name, text='Flying', type_line='Legendary Creature \u2014 Bird', keywords=('Flying',)):
    """A pending card of the fixture's legend-rule family, from the Oracle snapshot."""
    return {'oracle_id': name, 'name': name, 'layout': 'normal', 'type_line': type_line, 'oracle_text': text,
            'keywords': list(keywords), 'power': '1', 'toughness': '1'}


class FoundationReviewTests(unittest.TestCase):
    """A pioneer goes from its editor to the integrator without a model review; a consumer keeps its review."""

    def setUp(self):
        role_tests.FoundationRoutingTests.setUp(self)
        # The template opt-out check reads the pending pool from the fixture base; give it a small one.
        self.pool = [legend('Lady'), legend('Lord', 'At the beginning of your upkeep, draw a card.', keywords=())]
        patcher = patch.object(opt_out, 'pending_pool', side_effect=lambda repo, base, snapshot=None: self.pool)
        patcher.start()
        self.addCleanup(patcher.stop)

    plan = role_tests.FoundationRoutingTests.plan
    status = role_tests.FoundationRoutingTests.status
    history = role_tests.FoundationRoutingTests.history
    dispatch_patches = role_tests.FoundationRoutingTests.dispatch_patches
    validate_handoff = handoff_tests.ValidatedHandoff.validate_handoff
    validate_receipt = handoff_tests.ValidatedHandoff.validate_receipt
    save = handoff_tests.ValidatedHandoff.save
    edit_history = handoff_tests.ValidatedHandoff.edit_history

    CASE = 'foundation.rules.legend_rule_keeps_the_newest'

    def register(self, repo, *, proof=(CASE,), case=True):
        """What a family foundation adds: the legend rule's entry citing a foundation case, and the case."""
        registry = repo / 'policy/proven-features.json'
        value = json.loads(registry.read_text())
        value['features'].append({'name': 'legend-rule', 'description': 'the legend rule', 'template': 'none',
                                  'template_reason': 'a supertype rule, not a keyword',
                                  'text_patterns': ['legend rule'], 'proof': list(proof)})
        registry.write_text(json.dumps(value) + '\n')
        if case:
            path = repo / 'compliance/cases/foundation/08-rules/legend-rule-keeps-the-newest'
            path.parent.mkdir(parents=True, exist_ok=True)
            path.with_suffix('.mtg').write_text(f'# legend rule\nid = "{self.CASE}";\n')
            path.with_suffix('.check').write_text('legal;\n')

    def candidate(self, job, profile, registration=None, edit=None):
        """Package a real editor candidate for `job` in the fixture repository."""
        repo = self.repo
        staging.git(repo, 'checkout', '-q', '--detach', self.base)
        for relative in job['path_grant']['required']:
            path = repo / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            if relative != 'policy/proven-features.json':
                path.write_text(f'// {relative}\n')
        if 'policy/proven-features.json' in job['path_grant']['required']:
            (registration or self.register)(repo)
        if edit is not None:
            edit(repo)
        staging.git(repo, 'add', '--all')
        staging.git(repo, 'commit', '-qm', 'Implement packet')
        commit = staging.git(repo, 'rev-parse', 'HEAD')
        output = self.root / f"editor-{job['job_id']}" / 'jobs' / job['job_id']
        output.mkdir(parents=True)
        bundle = output / 'candidate.bundle'
        staging.git(repo, 'bundle', 'create', str(bundle), 'HEAD', '^' + self.base)
        prompt = runner.prompt_path(job).name if profile == FOUNDATION else 'card-agent-open-prompt-v1.txt'
        value = {'contract': 'card-edit-candidate-v1', 'schema_version': 1, 'job_id': job['job_id'],
                 'base_commit': self.base, 'commit': commit, 'tree': staging.git(repo, 'rev-parse', 'HEAD^{tree}'),
                 'bundle': str(bundle), 'bundle_sha256': hashlib.sha256(bundle.read_bytes()).hexdigest(),
                 'changed_paths': sorted(staging.git(repo, 'diff', '--name-only', self.base, commit).splitlines()),
                 'claims': job['claims'], 'verification': 'unverified', 'executor_provenance': {},
                 'execution': profiles.lane_receipt(profile, prompt=prompt)}
        staging.candidate(self.database, job['job_id'], value)
        return value

    def runner_certifies(self, calls):
        """Stand in for the runner: record the argv, then its certification of the seeded tree."""
        def run(argv, **_):
            calls.append(argv)
            seed = json.loads(Path(argv[argv.index('--seed-candidate') + 1]).read_text())
            state = Path(argv[argv.index('--state-dir') + 1]) / 'jobs' / seed['job_id'] / 'state.json'
            state.parent.mkdir(parents=True)
            state.write_text(json.dumps({'schema_version': 1, 'stage': 'certified', 'reviewed_without_model': True,
                                         'certified_tree': seed['tree'],
                                         'checks': list(foundation_review.RUNNER_CHECKS),
                                         contract.BOUNDARY_CHECK: True}))
        return run

    def test_a_foundation_packet_reaches_the_integrator_with_no_review_model_launch(self):
        candidate = self.candidate(self.pioneer, FOUNDATION)
        with closing(staging.connect(self.database)) as db:
            job = db.execute('SELECT job FROM packets WHERE id=?', (self.pioneer['job_id'],)).fetchone()[0]
        self.assertEqual(dispatch.workload_class(job, 'review'), 'native')
        self.assertEqual(dispatch.workload_class(job, 'implement'), 'foundation')   # its own bound, not a reviewer's slot
        calls = []
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution.backend, 'capacity_hold') as hold, \
                patch.object(execution, 'review_environment') as environment, \
                patch.object(execution, 'bounded_run', side_effect=self.runner_certifies(calls)):
            result = execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        hold.assert_not_called()
        environment.assert_not_called()
        argv, = calls
        self.assertIn('--certify-seed', argv)
        self.assertEqual(json.loads((self.root / 'review' / 'assignment.json').read_text()), self.pioneer)
        self.assertEqual(result['status'], 'reviewed')
        self.assertEqual(self.status(self.pioneer['job_id']), 'reviewed')
        start, = self.history('packet-review-started')
        self.assertEqual((start['mode'], start['reason']), ('native', 'foundation-editor'))
        event, = self.history('packet-reviewed')
        receipt = event['review']
        self.assertEqual(event['implementation_digest'], event['reviewed_digest'])
        self.assertEqual((receipt['execution']['profile'], receipt['execution']['reason']),
                         ('native-foundation-review', 'foundation-editor'))
        self.assertIn('No model review', receipt['result']['summary'])
        self.assertEqual(receipt['foundation_review']['editor_profile'], FOUNDATION)
        # The runner's check and audit applied the serialized-boundary rule; the handoff repeats it only if so.
        self.assertIs(receipt[contract.BOUNDARY_CHECK], True)
        # The handoff's check repeats the Git review and rereads the runner's retained certification.
        foundation_review.require_review(self.repo, self.pioneer, candidate, receipt)
        self.assertFalse(class_review.trusted_execution(receipt['execution']))
        self.assertFalse(profiles.trusted_role_execution('opus-packet-review', receipt['execution']))
        with closing(staging.connect(self.database)) as db:
            self.assertEqual([c['id'] for c in integrator.candidates(db)], [self.pioneer['job_id']])

    def test_the_handoff_accepts_the_no_model_review_only_for_a_foundation_packet(self):
        candidate = self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=self.runner_certifies([])):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.db = self.database
        self.validate_handoff(self.pioneer['job_id'], self.root)
        prove = lambda: handoff.proof(self.db, self.batch, self.repo, self.base)
        result = prove()
        self.assertEqual(result['status'], 'accepted-handoff')
        self.assertEqual(result['candidate_lineage'][0]['commit'], candidate['commit'])
        self.edit_history('packet-review-started', lambda value: value.pop('reason'))
        with self.assertRaisesRegex(ValueError, 'no-model review start'):
            prove()
        self.edit_history('packet-review-started', lambda value: value.update(reason='foundation-editor'))
        state = self.root / 'review' / 'jobs' / self.pioneer['job_id'] / 'state.json'
        state.write_text(state.read_text().replace('"certified"', '"native-foundation-review"'))
        with self.assertRaisesRegex(ValueError, 'did not certify|certification'):
            prove()

    def test_the_integrators_turn_repeats_the_handoffs_foundation_review(self):
        """Batch edd316af's foundation review failed only at the handoff, after a passing turn; the turn runs it now."""
        self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=self.runner_certifies([])):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.db = self.database
        self.validate_handoff(self.pioneer['job_id'], self.root)
        manifest = json.loads(json.dumps(self.receipt['manifest']))

        def in_turn():
            with closing(staging.connect(self.db)) as db:
                (_, refusal), = handoff.candidate_proofs(db, self.batch, manifest, self.repo)
            return refusal

        self.assertIsNone(in_turn())
        state = self.root / 'review' / 'jobs' / self.pioneer['job_id'] / 'state.json'
        state.write_text(state.read_text().replace('"certified"', '"native-foundation-review"'))
        with self.assertRaises(ValueError) as refused:
            handoff.proof(self.db, self.batch, self.repo, self.base)
        self.assertEqual(in_turn(), str(refused.exception))

    def test_a_review_recorded_before_the_template_rules_tightened_still_proves_its_candidate(self):
        """Batch edd316af (2026-09-24): enters-gain-life became a declared shape after its foundation's native
        review, so repeating that review under the new rule refused the handoff although the consolidated
        tree carried the template. The review is repeated without the rules it predates; the proposal is held
        to them instead."""
        candidate = self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=self.runner_certifies([])):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.db = self.database
        self.validate_handoff(self.pioneer['job_id'], self.root)
        receipt = self.history('packet-reviewed')[0]['review']
        self.assertNotIn('templates', receipt['foundation_review'])
        tightened = ValueError('add a class template for the family')
        real = foundation_review.foundation_template.committed_templates
        # The rule now demands a template of the candidate, which the proposal (the consolidated tree) has.
        on_candidate = lambda repo, commit, job: (_ for _ in ()).throw(tightened) if commit == candidate['commit'] \
            else real(repo, commit, job)
        with patch.object(foundation_review.foundation_template, 'committed_templates', side_effect=on_candidate):
            foundation_review.require_review(self.repo, self.pioneer, candidate, receipt)
            self.assertEqual(handoff.proof(self.db, self.batch, self.repo, self.base)['status'], 'accepted-handoff')
        # A proposal without it is refused at the handoff, as the integrator's to repair: the batch reopens.
        with patch.object(foundation_review.foundation_template, 'committed_templates', side_effect=tightened):
            with self.assertRaisesRegex(handoff.ProposalRefused, "handoff proposal lacks .* class template"):
                handoff.proof(self.db, self.batch, self.repo, self.base)
            # The turn checks the proposal through its report check on HEAD, not through the candidate proof.
            with closing(staging.connect(self.db)) as db:
                self.assertEqual(handoff.candidate_proofs(db, self.batch, self.receipt['manifest'], self.repo),
                                 [(self.pioneer['job_id'], None)])
        # Every other recorded fact is still repeated exactly.
        altered = json.loads(json.dumps(receipt))
        altered['foundation_review']['changed_paths'] = altered['foundation_review']['changed_paths'][:-1]
        with self.assertRaisesRegex(ValueError, 'differs from a fresh review'):
            foundation_review.require_review(self.repo, self.pioneer, candidate, altered)

    def test_a_review_recorded_before_shape_rows_had_to_compose_still_proves_its_candidate(self):
        """Batch dd05377a (2026-09-26): the dies-draw and enters-pump-target foundations were reviewed with their
        templates just before shape rows had to declare "composition": "executed", and repeating the reviews
        under that rule refused the handoff although the merged tree declared it. A review is repeated under
        the composition rule only if it recorded that rule; the proposal is held to it either way."""
        candidate = self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=self.runner_certifies([])):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        receipt = self.history('packet-reviewed')[0]['review']
        templates = {'dies-draw': ['dies-draw-template']}
        uncomposed = ValueError('declare "composition": "executed" in the subject contract of every template row')

        def rules(repo, commit, job, *, composition=True):
            if composition and commit == candidate['commit']:
                raise uncomposed
            return templates

        before = json.loads(json.dumps(receipt))
        before['foundation_review']['templates'] = templates
        with patch.object(foundation_review.foundation_template, 'committed_templates', side_effect=rules):
            foundation_review.require_review(self.repo, self.pioneer, candidate, before)
            # A review that recorded the rule is still held to it.
            after = json.loads(json.dumps(before))
            after['foundation_review'][foundation_review.COMPOSITION] = True
            with self.assertRaisesRegex(ValueError, 'composition'):
                foundation_review.require_review(self.repo, self.pioneer, candidate, after)
        # A fresh review records the rule it applied, so it cannot be repeated under a weaker one.
        with patch.object(foundation_review.foundation_template, 'committed_templates', return_value=templates), \
                patch.object(foundation_review.foundation_template, 'committed_classification'):
            fresh = foundation_review.review(self.repo, self.pioneer, candidate)
            self.assertIs(fresh[foundation_review.COMPOSITION], True)
            self.assertNotIn(foundation_review.COMPOSITION,
                             foundation_review.review(self.repo, self.pioneer, candidate, composition=False))
            claimed = json.loads(json.dumps(before))
            del claimed['foundation_review']['templates']
            claimed['foundation_review'][foundation_review.COMPOSITION] = True
            with self.assertRaisesRegex(ValueError, 'differs from a fresh review'):
                foundation_review.require_review(self.repo, self.pioneer, candidate, claimed)

    def test_a_luna_packet_still_gets_its_model_review(self):
        self.candidate(self.consumer, 'luna-edit')
        with closing(staging.connect(self.database)) as db:
            job = db.execute('SELECT job FROM packets WHERE id=?', (self.consumer['job_id'],)).fetchone()[0]
        self.assertEqual(dispatch.workload_class(job, 'review'), 'review')
        self.assertEqual(dispatch.workload_class(job, 'implement'), 'implement')
        calls = []
        def model(argv, **_):
            calls.append(argv)
            raise RuntimeError('model review runner reached')
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution.backend, 'capacity_hold', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=model), \
                self.assertRaisesRegex(RuntimeError, 'model review runner reached'):
            execution.run_packet_review(self.database, self.consumer['job_id'], self.root / 'review')
        argv, = calls
        self.assertNotIn('--certify-seed', argv)
        self.assertIn('--seed-candidate', argv)
        assignment = json.loads((self.root / 'review' / 'assignment.json').read_text())
        self.assertEqual(assignment['execution_profile'], 'opus-packet-review')
        start, = self.history('packet-review-started')
        self.assertNotIn('mode', start)

    def test_a_failed_check_is_an_ordinary_review_failure_that_never_waits_on_a_model(self):
        self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=execution.subprocess.CalledProcessError(1, 'gates')), \
                self.assertRaises(execution.subprocess.CalledProcessError):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.assertEqual(self.status(self.pioneer['job_id']), 'review-failed')
        self.assertEqual(self.history('packet-reviewed'), [])
        held = {'channel': 'openai', 'capacity_hold': {}}
        with patch.object(execution, 'stage_channel_hold', return_value=held):
            with self.assertRaisesRegex(ValueError, 'retains no draft'):
                execution.retry(self.database, 'packet-review', self.pioneer['job_id'], 'again', resume_draft=True)
            self.assertEqual(execution.retry(self.database, 'packet-review', self.pioneer['job_id'], 'again')['status'],
                             'candidate')

    def test_failed_native_check_can_resume_its_seed_as_a_metered_model_repair(self):
        self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=execution.subprocess.CalledProcessError(2, 'check')):
            with self.assertRaises(execution.subprocess.CalledProcessError):
                execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        state = self.root / 'review' / 'jobs' / self.pioneer['job_id'] / 'state.json'
        state.parent.mkdir(parents=True, exist_ok=True)
        state.write_text(json.dumps({'stage': 'native-foundation-review'}))
        checkpoint = {'verification': 'unverified', 'sha256': 'a' * 64, 'attempt_id': 'native-attempt'}
        with patch.object(execution, 'retained_draft', return_value=(checkpoint, b'checkpoint')) as retained:
            result = execution.retry(self.database, 'packet-review', self.pioneer['job_id'],
                                     'Fix the missing rule evidence in the retained seed',
                                     resume_draft=True, repair_with_model=True)
        self.assertEqual(result['status'], 'candidate')
        self.assertEqual(retained.call_args.kwargs['assignment']['execution_profile'], FOUNDATION)
        with closing(staging.connect(self.database)) as db:
            self.assertTrue(execution.resources.model_repair(db, self.pioneer['job_id']))
            note = json.loads(db.execute("SELECT payload FROM history WHERE kind='stage-retry' "
                "ORDER BY id DESC LIMIT 1").fetchone()[0])
        self.assertEqual(note['draft_checkpoint'], checkpoint)
        self.assertTrue(note['repair_with_model'])
        self.assertTrue(note['native_seed_draft'])
        self.assertEqual(dispatch.workload_class(json.dumps(self.pioneer), 'review', model_repair=True), 'review')
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'review_environment', side_effect=RuntimeError('model review selected')) as model:
            with self.assertRaisesRegex(RuntimeError, 'model review selected'):
                execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'model-review')
        model.assert_called_once()
        # The model reviewer's guidance carries the retry reason and the template opt-out measurement.
        guidance = []

        def reviewer(argv, **_):
            guidance.append(Path(argv[argv.index('--guidance-file') + 1]).read_text())
            raise RuntimeError('reviewer launched')
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'review_environment', return_value=({}, False)), \
                patch.object(execution.backend, 'capacity_hold', return_value=None), \
                patch.object(execution, 'retained_draft', return_value=(checkpoint, b'checkpoint')), \
                patch.object(execution, 'bounded_run', side_effect=reviewer), \
                self.assertRaisesRegex(RuntimeError, 'reviewer launched'):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'model-review-2')
        text, = guidance
        self.assertIn('Fix the missing rule evidence in the retained seed', text)
        self.assertIn('Template opt-out check', text)
        self.assertIn('legend-rule holds 2 pending cards, none of which a class template could cover', text)

    def test_a_native_refusal_before_its_runner_becomes_a_model_repair_seeded_from_the_candidate(self):
        """Foundation corpus-fnd-e49a88ac (2026-10-16): the template opt-out check refused unleash before the runner
        started, so no native state or seed draft existed and `--repair-with-model` could not reach a model."""
        self.candidate(self.pioneer, FOUNDATION)
        refusal = ValueError('declares "template": "none" for a family most of whose pending cards a class '
                             'template could cover')
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(foundation_review, 'opt_outs', side_effect=refusal), \
                patch.object(execution, 'bounded_run', side_effect=AssertionError('the runner started')):
            with self.assertRaises(ValueError):
                execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.assertEqual(self.status(self.pioneer['job_id']), 'review-failed')
        self.assertFalse((self.root / 'review' / 'jobs').exists())
        with self.assertRaisesRegex(ValueError, 'retained no draft'):
            execution.retry(self.database, 'packet-review', self.pioneer['job_id'], 'Declare the template',
                            resume_draft=True, repair_with_model=True)
        result = execution.retry(self.database, 'packet-review', self.pioneer['job_id'], 'Declare the template',
                                 repair_with_model=True)
        self.assertEqual(result['status'], 'candidate')
        with closing(staging.connect(self.database)) as db:
            self.assertTrue(execution.resources.model_repair(db, self.pioneer['job_id']))
            note = json.loads(db.execute("SELECT payload FROM history WHERE kind='stage-retry' "
                "ORDER BY id DESC LIMIT 1").fetchone()[0])
        self.assertNotIn('draft_checkpoint', note)
        launched = []

        def reviewer(argv, **_):
            launched.append(argv)
            raise RuntimeError('reviewer launched')
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'review_environment', return_value=({}, False)), \
                patch.object(execution.backend, 'capacity_hold', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=reviewer), \
                self.assertRaisesRegex(RuntimeError, 'reviewer launched'):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'model-review')
        argv, = launched
        self.assertIn('--seed-candidate', argv)
        self.assertNotIn('--resume-draft', argv)

    def test_a_native_failure_inside_its_runner_still_needs_its_seed_draft(self):
        self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=execution.subprocess.CalledProcessError(2, 'check')):
            with self.assertRaises(execution.subprocess.CalledProcessError):
                execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        state = self.root / 'review' / 'jobs' / self.pioneer['job_id'] / 'state.json'
        state.parent.mkdir(parents=True, exist_ok=True)
        state.write_text(json.dumps({'stage': 'native-foundation-review'}))
        with self.assertRaisesRegex(ValueError, 'retained draft'):
            execution.retry(self.database, 'packet-review', self.pioneer['job_id'], 'again', repair_with_model=True)

    def test_the_review_rejects_a_candidate_its_foundation_editor_did_not_make(self):
        candidate = self.candidate(self.pioneer, 'luna-edit')
        with self.assertRaisesRegex(ValueError, 'foundation editor lane receipt'):
            foundation_review.review(self.repo, self.pioneer, candidate)
        with self.assertRaisesRegex(ValueError, 'foundation-role packet'):
            foundation_review.review(self.repo, self.consumer, candidate)
        good = {**candidate, 'execution': profiles.lane_receipt(FOUNDATION, prompt='card-agent-open-prompt-v1.txt')}
        evidence = foundation_review.review(self.repo, self.pioneer, good)
        for change in ({'changed_paths': []}, {'tree': '0' * 40}, {'base_commit': '0' * 40}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                foundation_review.review(self.repo, self.pioneer, {**good, **change})
        state = self.root / 'state.json'
        state.write_text(json.dumps({'stage': 'certified', 'reviewed_without_model': True,
                                     'certified_tree': good['tree'], 'checks': ['check', 'gates', 'audit']}))
        evidence['certification'] = foundation_review.certification(state, good)
        receipt = foundation_review.receipt(self.pioneer['job_id'], good, evidence)
        foundation_review.require_review(self.repo, self.pioneer, good, receipt)
        state.write_text(json.dumps({'stage': 'certified', 'reviewed_without_model': True,
                                     'certified_tree': good['tree'], 'checks': ['check', 'audit']}))
        with self.assertRaisesRegex(ValueError, 'did not certify'):
            foundation_review.require_review(self.repo, self.pioneer, good, receipt)
        template = {**receipt, 'execution': {**receipt['execution'], 'profile': class_review.PROFILE}}
        with self.assertRaisesRegex(ValueError, 'receipt is incomplete'):
            foundation_review.require_receipt(self.pioneer['job_id'], good, template)

    def test_a_receipt_recorded_before_moves_named_their_source_still_matches(self):
        """corpus-fnd-60c183c7 moved a compiler file into vizier-content-magic; its receipt named only the destination."""
        staging.git(self.repo, 'checkout', '-q', '--detach', self.base)
        source = self.repo / 'crates/vizier-content-magic-compiler/src/subtypes.txt'
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text(''.join(f'Subtype{n}\n' for n in range(40)))
        staging.git(self.repo, 'add', '--all')
        staging.git(self.repo, 'commit', '-qm', 'Fixture subtypes')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        job = {**self.pioneer, 'base_ref': self.base}

        def move(repo):
            destination = repo / 'crates/vizier-content-magic/src/subtypes.txt'
            destination.parent.mkdir(parents=True, exist_ok=True)
            source.rename(destination)

        # The fixture helper lists changed paths the way the old runner did, with rename detection on.
        with patch.object(staging, 'candidate'):
            legacy = self.candidate(job, FOUNDATION, edit=move)
        self.assertIn('crates/vizier-content-magic/src/subtypes.txt', legacy['changed_paths'])
        self.assertNotIn('crates/vizier-content-magic-compiler/src/subtypes.txt', legacy['changed_paths'])
        evidence = foundation_review.review(self.repo, job, legacy)
        self.assertEqual(evidence['changed_paths'],
                         sorted([*legacy['changed_paths'], 'crates/vizier-content-magic-compiler/src/subtypes.txt']))
        current = {**legacy, 'changed_paths': evidence['changed_paths']}
        self.assertEqual(foundation_review.review(self.repo, job, current)['changed_paths'],
                         evidence['changed_paths'])
        short = {**legacy, 'changed_paths': legacy['changed_paths'][1:]}
        with self.assertRaisesRegex(ValueError, 'misreports its changed paths'):
            foundation_review.review(self.repo, job, short)

    def test_a_family_foundation_is_refused_until_it_registers_its_family(self):
        """Registry entries with `proof: []` for lifelink and deathtouch left every later card a pioneer."""
        def unregistered(repo):
            registry = repo / 'policy/proven-features.json'
            registry.write_text(registry.read_text() + '\n')   # changed, but it registers nothing
        candidate = self.candidate(self.pioneer, FOUNDATION, unregistered)
        with self.assertRaisesRegex(ValueError, 'register legend-rule'):
            foundation_review.review(self.repo, self.pioneer, candidate)
        # The native review refuses it before the runner certifies anything: an ordinary review failure.
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=AssertionError('runner reached')), \
                self.assertRaisesRegex(ValueError, 'register legend-rule'):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.assertEqual(self.status(self.pioneer['job_id']), 'review-failed')

    def test_an_untemplated_declaration_the_pending_pool_contradicts_fails_the_review(self):
        """The fixture registers the legend rule `"template": "none"`; its pending cards decide whether that holds."""
        candidate = self.candidate(self.pioneer, FOUNDATION)
        # Legendary keyword-only creatures are covered by their keywords' templates, not the legend rule's.
        self.pool = [legend(f'Legend {index}') for index in range(12)]
        self.assertEqual(foundation_review.opt_outs(self.repo, self.pioneer, candidate)['legend-rule']['coverable'], 0)
        # A family that holds its cards by text they print whole is another matter.
        self.pool = [legend(f'Legend {index}', 'Legend rule', 'Creature \u2014 Bird', ('Legend rule',))
                     for index in range(12)] + [legend('Lord', 'Legend rule. Draw a card.', keywords=())]
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=AssertionError('runner reached')), \
                self.assertRaisesRegex(ValueError, 'legend-rule holds 13 pending cards, 12 of which'):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        self.assertEqual(self.status(self.pioneer['job_id']), 'review-failed')
        failure, = self.history('packet-review-failed')
        self.assertIn('add the class template', failure['error'])

    def test_the_review_records_what_it_measured_and_the_handoff_does_not_remeasure(self):
        candidate = self.candidate(self.pioneer, FOUNDATION)
        calls = []
        with patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=self.runner_certifies(calls)):
            result = execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        measured = result['review']['foundation_review'][foundation_review.OPT_OUTS]
        self.assertEqual(measured['legend-rule']['cards'], 2)
        with patch.object(opt_out, 'report', side_effect=AssertionError('remeasured')):
            foundation_review.require_review(self.repo, self.pioneer, candidate, result['review'])

    def test_a_family_foundation_citing_a_case_it_lacks_is_refused(self):
        missing = self.candidate(self.pioneer, FOUNDATION, lambda repo: self.register(repo, case=False))
        with self.assertRaisesRegex(ValueError, 'cites foundation cases that do not exist'):
            foundation_review.review(self.repo, self.pioneer, missing)

    def test_a_foundation_registering_an_unclassified_family_is_refused(self):
        """Batch 0054367c registered entering tapped under two new names that nothing classified."""
        def register_unclassified(repo):
            self.register(repo)
            registry = repo / 'policy/proven-features.json'
            value = json.loads(registry.read_text())
            value['features'].append({'name': 'fixture-unclassified', 'description': 'storm (CR 702.40)',
                                      'keywords': ['fixture-unclassified'], 'proof': []})
            registry.write_text(json.dumps(value) + '\n')
        candidate = self.candidate(self.pioneer, FOUNDATION, register_unclassified)
        with self.assertRaisesRegex(ValueError, 'classify fixture-unclassified in policy/proven-features.json'):
            foundation_review.review(self.repo, self.pioneer, candidate)

    def test_a_family_foundation_that_registers_its_family_is_accepted(self):
        candidate = self.candidate(self.pioneer, FOUNDATION)
        evidence = foundation_review.review(self.repo, self.pioneer, candidate)
        self.assertEqual(evidence['registered'], {'legend-rule': [self.CASE]})
        # The editor's own check runs the registered proof, and its audit refuses an unregistered family.
        worktree = self.root / 'registered'
        staging.git(self.repo, 'worktree', 'add', '-q', '--detach', str(worktree), candidate['commit'])
        self.assertEqual(foundation_family.worktree_proof(worktree, self.pioneer), {'legend-rule': [self.CASE]})
        (worktree / 'compliance/cases/foundation/08-rules/legend-rule-keeps-the-newest.check').unlink()
        with self.assertRaisesRegex(ValueError, 'do not exist'):
            foundation_family.worktree_proof(worktree, self.pioneer)
        self.assertEqual(foundation_family.worktree_proof(worktree, self.consumer), {})
        # An integration that drops the entry is refused by the same Git-object check its report runs.
        with self.assertRaisesRegex(ValueError, 'register legend-rule'):
            foundation_family.committed_proof(self.repo, self.base, self.pioneer)
        self.assertEqual(foundation_family.committed_proof(self.repo, self.base, self.consumer), {})

    def keyword_pioneer(self):
        """The pioneer planned as a keyword family too: it claims trample and its class template."""
        job = json.loads(json.dumps(self.pioneer))
        job['claims']['semantic'] = sorted(job['claims']['semantic'] + ['feature:trample', 'template:trample'])
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE packets SET job=? WHERE id=?', (json.dumps(job), job['job_id']))
        return job

    def register_trample(self, repo):
        """The legend rule's registration, with the trample cases the fixture registry already cites."""
        self.register(repo)
        entry = next(entry for entry in json.loads((repo / 'policy/proven-features.json').read_text())['features']
                     if entry['name'] == 'trample')
        for case in entry['proof']:
            path = repo / 'compliance/cases/foundation/03-combat' / case.split('.')[-1]
            path.parent.mkdir(parents=True, exist_ok=True)
            path.with_suffix('.mtg').write_text(f'id = "{case}";\n')
            path.with_suffix('.check').write_text('legal;\n')

    def test_a_keyword_family_foundation_is_refused_until_it_declares_its_class_template(self):
        job = self.keyword_pioneer()

        def untemplated(repo):
            self.register_trample(repo)
            registry = repo / 'policy/proven-features.json'
            value = json.loads(registry.read_text())
            entry = next(entry for entry in value['features'] if entry['name'] == 'trample')
            for key in ('subject', 'subject_contract', 'player_damage'):
                entry.pop(key)
            entry['substitutable'] = False
            registry.write_text(json.dumps(value) + '\n')
        candidate = self.candidate(job, FOUNDATION, untemplated)
        with self.assertRaisesRegex(ValueError, 'add a class template for trample'):
            foundation_review.review(self.repo, job, candidate)
        # A family no template expresses needs none: the legend rule's own packet is reviewed as before.
        self.assertNotIn('templates', foundation_review.review(
            self.repo, self.pioneer, {**candidate, 'claims': self.pioneer['claims']}))

    def test_a_keyword_family_foundation_with_its_template_records_it(self):
        job = self.keyword_pioneer()
        candidate = self.candidate(job, FOUNDATION, self.register_trample)
        evidence = foundation_review.review(self.repo, job, candidate)
        self.assertEqual(evidence['templates'],
                         {'trample': ['foundation.combat.trample_reaches_player_after_blocker_leaves']})

    def test_a_foundation_editors_draft_parks_instead_of_going_to_a_model_reviewer(self):
        self.assertIsNone(execution.handoff_unfinished(self.database, self.repo, self.pioneer['job_id'],
                                                       self.root / 'missing'))

    def test_the_remote_model_reviewer_never_takes_a_foundation_packet(self):
        self.candidate(self.pioneer, FOUNDATION)
        with patch.object(remote, 'channel_hold', return_value=None):
            with self.assertRaisesRegex(ValueError, "foundation packet's review is native"):
                remote.prepare(self.database, self.pioneer['job_id'], self.root / 'remote')
            self.assertEqual(remote.prepare_next(self.database, self.root / 'remote'), {'status': 'idle'})

    def test_the_no_model_review_holds_a_build_slot_and_no_model_slot(self):
        role_tests.FoundationRoutingTests.authority(self)
        self.candidate(self.pioneer, FOUNDATION)
        with patch.object(execution, 'bounded_run', side_effect=OSError('stop here')), \
                self.assertRaises(OSError):
            execution.run_packet_review(self.database, self.pioneer['job_id'], self.root / 'review')
        review, = self.history('fleet-resource-reserved')
        self.assertEqual((review['stage'], review['reservation']['resources']), ('packet-review', {'class': 1}))

    def test_a_foundation_review_launches_only_where_its_role_is_bound(self):
        self.candidate(self.pioneer, FOUNDATION)
        def tick(roles, host):
            with ExitStack() as stack:
                stack.enter_context(patch.dict(os.environ, bindings(self.root, roles)))
                self.dispatch_patches(stack, host, hold={'kind': 'usage-limit'})
                return dispatch.tick(self.database, self.root / f'dispatch-{host}-{len(roles)}', 1)
        unbound = tick(['luna-edit'], 'ralph')
        self.assertEqual([(item['job_id'], item['role']) for item in unbound['unlaunchable']],
                         [(self.pioneer['job_id'], 'review')])
        # Its checks need no model credential: they run on the staging host wherever the role is placed
        # (2026-09-30: alpha may hold the foundation editors), and the runner exempts them from placement.
        launched, = tick(['luna-edit', FOUNDATION], 'local')['launched']
        self.assertEqual((launched['job_id'], launched['role']), (self.pioneer['job_id'], 'review'))


class FoundationReviewVisibilityTests(unittest.TestCase):
    def test_the_dashboard_shows_the_no_model_review_from_its_start(self):
        staging_view = {'read_at': '2026-09-22T20:00:00+00:00', 'batches': [], 'packets': [
            dashboard_tests.packet('p-checking', 'reviewing', [2], editor_profile=FOUNDATION, stage='prepared',
                                   model='gpt-6-sol', started_at='2026-09-22T19:30:00+00:00'),
            dashboard_tests.packet('p-review', 'reviewing', [3], editor_profile='luna-edit', stage='reviewing',
                                   model='gpt-6-sol', started_at='2026-09-22T19:35:00+00:00')]}
        result = overlay(dashboard_tests.legacy(['Unscheduled'] * 4), staging_view)
        roles = {e['job']: (e['kind'], e['role'], e['model']) for e in result['executions'] if e.get('job')}
        self.assertEqual(roles['p-checking'],
                         ('staging-reviewer', 'Reviewed without a model (foundation editor)', None))
        self.assertEqual(roles['p-review'], ('staging-reviewer', 'Packet reviewer-editor', 'gpt-6-sol'))

    def test_capacity_waits_count_no_large_model_for_the_no_model_review(self):
        staged = {'config': {}, 'batches': [], 'packets': [
            {'id': 'check', 'status': 'candidate'}, {'id': 'review', 'status': 'candidate'}]}
        capacity = {'usage': {'model': 0, 'astra': 5}, 'limits': {'model': 12, 'astra': 5},
                    'paused': False, 'supervisor_reserved': True}
        self.assertEqual(set(capacity_waits(staged, capacity, {'check': FOUNDATION})), {'optimistic:packet:review'})


if __name__ == '__main__':
    unittest.main()
