"""The staging integrator unit and its model worker, with real Git and fakes for models."""

from contextlib import closing
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_integrator_worker as worker
import card_agent_reports as reports
from card_agent_fixtures import OPTIMISTIC as fixtures


class Fixture:
    """Staging with a bare `origin` whose main is the staging base.

    It wraps the staging fixture instead of subclassing it, so the loader
    doesn't collect the staging tests a second time.
    """

    def __init__(self):
        self.case = fixtures.OptimisticTests()

    def __getattr__(self, name):
        return getattr(self.case, name)

    def setUp(self):
        self.case.setUp()
        self.origin = self.root / 'origin.git'
        subprocess.run(('git', 'init', '-q', '--bare', str(self.origin)), check=True)
        self.git('remote', 'add', 'origin', str(self.origin))
        self.git('push', '-q', 'origin', f'{self.base}:refs/heads/main')
        self.config = {'database': str(self.db), 'legacy_database': str(self.root / 'legacy.sqlite'),
                       'repo': str(self.repo.resolve()), 'ledger': str(self.root / 'ledger'),
                       'state_dir': str(self.root / 'integrator'), 'min_wait_seconds': 0}

    def status(self, batch=None):
        with closing(staging.connect(self.db)) as db:
            if batch is None:
                return db.execute('SELECT status FROM batches ORDER BY rowid DESC').fetchone()[0]
            return db.execute('SELECT status FROM batches WHERE id=?', (batch,)).fetchone()[0]

    def events(self, kind):
        with closing(staging.connect(self.db)) as db:
            return [json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=? ORDER BY id', (kind,))]

    def resolve(self, request, text='consolidated helper\n'):
        """Do what an integrator does: finish every merge and commit one tree."""
        root = self.root / f"resolve-{request['batch']}-{request['round']}"
        self.git('worktree', 'add', '-q', '--detach', str(root), request['head'])
        for commit in request['candidates']:
            subprocess.run(('git', 'merge', '-q', '--no-ff', '-m', 'merge', commit), cwd=root,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        (root / self.path).write_text(text)
        staging.git(root, 'add', '-A')
        staging.git(root, 'commit', '-qm', 'Integrate candidates', '--allow-empty')
        commit = staging.git(root, 'rev-parse', 'HEAD')
        report = {'target': commit, 'manifest_digest': request['manifest_digest'],
                  'obligations': request['manifest']['obligations'],
                  'resolutions': {key: 'One canonical helper serves both cards.'
                                  for key in request['manifest']['overlaps']},
                  'remaining_duplication': []}
        return commit, report

    def advance_main(self, text='upstream change\n', path='README.md'):
        root = self.root / 'upstream'
        if not root.exists():
            self.git('worktree', 'add', '-q', '--detach', str(root), self.base)
        destination = root / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text)
        staging.git(root, 'add', '-A')
        staging.git(root, 'commit', '-qm', 'Upstream change')
        commit = staging.git(root, 'rev-parse', 'HEAD')
        self.git('push', '-q', 'origin', f'{commit}:refs/heads/main')
        return commit


def failing_validation():
    return (patch('card_agent_snapshots.materialize'), patch.object(execution, 'normalize_publication'),
            patch.object(execution, 'validation_commands',
                         return_value=[(sys.executable, '-c', 'print("clippy: name too similar"); raise SystemExit(1)')]))


class ReopenTests(unittest.TestCase):
    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        job = self.f.job()
        staging.admit(self.f.db, job)
        self.f.candidate(job, 'implementation\n')
        self.root = self.f.root / 'merge'
        self.batch = staging.freeze(self.f.db, [job['job_id']], self.f.base, self.root)
        prepared = staging.prepare(self.f.db, self.batch)
        self.manifest = json.loads(Path(prepared['packet']).read_text())

    def seal(self):
        return staging.seal(self.f.db, self.batch, {
            'target': staging.git(self.root, 'rev-parse', 'HEAD'),
            'manifest_digest': staging.digest(self.manifest), 'obligations': self.manifest['obligations'],
            'resolutions': {}, 'remaining_duplication': []})

    def fail_validation(self):
        patches = failing_validation()
        with patches[0], patches[1], patches[2]:
            with self.assertRaises(subprocess.CalledProcessError):
                execution.validate(self.f.db, self.batch)

    def test_failed_validation_returns_to_the_integrator_on_the_same_worktree(self):
        self.seal()
        with self.assertRaisesRegex(ValueError, 'failed validation or review'):
            execution.reopen(self.f.db, self.batch, 'not failed yet')
        self.fail_validation()
        result = execution.reopen(self.f.db, self.batch, 'clippy failed', {'log': 'x.log'})
        self.assertEqual((result['status'], result['reopen_number']), ('merging', 1))
        self.assertEqual(self.f.status(self.batch), 'merging')
        event = self.f.events('consolidation-reopened')[-1]
        self.assertEqual((event['from'], event['evidence']), ('validation-failed', {'log': 'x.log'}))

    def test_reopen_budget_is_bounded(self):
        for number in range(execution.MAX_REOPENS):
            self.seal()
            with closing(staging.connect(self.f.db)) as db, db:
                db.execute("UPDATE batches SET status='review-rejected' WHERE id=?", (self.batch,))
            execution.reopen(self.f.db, self.batch, f'review {number}')
            (self.root / 'round.txt').write_text(str(number))
            staging.git(self.root, 'add', '-A')
            staging.git(self.root, 'commit', '-qm', f'Fix round {number}')
        self.seal()
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='review-rejected' WHERE id=?", (self.batch,))
        with self.assertRaisesRegex(ValueError, 'budget exhausted'):
            execution.reopen(self.f.db, self.batch, 'one too many')

    def test_a_batch_sealed_twice_still_proves_its_handoff(self):
        self.seal()
        self.fail_validation()
        execution.reopen(self.f.db, self.batch, 'clippy failed')
        (self.root / self.f.path).write_text('implementation, fixed by the integrator\n')
        staging.git(self.root, 'commit', '-qam', 'Fix the lint the validator found')
        receipt = self.seal()
        self.assertEqual(len(self.f.events('consolidation-sealed')), 2)
        receipt['proposal_commit'] = receipt['commit']
        log = self.f.root / 'check.log'
        log.write_text('completed successfully\n')
        receipt['normalization'] = [{'command': ['trusted-normalization'], 'log': reports.describe(log),
                                     'commit': receipt['commit']} for _ in range(3)]
        gate = self.f.root / 'gate.json'
        gate.write_text(json.dumps({'schema_version': 1, 'lane': 'required',
            'verification_lane': 'production-integration', 'failures': [], 'failed_stage': None,
            'worktree_changed': False, 'budgets_enforced': True, 'git': {'commit': receipt['commit']},
            'stages': [{'name': name, 'result_code': 0} for name in sorted(baseline.STAGES)]}))
        receipt['validation'] = {'commit': receipt['commit'], 'tree': receipt['tree'],
            'checks': [{'command': ['focused'], 'log': reports.describe(log)}] * 3 + [
                {'command': ['scripts/verify.sh', '--report', str(gate)], 'log': reports.describe(log)}],
            'gate': reports.describe(gate), 'gate_proof': baseline.gate_proof(self.f.repo, receipt['commit'], gate)}
        receipt['status'] = 'validated-consolidation'
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",
                       (json.dumps(receipt), self.batch))
            staging.record(db, 'combined-validation-passed',
                           {'batch': self.batch, 'receipt_digest': staging.digest(receipt)})
        proof = handoff.proof(self.f.db, self.batch, self.f.repo, self.f.base)
        self.assertEqual(proof['commit'], receipt['commit'])


