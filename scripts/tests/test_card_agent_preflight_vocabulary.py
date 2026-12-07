"""Prepared vocabulary source crosses hosts without reading remote files locally."""

from contextlib import closing
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import card_agent_integrator_attestation as attestation
import card_agent_integrator_lease as lease
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_vocabulary_admission as admission
import card_agent_optimistic_vocabulary_refresh as refresh
import card_agent_preflight_adoption as adoption
import card_agent_preflight_bundle as bundle
import card_agent_preflight_producers as producers
import card_agent_preflight_signing as signing
import card_agent_reports as reports
import test_card_agent_integrator_vocabulary_attestation as fixtures


class VocabularyTests(unittest.TestCase):
    def test_authority_host_logs_and_prepared_commit_survive_adoption(self):
        f = fixtures.VocabularyAttestationTests()
        f.setUp()
        self.addCleanup(f.doCleanups)
        root = f.f.f.f.root.resolve()
        remote_log = root / 'authority-preparation.log'
        remote_log.write_text('Authority-host vocabulary preparation.\n')
        source = f.authority['plan']['evidence']['source']
        for step in source['normalization']:
            step['log'] = reports.describe(remote_log)
        f.record['authority_digest'] = staging.digest(f.authority)
        receipt = f.result['receipt']
        artifact = Path(receipt['vocabulary']['artifact']['path'])
        artifact.write_text(json.dumps(f.record))
        receipt['vocabulary']['artifact'] = reports.describe(artifact)
        receipt['normalization'][2]['log'] = reports.describe(artifact)
        validation = receipt['validation']
        validation['checks'][-1]['command'] = ['scripts/verify.sh', '--report', validation['gate']['path']]
        f.f.path.write_text(json.dumps(f.result))
        config = integrator.configuration({**f.config, 'adopt_preflight': True, 'require_preflight': True,
                                          'workflow_receipt': '/fixture-workflow.json'})
        tools = {**attestation.tooling_binding(), 'clean_inputs': True}
        self.enterContext(patch.object(attestation, 'tooling_binding', return_value=tools))
        self.enterContext(patch.object(adoption, 'tooling_binding', return_value=tools))
        self.enterContext(patch.object(integrator, 'tested_tooling', return_value=tools['input_digest']))
        self.enterContext(patch.object(preflight, 'context', return_value=f.live))
        self.enterContext(patch.object(admission, 'resolve', return_value=f.authority))
        self.enterContext(patch.object(refresh, 'expected', return_value=(f.encoded, f.record)))
        resource = {'status': 'unmetered', 'intent': {'token': 'integrator-' + 'c' * 32,
                    'request': {key: f.request[key] for key in lease.REQUEST_FIELDS}}}
        self.enterContext(patch.object(producers.resources, 'require_parent', return_value=resource))
        private, public = signing.generate()
        producers.register(config, {'resource': resource, 'public_key': public})
        groups = [{'pgid': 100 + index, 'stopped': True, 'command': step['command']}
                  for index, step in enumerate(validation['checks'])]
        read = bundle.regular_bytes
        def local_read(path):
            if Path(path) == remote_log:
                raise AssertionError('worker read authority-host evidence')
            return read(path)
        archive = root / 'prepared.tar'
        with patch.object(bundle, 'regular_bytes', side_effect=local_read):
            saved = bundle.create(f.f.path, f.request, f.root, f.report, resource['intent']['token'],
                                  private, groups, archive)
        self.assertEqual(bundle.envelope(archive)['manifest']['remote_files'],
                         {str(remote_log): reports.describe(remote_log)['sha256']})
        self.assertEqual(adoption.ingest(config, archive)['status'], 'retained')
        report = {**f.report, 'preflight': saved['attestation']}
        self.assertEqual(integrator.submit(config, f.request['batch'], f.request['round'],
                                          f.f.f.commit, report)['status'], 'sealed')
        with patch.object(execution, 'validate', side_effect=AssertionError('reran validation')), \
                patch.object(execution, 'normalize_publication', side_effect=AssertionError('renormalized')):
            self.assertEqual(integrator.step_validate(config, f.request['batch'])['status'], 'validated')
        with closing(staging.connect(config['database'])) as db:
            receipt = json.loads(db.execute('SELECT receipt FROM batches WHERE id=?',
                                            (f.request['batch'],)).fetchone()[0])
            self.assertEqual(receipt['proposal_commit'], f.f.f.commit)
            self.assertEqual(receipt['commit'], f.checked)
            adoption.require_history(db, receipt, config['repo'])
            refresh.verify(config['database'], f.request['batch'], receipt, config['repo'])
            original = handoff.proposal_proof(receipt, receipt['manifest'], config['repo'])
            self.assertEqual(original['commit'], f.f.f.commit)
            remote_log.write_text('changed authority preparation')
            with self.assertRaisesRegex(ValueError, 'authority-host preflight evidence changed'):
                adoption.require_history(db, receipt, config['repo'])


if __name__ == '__main__':
    unittest.main()
