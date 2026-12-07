"""One signed preflight crosses sealing/validation without a second execution."""

from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_integrator_attestation as attestation
import card_agent_integrator_lease as lease
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_integrator_worker as worker
import card_agent_preflight_adoption as adoption
import card_agent_preflight_bundle as bundle
import card_agent_preflight_executor as executor
import card_agent_preflight_producers as producers
import card_agent_preflight_signing as signing
import card_agent_reports as reports
import test_card_agent_integrator_attestation as fixtures


class AdoptionTests(unittest.TestCase):
    def test_policy_mismatch_holds_before_any_model_or_filesystem_work(self):
        with patch.object(worker, 'run_agent', side_effect=AssertionError('started a model')):
            result = worker.integrate({'adopt_preflight': False},
                {'batch': 'fixture', 'round': 1, 'preflight_adoption': True})
        self.assertEqual(result['status'], 'held')
        self.assertIn('policies differ', result['reason'])

    def test_rebound_wording_reaches_existing_review_and_publication_without_revalidation(self):
        self.test_signed_pass_is_adopted_once_with_original_normalization_and_tamper_checks(rebind_report=True)

    def test_already_adopted_validation_survives_clean_review_runtime_upgrade(self):
        self.test_signed_pass_is_adopted_once_with_original_normalization_and_tamper_checks(upgrade_review=True)

    def test_signed_pass_is_adopted_once_with_original_normalization_and_tamper_checks(
            self, *, rebind_report=False, upgrade_review=False):
        f = fixtures.AttestationTests()
        f.setUp()
        self.addCleanup(f.doCleanups)
        root = f.root
        config = integrator.configuration({**f.config, 'adopt_preflight': True, 'require_preflight': True,
                  'workflow_receipt': '/fixture-workflow-receipt.json'})
        initial = f.f.commit
        commits = []
        for index in range(2):
            staging.git(root, 'commit', '-qm', f'Normalize fixture {index}', '--allow-empty')
            commits.append(staging.git(root, 'rev-parse', 'HEAD'))
        commit, tree = commits[-1], staging.git(root, 'rev-parse', 'HEAD^{tree}')
        report = {**f.report, 'target': commit}
        tools = {**attestation.tooling_binding(), 'clean_inputs': True}
        self.enterContext(patch.object(attestation, 'tooling_binding', return_value=tools))
        self.enterContext(patch.object(adoption, 'tooling_binding', return_value=tools))
        self.enterContext(patch.object(integrator, 'tested_tooling', return_value=tools['input_digest']))
        result = copy.deepcopy(f.result)
        result['directory'] = str(f.path.parent.resolve())
        result['binding'] = preflight.check_report(config, f.request, root, report)
        result['report'] = report
        receipt = result['receipt']
        receipt.update(commit=commit, tree=tree, proposal_commit=initial, review=f.report)
        receipt['normalization'] = [
            {'command': ['normalize', str(index)], 'commit': normalized, 'log': reports.describe(f.log)}
            for index, normalized in enumerate([commits[0], commit, commit])]
        validation = receipt['validation']
        validation.update(commit=commit, tree=tree)
        gate = Path(validation['gate']['path'])
        gate_value = json.loads(gate.read_text())
        gate_value['git']['commit'] = commit
        gate.write_text(json.dumps(gate_value))
        validation['gate'] = reports.describe(gate)
        validation['gate_proof'] = baseline.gate_proof(root, commit, gate)
        validation['checks'] = [dict(step) for step in validation['checks']]
        validation['checks'][-1]['command'] = ['scripts/verify.sh', '--report', str(gate)]
        f.path.write_text(json.dumps(result))
        resource = {'status': 'unmetered', 'intent': {'token': 'integrator-' + 'b' * 32,
                    'request': lease.request_binding(f.request)}}
        private, public = signing.generate()
        self.enterContext(patch.object(producers.resources, 'require_parent', return_value=resource))
        groups = [{'pgid': 100 + index, 'stopped': True, 'command': step['command'], 'evidence': 'fixture stopped'}
                  for index, step in enumerate(receipt['normalization'] + validation['checks'])]
        archive = f.f.f.root.resolve() / 'complete.tar'
        saved = bundle.create(f.path, f.request, root, report, resource['intent']['token'], private, groups, archive)
        if rebind_report:
            runner = executor.Executor(config, f.request, root, f.checks, resource['intent']['token'], private)
            runner.remember(result, groups)
            report = copy.deepcopy(report)
            report['summary'] = 'Updated explanation of the same tested normalized source.'
            report['resolutions'][next(iter(report['resolutions']))] += ' Shared ownership is preserved.'
            authority = preflight.authority
            with patch.object(preflight, 'authority', side_effect=lambda config, request, remote:
                              authority(config, request, False)), \
                    patch.object(preflight, 'full', side_effect=AssertionError('duplicate deterministic work')):
                rebound = runner.run(report)
            self.assertTrue(rebound['reused_completed_preflight'])
            saved = rebound['producer_evidence']
            archive = Path(saved['archive']['path'])
        with self.assertRaisesRegex(ValueError, 'unique registered'):
            adoption.ingest(config, archive)
        registered = producers.register(config, {'resource': resource, 'public_key': public})
        self.assertEqual(registered['status'], 'registered')
        with self.assertRaisesRegex(ValueError, 'key or reservation changed'):
            producers.register(config, {'resource': resource, 'public_key': signing.generate()[1]})
        self.assertEqual(adoption.ingest(config, archive)['status'], 'retained')
        # A lost upload reply reuses one immutable retained record.
        adoption.ingest(config, archive)
        self.assertEqual(len(list((Path(config['state_dir']) / 'preflight-evidence').glob('import-*'))), 1)
        with closing(staging.connect(config['database'])) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM history WHERE kind=?', (adoption.RETAINED,)).fetchone()[0], 1)
            if upgrade_review:
                record = adoption.record_for(db, f.request['batch'], saved['attestation'])
                producer = producers.registered(db, record['producer'])
                with patch.object(adoption, 'tooling_binding', return_value={**tools, 'input_digest': '0' * 64}):
                    with self.assertRaisesRegex(ValueError, 'committed tooling'):
                        adoption.verify_import(record, producer, config['repo'])
        submitted = {**report, 'preflight': saved['attestation']}
        self.assertEqual(integrator.submit(config, f.request['batch'], f.request['round'], commit, submitted)['status'], 'sealed')
        with patch.object(execution, 'validate', side_effect=AssertionError('duplicate validation')), \
                patch.object(execution, 'normalize_publication', side_effect=AssertionError('duplicate normalization')), \
                patch.object(execution, 'check_normalized', side_effect=AssertionError('duplicate checks')):
            with patch.object(adoption, 'stopped', return_value=False):
                self.assertEqual(integrator.step_validate(config, f.request['batch'])['status'], 'held')
            self.assertEqual(integrator.step_validate(config, f.request['batch'])['status'], 'validated')
        if upgrade_review:
            self.enterContext(patch.object(adoption, 'tooling_binding',
                                          return_value={**tools, 'input_digest': '0' * 64}))
        with closing(staging.connect(config['database'])) as db:
            row = db.execute('SELECT status,receipt FROM batches WHERE id=?', (f.request['batch'],)).fetchone()
            self.assertEqual(row['status'], 'validated-handoff')
            accepted = json.loads(row['receipt'])
            self.assertEqual(accepted['proposal_commit'], commit)
            self.assertEqual(accepted['preflight_adoption']['normalization_base'], initial)
            self.assertEqual(accepted['review']['resolutions'], report['resolutions'])
            adoption.require_history(db, accepted, config['repo'])
            if upgrade_review:
                db.execute('DELETE FROM history WHERE kind=?', (adoption.ADOPTED,))
                with self.assertRaisesRegex(ValueError, 'immutable adoption history'):
                    adoption.require_history(db, accepted, config['repo'])
                db.rollback()
                with patch.object(adoption, 'tooling_binding',
                                  return_value={**tools, 'input_digest': '0' * 64, 'clean_inputs': False}):
                    with self.assertRaisesRegex(ValueError, 'committed tooling'):
                        adoption.require_history(db, accepted, config['repo'])
            original = handoff.proposal_proof(accepted, accepted['manifest'], config['repo'])
            sealed = json.loads(db.execute("SELECT payload FROM history WHERE kind='consolidation-sealed'").fetchone()[0])
            self.assertEqual(staging.digest(original), sealed['receipt_digest'])
        proof = handoff.proof(config['database'], f.request['batch'], config['repo'], f.request['target'])
        self.assertEqual(proof['status'], 'accepted-handoff')
        self.assertEqual(proof['commit'], commit)
        with closing(staging.connect(config['database'])) as db:
            record = adoption.record_for(db, f.request['batch'], saved['attestation'])
            producer = producers.registered(db, record['producer'])
            forged = copy.deepcopy(record)
            forged['paths'][commit] = '0' * 40
            with self.assertRaisesRegex(ValueError, 'producer or attestation'):
                adoption.verify_import(forged, producer, config['repo'])
            changed = copy.deepcopy(accepted)
            changed['preflight_adoption']['normalization_base'] = commit
            with self.assertRaisesRegex(ValueError, 'changed its signed'):
                adoption.require_history(db, changed, config['repo'])
            retained_log = Path(record['paths'][str(f.log.resolve())])
            retained_log.write_text('changed after adoption')
            with self.assertRaisesRegex(ValueError, 'imported preflight evidence changed'):
                adoption.require_history(db, accepted, config['repo'])


if __name__ == '__main__':
    unittest.main()