class UnitTests(unittest.TestCase):
    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        self.jobs = [self.f.job(), self.f.job('beta', 2)]
        for job, text in zip(self.jobs, ('helper_a\n', 'helper_b\n')):
            staging.admit(self.f.db, job)
            self.f.candidate(job, text)

    def tick(self):
        return integrator.tick(self.config)

    def integrate(self):
        request = integrator.next_request(self.config)
        self.assertEqual(request['kind'], 'integrate')
        commit, report = self.f.resolve(request, f"round {request['round']}\n")
        return request, integrator.submit(self.config, request['batch'], request['round'], commit, report)

    def test_waits_for_more_candidates_while_editors_are_running(self):
        waiting = self.f.job('gamma', 3)
        staging.admit(self.f.db, waiting)
        result = integrator.tick({**self.config, 'min_wait_seconds': 3600})
        self.assertEqual((result['status'], result['ready'], result['editing']), ('collecting', 2, 1))
        self.assertEqual(integrator.next_request(self.config), {'kind': 'idle', 'retired': []})

    def test_freezes_a_batch_and_asks_for_its_integration(self):
        result = self.tick()
        self.assertEqual(result['status'], 'requested')
        self.assertEqual(self.f.status(), 'conflict')
        request = integrator.next_request(self.config)
        self.assertEqual((request['kind'], request['round'], request['cause']), ('integrate', 1, 'merge'))
        self.assertIn('merge conflict', request['feedback'])
        self.assertEqual(sorted(request['candidates']),
                         sorted(json.loads(p)['commit'] for p in self.candidates()))
        refs = staging.git(self.f.repo, 'for-each-ref', '--format=%(refname)', f"refs/vizier/integration/{request['batch']}")
        self.assertIn(f"refs/vizier/integration/{request['batch']}/head", refs.splitlines())
        self.assertEqual(self.tick()['status'], 'waiting-for-integrator')

    def candidates(self):
        with closing(staging.connect(self.f.db)) as db:
            return [r[0] for r in db.execute("SELECT candidate FROM packets")]

    def test_a_submission_is_sealed_on_the_batch_worktree(self):
        self.tick()
        request, result = self.integrate()
        self.assertEqual(result['status'], 'sealed')
        self.assertEqual(self.f.status(), 'review-required')
        with closing(staging.connect(self.f.db)) as db:
            row = db.execute('SELECT worktree FROM batches').fetchone()
        self.assertEqual(staging.git(row[0], 'status', '--porcelain'), '')
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')

    def test_a_bad_submission_goes_back_to_the_same_integrator(self):
        self.tick()
        request = integrator.next_request(self.config)
        commit, report = self.f.resolve(request)
        missing = staging.git(self.f.repo, 'rev-parse', f'{commit}^')
        result = integrator.submit(self.config, request['batch'], 1, missing, {**report, 'target': missing})
        self.assertEqual(result['status'], 'rejected')
        self.assertIn('does not contain', result['error'])
        again = integrator.next_request(self.config)
        self.assertEqual((again['round'], again['cause']), (2, 'submission'))
        self.assertIn('rejected your submission', again['feedback'])
        with self.assertRaisesRegex(ValueError, 'another exact commit or report'):
            integrator.submit(self.config, request['batch'], 1, commit, report)

    def test_failed_validation_feeds_the_log_back_to_the_integrator(self):
        self.tick()
        self.integrate()
        patches = failing_validation()
        with patches[0], patches[1], patches[2]:
            self.assertEqual(self.tick()['status'], 'validation-failed')
        result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'validation'))
        request = integrator.next_request(self.config)
        self.assertIn('clippy: name too similar', request['feedback'])
        self.assertEqual(self.f.status(), 'merging')
        _, sealed = self.integrate()
        self.assertEqual(sealed['status'], 'sealed')

    def test_operational_validation_failure_goes_to_the_supervisor(self):
        self.tick()
        self.integrate()
        patches = list(failing_validation())
        patches[2] = patch.object(execution, 'validation_commands', return_value=[
            (sys.executable, '-c', 'print("OSError: No space left on device"); raise SystemExit(1)')])
        with patches[0], patches[1], patches[2]:
            self.tick()
        self.assertEqual(self.tick()['status'], 'blocked')
        self.assertEqual(self.f.status(), 'validation-failed')

    def test_validated_batch_publishes_without_a_late_review(self):
        self.tick()
        request, _ = self.integrate()
        batch = request['batch']

        def validated(database, identity):
            with closing(staging.connect(database)) as db, db:
                db.execute("UPDATE batches SET status='validated-handoff' WHERE id=?", (identity,))
            return {}
        with patch.object(execution, 'validate', side_effect=validated):
            self.assertEqual(self.tick()['status'], 'validated')
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')
        import card_agent_optimistic_publication as publication
        with patch.object(handoff, 'proof') as proof, patch.object(publication, 'publish') as publish, \
                patch.object(publication, 'settle', return_value={'next_base': 'n' * 40}) as settle:
            result = self.tick()
        self.assertEqual(result['status'], 'settled')
        # The fake publication has no durable settlement/resource evidence.
        # Cache refusal must not turn successful publication into another retry.
        self.assertEqual(result['released_caches']['status'], 'retained')
        self.assertEqual(proof.call_args.args[3], self.f.base)
        self.assertEqual(publish.call_args.kwargs['expected_main'], self.f.base)
        self.assertEqual(settle.call_args.kwargs['expected_main'], self.f.base)
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'publication-completed', {'batch': batch})
        with patch.object(publication, 'publish') as publish, \
                patch.object(publication, 'settle', return_value={'next_base': 'n' * 40}):
            self.tick()
        publish.assert_not_called()

    def validated_handoff(self):
        self.tick()
        request, _ = self.integrate()

        def validated(database, identity):
            with closing(staging.connect(database)) as db, db:
                db.execute("UPDATE batches SET status='validated-handoff' WHERE id=?", (identity,))
            return {}
        with patch.object(execution, 'validate', side_effect=validated):
            self.assertEqual(self.tick()['status'], 'validated')
        return request['batch']

    def test_a_handoff_refusal_of_the_proposal_returns_it_to_the_integrator(self):
        # Batch edd316af blocked after three identical handoff failures an operator had to clear; a refusal
        # the tree can repair is the next round's feedback instead.
        batch = self.validated_handoff()
        import card_agent_optimistic_publication as publication
        refusal = handoff.ProposalRefused('add a class template for enters-gain-life in policy/proven-features.json')
        with patch.object(handoff, 'proof', side_effect=refusal), patch.object(publication, 'publish') as publish:
            result = self.tick()
        publish.assert_not_called()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'handoff'))
        self.assertEqual(self.f.status(batch), 'merging')
        self.assertEqual(self.f.events(integrator.BLOCKED), [])
        request = integrator.next_request(self.config)
        self.assertIn('add a class template for enters-gain-life', request['feedback'])
        self.assertIn('--checks final', request['feedback'])
        reopened, = self.f.events('consolidation-reopened')
        self.assertEqual((reopened['from'], reopened['evidence']['kind']), ('validated-handoff', 'handoff'))
        _, sealed = self.integrate()
        self.assertEqual(sealed['status'], 'sealed')

    def test_a_handoff_refusal_of_anything_but_the_proposal_still_blocks(self):
        self.validated_handoff()
        import card_agent_optimistic_publication as publication
        with patch.object(handoff, 'proof', side_effect=ValueError('candidate bundle digest changed')), \
                patch.object(publication, 'publish'):
            statuses = [self.tick()['status'] for _ in range(3)]
        self.assertEqual(statuses, ['step-failed', 'step-failed', 'blocked'])
        self.assertEqual(self.f.events('consolidation-reopened'), [])

    def test_a_retained_publication_intent_is_never_reopened(self):
        batch = self.validated_handoff()
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'publication-intended', {'batch': batch})
        with self.assertRaisesRegex(ValueError, 'publication intent'):
            execution.reopen(self.f.db, batch, 'refused', {})
        self.assertEqual(self.f.status(batch), 'validated-handoff')

    def test_another_owners_publication_turn_holds_instead_of_blocking(self):
        batch = self.validated_handoff()
        import card_agent_optimistic_publication as publication
        waiting = publication.PublicationHeld('an earlier ready legacy lane has the next publication turn')
        with patch.object(handoff, 'proof'), patch.object(publication, 'publish', side_effect=waiting):
            statuses = [self.tick()['status'] for _ in range(4)]
        self.assertEqual(statuses, ['held'] * 4)
        self.assertEqual(self.f.events(integrator.FAILED), [])
        self.assertEqual(self.f.status(batch), 'validated-handoff')

    def test_a_paused_staging_holds_the_retarget_instead_of_blocking(self):
        self.tick()
        request, _ = self.integrate()
        self.f.advance_main()
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        statuses = [self.tick()['status'] for _ in range(4)]
        self.assertEqual(statuses, ['held'] * 4)
        self.assertEqual(self.f.events(integrator.FAILED), [])
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=0')
        self.assertEqual(self.tick()['retargeted_from'], request['batch'])

    def test_moved_main_retargets_and_reseals_a_clean_forward_merge(self):
        self.tick()
        request, _ = self.integrate()
        main = self.f.advance_main()
        result = self.tick()
        self.assertEqual(result['retargeted_from'], request['batch'])
        self.assertTrue(result['automatic'])
        self.assertEqual(self.f.status(request['batch']), 'target-superseded')
        successor = result['batch']
        self.assertEqual(self.f.status(successor), 'review-required')
        with closing(staging.connect(self.f.db)) as db:
            manifest = json.loads(db.execute('SELECT manifest FROM batches WHERE id=?', (successor,)).fetchone()[0])
        self.assertEqual(manifest['target'], main)

    def test_an_automatic_reseal_is_validated_even_where_preflights_are_adopted(self):
        """auto_seal drops the old tree's preflight, so adoption has nothing to adopt; batch 8c7dbf1e2f blocked on
        "KeyError: 'preflight'" (2026-10-15) when main moved during its predecessor's handoff."""
        self.tick()
        self.integrate()
        self.f.advance_main()
        successor = self.tick()['batch']
        config = integrator.configuration({**self.config, 'require_preflight': True, 'adopt_preflight': True,
                                           'workflow_receipt': '/tested-workflow.json'})
        validated = []

        def validate(database, identity):
            validated.append(identity)
            with closing(staging.connect(database)) as db, db:
                db.execute("UPDATE batches SET status='validated-handoff' WHERE id=?", (identity,))
            return {}
        with patch.object(execution, 'validate', side_effect=validate):
            self.assertEqual(integrator.step_validate(config, successor)['status'], 'validated')
        self.assertEqual(validated, [successor])

    def test_repeated_step_failures_block_until_the_supervisor_unblocks(self):
        self.tick()
        self.integrate()
        with patch.object(integrator, 'step_validate', side_effect=RuntimeError('disk vanished')):
            with patch.dict(integrator.STEPS, {'review-required': integrator.step_validate}):
                statuses = [self.tick()['status'] for _ in range(3)]
        self.assertEqual(statuses, ['step-failed', 'step-failed', 'blocked'])
        self.assertEqual(self.tick()['status'], 'blocked')
        self.assertEqual(integrator.next_request(self.config)['status'], 'blocked')
        batch = integrator.status(self.config)['active']['batch']
        integrator.unblock(self.config, batch, 'supervisor freed disk')
        with patch.object(execution, 'validate', return_value={'status': 'held', 'reason': 'capacity'}):
            self.assertEqual(self.tick()['status'], 'held')

    def test_round_budget_blocks_instead_of_looping(self):
        config = {**self.config, 'max_rounds': 1}
        integrator.tick(config)
        request = integrator.next_request(config)
        commit, report = self.f.resolve(request)
        result = integrator.submit(config, request['batch'], 1, commit, {**report, 'obligations': {}})
        self.assertEqual(result['next']['status'], 'blocked')
        self.assertEqual(integrator.tick(config)['status'], 'blocked')

    def test_unblocking_grants_a_fresh_round_allowance(self):
        """Rounds before an unblock belong to the failure the operator cleared.

        reopen() already counts this way. Without it here an unblock cannot
        help: the next request re-blocks on a count it could not reset, which
        is how batch e604ed6b stayed stuck at eight of eight.

        Only the budget resets. The round a request carries stays monotonic,
        because open_request tells a live request from an answered one by that
        number: a second round 1 matched the batch's first submission, so the
        unit read its own request as already answered and asked for another
        every tick.
        """
        config = {**self.config, 'max_rounds': 1}
        integrator.tick(config)
        request = integrator.next_request(config)
        commit, report = self.f.resolve(request)
        result = integrator.submit(config, request['batch'], 1, commit, {**report, 'obligations': {}})
        self.assertEqual(result['next']['status'], 'blocked')
        integrator.unblock(config, request['batch'], 'cause fixed and deployed')
        resumed = integrator.tick(config)
        self.assertEqual(resumed['status'], 'requested')
        # The allowance reset; the number did not reuse the answered round 1.
        self.assertEqual(resumed['round'], 2)
        self.assertEqual(resumed['cause'], 'operator')
        self.assertIn('cause fixed and deployed', resumed['feedback'])
        self.assertIn('The executor rejected your submission:', resumed['feedback'])

    def test_an_integrator_can_report_the_batch_blocked(self):
        self.tick()
        request = integrator.next_request(self.config)
        result = integrator.submit(self.config, request['batch'], 1, '0' * 40, {'blocked': 'Beta needs a new design'})
        self.assertEqual(result['status'], 'blocked')
        self.assertIn('Beta needs a new design', self.f.events(integrator.BLOCKED)[-1]['reason'])
        guidance = 'Use the existing typed card-name carrier and repair the evaluator in this turn.'
        integrator.unblock(self.config, request['batch'], guidance)
        self.assertEqual(self.tick()['status'], 'requested')
        resumed = integrator.next_request(self.config)
        self.assertEqual((resumed['round'], resumed['cause']), (2, 'operator'))
        self.assertIn(guidance, worker.prompt(resumed, resumed=True))
        # The unblock belongs to this repair. A later semantic rejection must
        # retain its own findings instead of receiving stale operator advice.
        integrator.submit(self.config, request['batch'], 2, '0' * 40, {'blocked': 'Needs an external input'})
        with closing(staging.connect(self.f.db)) as db:
            self.assertIsNone(integrator.recovered(db, request['batch']))

    def test_config_is_checked(self):
        for broken in ({}, {**self.config, 'batch_size': integrator.MAX_MODEL_PACKETS + 1},
                       {**self.config, 'repo': 'relative'}, {**self.config, 'surprise': 1},
                       {**self.config, 'cases_only_batch_size': staging.MAX_BATCH_PACKETS + 1},
                       {**self.config, 'min_cases_only_batch': 0}, {**self.config, 'max_kind_wait_seconds': '3h'},
                       {**self.config, 'min_cases_only_batch': 5, 'cases_only_batch_size': 4}):
            with self.subTest(broken=broken), self.assertRaises(ValueError):
                integrator.configuration(broken)
        with self.assertRaisesRegex(ValueError, 'differs from the staging repository'):
            integrator.tick({**self.config, 'repo': str(self.f.root)})
        # The deployed files predate the kind settings and keep working on their defaults.
        checked = integrator.configuration(self.config)
        self.assertEqual((checked['min_cases_only_batch'], checked['cases_only_batch_size'], checked['max_kind_wait_seconds']),
                         (2, 12, 3 * 3600))
        self.assertEqual(integrator.configuration({**self.config, 'cases_only_batch_size': 16})['cases_only_batch_size'], 16)
        # Product validation and publication left with the hosted service; a config naming either is refused.
        for key in ('publish_products', 'validation_products'):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, 'needs exactly'):
                integrator.configuration({**self.config, key: None})

