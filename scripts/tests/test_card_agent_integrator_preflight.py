"""A model can repair its exact seal report before spending a submission."""

from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_integrator_worker as worker
import test_card_agent_optimistic_integrator as fixtures


class PreflightTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        for job, text in zip((self.f.job(), self.f.job('beta', 2)), ('one\n', 'two\n')):
            staging.admit(self.f.db, job)
            self.f.candidate(job, text)
        integrator.tick(self.f.config)
        self.request = integrator.next_request(self.f.config)
        self.commit, self.report = self.f.resolve(self.request)
        self.root = self.f.root / f"resolve-{self.request['batch']}-{self.request['round']}"

    def snapshot(self):
        with closing(staging.connect(self.f.db)) as db:
            return {table: [tuple(r) for r in db.execute('SELECT * FROM ' + table)]
                    for table in ('history', 'batches', 'packets', 'reservations')}

    def worker_config(self):
        path = self.f.root / 'coordinator.json'
        path.write_text(json.dumps(self.f.config))
        return worker.configuration({
            'ssh': 'local', 'remote_executor': str(preflight.ROOT), 'remote_config': str(path),
            'remote_repo': self.f.config['repo'], 'remote_database': str(self.f.db),
            'state_dir': str(self.f.root / 'worker'), 'backend': 'codex', 'model': 'gpt-6-astra',
            'roles': ['integrate'], 'execution_mode': 'trusted-integrator',
        })

    def test_worker_uses_read_only_authority_rpc_without_opening_a_local_database(self):
        before = self.snapshot()
        config = self.worker_config()
        self.assertNotIn('database', config)
        with patch.object(preflight, 'readonly', side_effect=AssertionError('worker opened authority database')):
            result = preflight.run(config, self.request, self.root, self.report, remote_authority=True)
        self.assertEqual(result['status'], 'passed', result)
        self.assertEqual(result['binding']['commit'], self.commit)
        self.assertEqual(self.snapshot(), before)

    def test_a_whole_backlog_turn_may_run_twelve_hours_and_its_context_read_scales_with_the_batch(self):
        config = self.worker_config()
        self.assertEqual(worker.configuration({**config, 'timeout_seconds': 12 * 3600})['timeout_seconds'], 43200)
        with self.assertRaisesRegex(ValueError, r'timeout_seconds must be an integer in \[600, 43200\]'):
            worker.configuration({**config, 'timeout_seconds': 12 * 3600 + 1})
        small = worker.context_timeout(self.request)
        self.assertEqual(small, worker.CONTEXT_TIMEOUT_SECONDS
                         + worker.CONTEXT_TIMEOUT_PER_PACKET_SECONDS * len(self.request['manifest']['packets']))
        whole = {'manifest': {'packets': [{}] * 128}}
        self.assertGreaterEqual(worker.context_timeout(whole), 1800)
        live = preflight.context(self.f.config, self.request)
        with patch.object(worker, 'remote', return_value=live) as remote:
            self.assertEqual(preflight.authority(config, self.request, True), live)
        self.assertEqual(remote.call_args.kwargs['timeout'], small)

    def test_remote_outage_and_changed_tooling_return_diagnostics_without_submitting(self):
        before = self.snapshot()
        config = self.worker_config()
        with patch.object(worker, 'remote', side_effect=subprocess.TimeoutExpired(['ssh'], 10)):
            result = preflight.run(config, self.request, self.root, self.report, remote_authority=True)
        self.assertEqual(result['status'], 'failed')
        self.assertIn('timed out', result['failures'][0]['message'])
        live = preflight.context(self.f.config, self.request)
        for change in ({'tooling_input_digest': '0' * 64}, {'head': '0' * 40}):
            with self.subTest(change=change), patch.object(worker, 'remote', return_value={**live, **change}):
                result = preflight.run(config, self.request, self.root, self.report, remote_authority=True)
            self.assertEqual(result['status'], 'failed')
            self.assertIn('authority or tooling changed', result['failures'][0]['message'])
        self.assertEqual(self.snapshot(), before)

    def test_report_repair_before_submission_does_not_create_a_round(self):
        before = self.snapshot()
        report = copy.deepcopy(self.report)
        key = next(iter(report['resolutions']))
        report['resolutions'][key] = ' '
        failed = preflight.run(self.f.config, self.request, self.root, report)
        self.assertEqual(failed['status'], 'failed')
        self.assertIn('non-empty', failed['failures'][0]['message'])
        self.assertEqual(worker.local_check(self.root, self.request, report), failed['failures'][0]['message'])
        report['resolutions'][key] = 'Both cards now use the single shared implementation.'
        passed = preflight.run(self.f.config, self.request, self.root, report)
        self.assertEqual(passed['status'], 'passed')
        self.assertFalse(passed['submitted'])
        self.assertEqual(self.snapshot(), before)
        sealed = integrator.submit(self.f.config, self.request['batch'], self.request['round'], self.commit, report)
        self.assertEqual(sealed['status'], 'sealed')
        self.assertEqual(len(self.f.events(integrator.REQUESTED)), 1)
        self.assertEqual(self.f.events(integrator.REJECTED), [])

    def test_the_turn_sees_the_handoffs_refusal_of_a_frozen_candidate(self):
        """Report, and so full and final, carry the handoff's candidate proof, and say no tree fixes it."""
        import card_agent_optimistic_handoff as handoff
        live = preflight.context(self.f.config, self.request)
        # The claims narrow holds the tree to (`boundary_findings`): these card packets claim no boundary.
        self.assertEqual((live['handoff'], live['boundary_claims']), ([], {'boundaries': [], 'excused_paths': []}))
        with closing(staging.connect(self.f.db)) as db, db:
            row = db.execute("SELECT id,payload FROM history WHERE kind='packet-reviewed' ORDER BY id").fetchone()
            value = json.loads(row['payload'])
            value['review']['execution']['profile'] = 'luna-edit'
            db.execute('UPDATE history SET payload=? WHERE id=?', (json.dumps(value), row['id']))
        before = self.snapshot()
        with closing(staging.connect(self.f.db)) as db:
            (job, refusal), = [item for item in handoff.candidate_proofs(
                db, self.request['batch'], self.request['manifest'], self.f.config['repo']) if item[1]]
        self.assertIn('wrong role', refusal)
        failed = preflight.run(self.f.config, self.request, self.root, self.report)
        self.assertEqual(failed['status'], 'failed')
        message = failed['failures'][0]['message']
        self.assertIn(f'{job}: {refusal}', message)
        self.assertIn('no change to your tree clears', message)
        self.assertIn('report the batch blocked', message)
        remote = preflight.run(self.worker_config(), self.request, self.root, self.report, remote_authority=True)
        self.assertEqual(remote['failures'][0]['message'], message)
        live = preflight.live_context(self.f.config, self.request)
        self.assertEqual([item['message'] for item in live['handoff']], [message])
        with patch.object(preflight.execution, 'normalize_publication') as normalize:
            full = preflight.full(self.f.config, self.request, self.root, self.report, self.f.root / 'checks')
        self.assertEqual((full['status'], full['failures'][0]['message']), ('failed', message))
        normalize.assert_not_called()
        self.assertEqual(self.snapshot(), before)

    def test_semantic_preflight_names_engine_risks_without_rejecting_the_packet(self):
        paths = {
            'crates/vizier-rules/src/model.rs': 'pub enum ActionKind { SearchRegion }\n',
            'crates/vizier-magic/src/game/exile_play_permission.rs': 'Duration::Permanent\n',
            'crates/vizier-magic/src/game/mana_permission.rs': 'restrict payment\n',
            'fixtures/analysis/targeted-spells.vzc': 'changed cardpack\n',
        }
        for name, contents in paths.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(contents)
        staging.git(self.root, 'add', '.')
        staging.git(self.root, 'commit', '-qm', 'Add shared engine changes')
        request = copy.deepcopy(self.request)
        for obligation in request['manifest']['obligations'].values():
            for key in ('runtime_tests', 'foundation_cases', 'compiler_tests', 'roundtrip_tests'):
                obligation[key] = []

        result = preflight.semantic_risks(self.root, request)

        self.assertEqual(
            {risk['kind'] for risk in result['risks']},
            {'serialized-contract', 'object-lifecycle', 'payment-and-retained-state',
             'analysis-artifact-dependency', 'focused-coverage-gap'},
        )
        artifact = next(risk for risk in result['risks']
                        if risk['kind'] == 'analysis-artifact-dependency')
        self.assertIn('embedded cardpack hashes', artifact['required_review'])
        self.assertIn('do not send the packet back', result['risks'][-1]['required_review'])
        self.assertIn('suggested repair is not the specification', result['instruction'])

    def test_cli_returns_actionable_json_for_a_bad_report_and_its_repair(self):
        config, request, report = [self.f.root / name for name in ('config.json', 'request.json', 'report.json')]
        config.write_text(json.dumps(self.f.config))
        request.write_text(json.dumps(self.request))
        command = [sys.executable, str(preflight.ROOT / 'scripts/card-agent-integrator-preflight.py'),
                   '--config', str(config), '--request', str(request), '--root', str(self.root), '--report', str(report)]
        report.write_text('not JSON')
        result = subprocess.run(command, text=True, capture_output=True)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(json.loads(result.stdout)['failures'][0]['check'], 'input')
        report.write_text(json.dumps(self.report))
        result = subprocess.run(command, text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)['binding']['commit'], self.commit)

    def test_changed_request_and_retained_lineage_are_rejected_without_writes(self):
        before = self.snapshot()
        for change in ({'round': self.request['round'] + 1}, {'head': '0' * 40}, {'manifest_digest': '0' * 64}):
            with self.subTest(change=change):
                result = preflight.run(self.f.config, {**self.request, **change}, self.root, self.report)
                self.assertEqual(result['status'], 'failed')
                self.assertIn('request changed', result['failures'][0]['message'])
        self.assertEqual(self.snapshot(), before)

    def test_failed_full_check_is_repaired_in_turn_and_normalization_is_visible(self):
        before = self.snapshot()
        config = self.worker_config()
        def normalize(receipt, root, directory, **options):
            artifact = root / 'generated.txt'
            if not artifact.exists():
                artifact.write_text('normalized artifact')
                staging.git(root, 'add', 'generated.txt')
                staging.git(root, 'commit', '-qm', 'Normalize artifacts')
            receipt.update(commit=staging.git(root, 'rev-parse', 'HEAD'),
                           tree=staging.git(root, 'rev-parse', 'HEAD^{tree}'), normalization=[])
        command = (sys.executable, '-c',
                   "from pathlib import Path; import sys; "
                   "good=Path('repaired.txt').exists(); print('passed' if good else 'missing required repair'); "
                   "sys.exit(0 if good else 1)")
        def gate_proof(root, commit, path, *, base):
            self.assertEqual(base, self.request['target'])
            return {'tested_commit': commit}
        with patch('card_agent_snapshots.materialize'), \
                patch.object(preflight, 'admit_build'), \
                patch.object(preflight.execution, 'normalize_publication', side_effect=normalize), \
                patch.object(preflight.execution, 'validation_commands', return_value=[command]), \
                patch.object(preflight.reports, 'gate_report', return_value={'path': '/unused-gate.json'}), \
                patch.object(preflight.execution.baseline, 'gate_proof', side_effect=gate_proof):
            failed = preflight.full(config, self.request, self.root, self.report, self.f.root / 'checks',
                                    remote_authority=True)
            self.assertEqual(failed['status'], 'failed')
            self.assertEqual(failed['failures'][0]['command'], list(command))
            self.assertTrue(any('missing required repair' in Path(log['path']).read_text() for log in failed['logs']))
            self.assertTrue((self.root / 'generated.txt').exists())
            (self.root / 'repaired.txt').write_text('fixed')
            staging.git(self.root, 'add', 'repaired.txt')
            staging.git(self.root, 'commit', '-qm', 'Fix the diagnostic')
            report = {**self.report, 'target': staging.git(self.root, 'rev-parse', 'HEAD')}
            passed = preflight.full(config, self.request, self.root, report, self.f.root / 'checks',
                                    remote_authority=True)
        self.assertEqual(passed['status'], 'passed', passed)
        self.assertEqual(passed['report']['target'], passed['binding']['commit'])
        self.assertEqual(passed['receipt']['validation']['commit'], passed['binding']['commit'])
        self.assertEqual(passed['changed_python_tests'], [])   # the batch changed no Python test or script
        self.assertEqual(self.snapshot(), before)

    def test_proof_boundary_refusal_happens_before_any_normalization_build(self):
        import card_agent_integrator_characterization as characterization
        before = self.snapshot()
        path = self.root / characterization.legacy.BASELINE
        path.parent.mkdir(parents=True)
        path.write_text('{}')
        staging.git(self.root, 'add', '.')
        staging.git(self.root, 'commit', '-qm', 'Add retained proof fixture')
        report = {**self.report, 'target': staging.git(self.root, 'rev-parse', 'HEAD')}
        with patch.object(characterization, 'boundary', side_effect=ValueError('protected retained case changed')), \
                patch.object(preflight.execution, 'normalize_publication') as normalize:
            result = preflight.full(self.f.config, self.request, self.root, report, self.f.root / 'checks')
        self.assertEqual(result['status'], 'failed')
        self.assertIn('protected retained case', result['failures'][0]['message'])
        normalize.assert_not_called()
        self.assertEqual(self.snapshot(), before)

    def test_disk_admission_failure_retains_turn_without_preparing_or_building(self):
        before = self.snapshot()
        command = preflight.admission_command(self.root)
        with patch.object(preflight.execution, 'bounded_run',
                          side_effect=subprocess.CalledProcessError(1, command)), \
                patch('card_agent_snapshots.materialize') as materialize, \
                patch.object(preflight.execution, 'normalize_publication') as normalize, \
                patch.object(preflight.execution, 'check_normalized') as validate:
            result = preflight.full(self.worker_config(), self.request, self.root,
                                    self.report, self.f.root / 'checks', remote_authority=True)
        self.assertEqual(result['status'], 'failed')
        self.assertFalse(result['submitted'])
        self.assertEqual(result['failures'][0]['command'], command)
        self.assertTrue(any(Path(item['path']).name == 'admission.log' for item in result['logs']))
        materialize.assert_not_called()
        normalize.assert_not_called()
        validate.assert_not_called()
        self.assertEqual(self.snapshot(), before)

    def test_full_preflight_does_not_build_the_retired_review_job(self):
        # No independent review follows a validated batch since 2026-09-15, so full preflight no longer proves
        # the review job: a transport refusal must not fail it, and the job is not built at all.
        before = self.snapshot()
        with patch('card_agent_snapshots.materialize'), \
                patch.object(preflight, 'admit_build'), \
                patch.object(preflight.execution, 'normalize_publication'), \
                patch.object(preflight.execution, 'check_normalized'), \
                patch.object(preflight.execution, 'review_job',
                             side_effect=ValueError('review evidence exceeds transport bound')) as review_job:
            passed = preflight.full(self.worker_config(), self.request, self.root, self.report,
                                    self.f.root / 'checks', remote_authority=True)
            self.assertEqual(passed['status'], 'passed', passed)
            review_job.assert_not_called()
        self.assertEqual(self.snapshot(), before)


if __name__ == '__main__':
    unittest.main()