class WorkerTests(unittest.TestCase):
    """The worker against the real unit, with SSH and the model replaced."""

    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        for job, text in zip((self.f.job(), self.f.job('beta', 2)), ('helper_a\n', 'helper_b\n')):
            staging.admit(self.f.db, job)
            self.f.candidate(job, text)
        integrator.tick(self.f.config)
        self.config = worker.configuration({
            'ssh': 'ralph', 'remote_executor': '/remote', 'remote_config': '/remote/config.json',
            'remote_repo': str(self.f.repo.resolve()), 'remote_database': str(self.f.db),
            'state_dir': str(self.f.root / 'worker')})
        self.turns = []

    def remote(self, config, *arguments, stdin=None, timeout=None):
        if arguments[0] == 'next':
            return integrator.next_request(self.f.config)
        if arguments[0].startswith('resource-'):
            import card_agent_integrator_resources as resources
            function = {'resource-acquire': resources.acquire, 'resource-release': resources.release,
                        'resource-check': resources.require_parent}[arguments[0]]
            return function(self.f.config, json.loads(stdin))
        batch, number, commit = arguments[1], int(arguments[3]), arguments[5]
        return integrator.submit(self.f.config, batch, number, commit, json.loads(stdin))

    def agent(self, replies):
        def turn(config, directory, root, text, attempt):
            attempt.mkdir(parents=True)
            self.turns.append(text)
            log = attempt / 'agent.log'
            log.write_text('')
            reply = replies.pop(0)
            if reply == 'merge':
                request = integrator.next_request(self.f.config)
                for commit in request['candidates']:
                    subprocess.run(('git', 'merge', '-q', '--no-ff', '-m', 'merge', commit), cwd=root,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                (root / self.f.path).write_text('one helper\n')
                staging.git(root, 'add', '-A')
                staging.git(root, 'commit', '-qm', 'Integrate')
                head = staging.git(root, 'rev-parse', 'HEAD')
                return 0, json.dumps({'target': head, 'manifest_digest': request['manifest_digest'],
                                      'obligations': request['manifest']['obligations'],
                                      'resolutions': {k: 'one owner' for k in request['manifest']['overlaps']},
                                      'remaining_duplication': []}), log
            return 0, reply, log
        return turn

    def run_once(self, replies):
        with patch.object(worker, 'remote', side_effect=self.remote), \
                patch.object(worker, 'remote_url', return_value=str(self.f.repo.resolve())), \
                patch.object(worker, 'ROOT', self.f.repo), \
                patch.object(worker, 'run_agent', side_effect=self.agent(replies)), \
                patch.object(worker.backend, 'capacity_hold', return_value=None):
            return worker.once(self.config)

    def test_integrates_and_submits_after_a_local_correction(self):
        result = self.run_once(['not json', 'merge'])
        self.assertEqual(result['status'], 'sealed')
        self.assertIn('not the report JSON', self.turns[1])
        self.assertEqual(self.f.status(), 'review-required')
        self.assertEqual(self.run_once([])['status'], 'idle')

    def test_a_turn_that_never_reports_blocks_the_batch(self):
        result = self.run_once(['{}', '{}', '{}'])
        self.assertEqual(result['status'], 'blocked')
        self.assertEqual(len(self.turns), 3)

    def test_capacity_hold_does_not_prepare_a_worktree_or_start_an_attempt(self):
        def remote(config, *arguments, stdin=None, timeout=None):
            if arguments[0] == 'resource-acquire':
                return {'status': 'held', 'reason': 'fleet occupied', 'intent': json.loads(stdin)}
            return self.remote(config, *arguments, stdin=stdin)
        with patch.object(worker, 'remote', side_effect=remote), \
                patch.object(worker, 'repository', side_effect=AssertionError('capacity hold created a clone')), \
                patch.object(worker, 'run_agent', side_effect=AssertionError('capacity hold started a model')), \
                patch.object(worker.backend, 'capacity_hold', return_value=None):
            self.assertEqual(worker.once(self.config)['status'], 'held')
        state = Path(self.config['state_dir'])
        self.assertEqual(list(state.rglob('attempt-*')), [])
        self.assertEqual(len(self.f.events(integrator.REQUESTED)), 1)
        self.assertEqual(self.f.events(integrator.SUBMITTED), [])

    def test_a_turn_refused_after_the_shared_login_was_replaced_holds_no_channel(self):
        """2026-10-25: an integrator turn started at 13:13 died at 17:18 on the token a 16:48 `codex login`
        invalidated, and its hold stopped every Codex launch on the host, a review's continuation included."""
        stale = ('ERROR codex_api::endpoint::responses_websocket: failed to connect to websocket: HTTP error: '
                 '401 Unauthorized, url: wss://chatgpt.com/backend-api/codex/responses\n'
                 '{"type":"turn.failed","error":{"message":"Your access token could not be refreshed because you '
                 'have since logged out or signed in to another account. Please sign in again."}}')
        codex_home = self.f.root / 'codex'
        codex_home.mkdir()
        login = codex_home / 'auth.json'
        login.write_text('{}')
        os.utime(login, (1000, 1000))
        hold_path = self.f.root / 'openai-hold.json'

        def turn(relogin):
            def run(config, directory, root, text, attempt):
                attempt.mkdir(parents=True)
                self.turns.append(text)
                if relogin:
                    login.write_text('{}')  # the operator's new login lands while this session runs
                    # Filesystem mtime resolution need not distinguish this write
                    # from the launch. Model an unambiguously later login.
                    rewritten_at = worker.time.time() + 60
                    os.utime(login, (rewritten_at, rewritten_at))
                (attempt / 'agent.log').write_text(stale)
                return 1, '', attempt / 'agent.log'
            return run

        for relogin in (True, False):
            with self.subTest(relogin=relogin), \
                    patch.dict(os.environ, {'CODEX_HOME': str(codex_home),
                                            'VIZIER_OPENAI_CAPACITY_HOLD': str(hold_path)}), \
                    patch.object(worker, 'remote', side_effect=self.remote), \
                    patch.object(worker, 'remote_url', return_value=str(self.f.repo.resolve())), \
                    patch.object(worker, 'ROOT', self.f.repo), \
                    patch.object(worker, 'run_agent', side_effect=turn(relogin)):
                # Each subtest starts with a login older than this launch.
                os.utime(login, (1000, 1000))
                result = worker.once(self.config)
                self.assertEqual(result['status'], 'held')
                self.assertIn('Codex login refused', result['reason'])
                state = Path(self.config['state_dir'])
                self.assertEqual(list(state.rglob('attempt-*')), [])  # the attempt budget does not count it
                if relogin:
                    self.assertIsNone(result['until'])
                    self.assertFalse(hold_path.exists())
                else:
                    # A session that loaded the current login and is refused still holds the channel.
                    self.assertIsNotNone(result['until'])
                    self.assertEqual(json.loads(hold_path.read_text())['kind'], 'authentication')
        self.assertEqual(len(list(Path(self.config['state_dir']).rglob('capacity-*'))), 2)

    def test_lost_submit_response_replays_after_the_unit_has_advanced(self):
        original = self.remote
        lost = False
        def remote(config, *arguments, stdin=None, timeout=None):
            nonlocal lost
            result = original(config, *arguments, stdin=stdin)
            if arguments[0] == 'submit' and not lost:
                lost = True
                raise RuntimeError('SSH response lost after seal')
            return result
        with patch.object(self, 'remote', side_effect=remote):
            with self.assertRaisesRegex(RuntimeError, 'response lost after seal'):
                self.run_once(['merge'])
            self.assertEqual(self.f.status(), 'review-required')
            original_batch = self.f.events(integrator.SUBMITTED)[0]['batch']
            # Main can move repeatedly while a completed response is in transit.
            # The old response must replay without reopening either successor.
            for number in (1, 2):
                target = self.f.advance_main(f'bot improvement {number}\n', 'crates/bot.rs')
                successor = integrator.tick(self.f.config)
                self.assertTrue(successor['automatic'])
            with closing(staging.connect(self.f.db)) as db:
                current = integrator.active(db)
                manifest = json.loads(current['manifest'])
                self.assertEqual(manifest['target'], target)
                self.assertEqual(staging.git(current['worktree'], 'show', 'HEAD:crates/bot.rs'), 'bot improvement 2')
                before = db.execute('SELECT COUNT(*) FROM history').fetchone()[0]
            replay = self.run_once([])
            self.assertEqual((replay['status'], replay['batch']), ('sealed', original_batch))
            with closing(staging.connect(self.f.db)) as db:
                self.assertEqual(db.execute('SELECT COUNT(*) FROM history').fetchone()[0], before)
                self.assertEqual(integrator.active(db)['id'], current['id'])
        self.assertEqual(len(self.turns), 1)
        self.assertEqual(len(self.f.events(integrator.SUBMITTED)), 1)
        # A later real conflict must reconnect the model to the original local
        # session even though neither automatic successor started a model.
        self.f.advance_main('new bot-side implementation\n', self.f.path)
        self.assertEqual(integrator.tick(self.f.config)['status'], 'requested')
        request = integrator.next_request(self.f.config)
        self.assertEqual(len(request['continuation_batches']), 3)
        self.assertEqual(request['continuation_batches'][-1], original_batch)
        self.assertEqual(request['continuation_batches'][0], current['id'])

    def test_a_failed_push_resumes_transport_without_another_model(self):
        original = worker.git
        lost = False
        def git(root, *arguments):
            nonlocal lost
            if arguments[0] == 'push' and not lost:
                lost = True
                raise RuntimeError('push connection lost')
            return original(root, *arguments)
        with patch.object(worker, 'git', side_effect=git):
            with self.assertRaisesRegex(RuntimeError, 'push connection lost'):
                self.run_once(['merge'])
            self.assertEqual(self.run_once([])['status'], 'sealed')
        self.assertEqual(len(self.turns), 1)

    def test_a_worker_on_the_unit_host_calls_the_unit_directly(self):
        local = worker.configuration({**self.config, 'ssh': worker.LOCAL})
        self.assertEqual(worker.remote_url(local), local['remote_repo'])
        self.assertEqual(worker.remote_url(self.config), 'ssh://ralph' + self.config['remote_repo'])
        done = subprocess.CompletedProcess((), 0, stdout='{"kind": "idle"}', stderr='')
        with patch.object(worker.subprocess, 'run', return_value=done) as run:
            self.assertEqual(worker.remote(local, 'next'), {'kind': 'idle'})
            self.assertEqual(run.call_args.args[0][:2], ['python3', '/remote/scripts/card-agent-optimistic-integrator.py'])
            worker.remote(self.config, 'next')
            self.assertEqual(run.call_args.args[0][0], 'ssh')

    def test_a_worker_takes_only_its_roles(self):
        with self.assertRaises(ValueError):
            worker.configuration({**self.config, 'roles': ['review']})

    def test_the_reviewer_gets_local_copies_of_the_executor_evidence(self):
        import hashlib
        log = self.f.root / 'gate.log'
        log.write_text('gate output\n')
        big = self.f.root / 'verify-report.json'
        big.write_text('x' * 64)
        prepared = {'job': {'evidence': [{'content': json.dumps({'validation': {
            'checks': [{'log': {'path': str(log), 'sha256': hashlib.sha256(log.read_bytes()).hexdigest(),
                                'bytes': log.stat().st_size}}],
            'gate': {'path': str(big), 'sha256': 'unchecked', 'size_bytes': 10 ** 9}}})}]}}
        directory = self.f.root / 'remote-evidence'
        local = worker.configuration({**self.config, 'ssh': worker.LOCAL})
        with patch.object(worker, 'EVIDENCE_BYTES', 16):
            self.assertEqual(worker.fetch_evidence(local, prepared, directory), directory)
        index = {item['remote']: item for item in json.loads((directory / 'index.json').read_text())}
        self.assertTrue(index[str(log)]['sha256_matches'])
        self.assertEqual(Path(index[str(log)]['local']).read_text(), 'gate output\n')
        self.assertEqual(Path(index[str(big)]['local']).read_bytes(), b'x' * 16)
        self.assertIn('last 16 bytes', index[str(big)]['note'])
        self.assertIsNone(worker.fetch_evidence(local, {'job': {'evidence': []}}, self.f.root / 'none'))

    def test_local_check_matches_the_unit_submit_rules(self):
        request = integrator.next_request(self.f.config)
        root = self.f.root / 'check'
        self.f.git('worktree', 'add', '-q', '--detach', str(root), request['head'])
        self.assertIn('HEAD must contain', worker.local_check(root, request, {
            'target': staging.git(root, 'rev-parse', 'HEAD')}))
        self.assertIsNone(worker.local_check(root, request, {'blocked': 'needs redesign'}))
        (root / 'stray.txt').write_text('x')
        self.assertIn('clean', worker.local_check(root, request, {'target': 'x'}))


if __name__ == '__main__':
    unittest.main()
