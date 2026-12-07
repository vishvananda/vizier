"""A batch that only adds cases is merged, checked and sealed by the coordinator; the model gets what fails."""

from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import sys
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_baseline as baseline
import card_agent_integrator_attestation as attestation
import card_agent_integrator_cases_only as cases_only
import card_agent_integrator_lease as lease
import card_agent_integrator_preflight as preflight
import card_agent_integrator_resources as resources
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_preflight_adoption as adoption
import card_agent_reports as reports
import card_agent_validation_publication as publication
from card_agent_profiles import lane_receipt
from test_card_agent_epoch_build import job as make_job
import test_card_agent_optimistic_integrator as fixtures

EVIDENCE = 'fixtures/cardpacks/sets/DRK-playtest.evidence'
HEADER = 'vizier-evidence-v0'
BASE_ROW = '11111111-1111-4111-8111-111111111111|-|-|import|' + '1' * 64


def oracle(number):
    return f'00000000-0000-4000-8000-{number:012d}'


def row(number, digit='a'):
    return f'{oracle(number)}|-|-|import|' + digit * 64


def evidence(*rows):
    return '\n'.join([HEADER, *sorted(rows)]) + '\n'


class Fixture(fixtures.Fixture):
    """Staging whose base carries the set's generated evidence file, as main does."""

    def setUp(self):
        super().setUp()
        path = self.repo / EVIDENCE
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(evidence(BASE_ROW))
        self.git('add', '.')
        self.git('commit', '-qm', 'Base evidence')
        base = self.git('rev-parse', 'HEAD')
        self.git('push', '-q', 'origin', f'{base}:refs/heads/main')
        staging.advance_base(self.db, base)
        self.case.base = base

    def cases_job(self, name, number):
        case = f'compliance/cases/sets/DRK/{name}.mtg'
        job = make_job('DRK', name, f'00000000-0000-4000-8000-{number:012d}', case)
        job['base_ref'] = self.base
        job['path_grant'] = {'exact': [case, case[:-4] + '.check', EVIDENCE], 'required': [case],
                             'max_changed_files': 3}
        return job

    def reviewed(self, job, files):
        """A reviewed candidate that changed exactly `files` on the base."""
        self.git('checkout', '-q', '--detach', self.base)
        for name, text in files.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        self.git('add', '.')
        self.git('commit', '-qm', job['job_id'])
        sha = self.git('rev-parse', 'HEAD')
        bundle = self.root / (job['job_id'] + '.bundle')
        self.git('bundle', 'create', str(bundle), 'HEAD', '^' + self.base)
        implementation = {'job_id': job['job_id'], 'base_commit': self.base, 'commit': sha,
                          'tree': self.git('rev-parse', 'HEAD^{tree}'), 'bundle': str(bundle),
                          'bundle_sha256': hashlib.sha256(bundle.read_bytes()).hexdigest()}
        staging.candidate(self.db, job['job_id'], implementation)
        value = {**implementation, 'contract': 'card-edit-candidate-v1', 'schema_version': 1,
                 'changed_paths': sorted(files), 'claims': job['claims'], 'verification': 'unverified',
                 'executor_provenance': {}, 'execution': lane_receipt('opus-packet-review')}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewing' WHERE id=?", (job['job_id'],))
            staging.record(db, 'packet-review-started', {'job_id': job['job_id'],
                                                         'implementation_digest': staging.digest(implementation)})
        receipt = {'contract': 'card-packet-review-v1', 'job_id': job['job_id'],
                   'implementation_digest': staging.digest(implementation),
                   'reviewed_digest': staging.digest(value), 'result': {'decision': 'completed'},
                   'execution': value['execution']}
        staging.reviewed_candidate(self.db, job['job_id'], implementation, value, receipt)
        return value

    def admit_cases(self, name, number, *rows):
        """A packet that adds one case pair and its rows of the set's evidence, as a harvest packet does."""
        job = self.cases_job(name, number)
        staging.admit(self.db, job)
        case = job['cards'][0]['case_path']
        self.reviewed(job, {case: f'case {name}\n', case[:-4] + '.check': f'check {name}\n',
                            EVIDENCE: evidence(BASE_ROW, row(number), *rows)})
        return job

    def admit_crate(self, name, number, *, job_id=None):
        job = self.job(name, number)
        if job_id:
            job['job_id'] = job_id
        staging.admit(self.db, job)
        self.candidate(job, f'helper for {name}\n')
        return job


class AllowanceTests(unittest.TestCase):
    def test_the_allowance_is_exactly_cases_support_and_set_evidence(self):
        allowed = ['compliance/cases/sets/10E/quicksand.mtg', 'compliance/cases/sets/10E/quicksand.check',
                   'fixtures/card-support/10E/cards/0f/0fe16212-66c3-4e45-a641-7391e9b2e304.json',
                   'fixtures/cardpacks/sets/10E-playtest.evidence', 'fixtures/cardpacks/sets/2X2-playtest.evidence']
        self.assertTrue(publication.cases_only(allowed))
        self.assertEqual(publication.cases_only_violations(allowed), [])
        for outside in ('crates/vizier-content-magic-compiler/src/compiler_mana.rs', 'compliance/cases/foundation/03-combat/x.mtg',
                        'fixtures/cardpacks/unlimited-playtest.evidence', 'fixtures/cardpacks/sets/10E-playtest.vzc',
                        'policy/proven-features.json', 'compliance/suites/sets/10E.conf', 'fixtures/cards/sets/10E/audit.json'):
            with self.subTest(outside=outside):
                self.assertFalse(publication.cases_only(allowed + [outside]))
                self.assertEqual(publication.cases_only_violations(allowed + [outside]), [outside])
        self.assertFalse(publication.cases_only([]))


class EvidenceCarryTests(unittest.TestCase):
    def test_rows_carry_onto_a_main_whose_evidence_profile_moved(self):
        """Batch f83cccd7 (2026-10-23): main registered prowl after the packet's base and the carry refused."""
        import subprocess
        import tempfile
        import card_evidence
        from test_card_evidence_v1 import FIRST, SECOND, THIRD, document

        def commit(repo, doc, message):
            path = repo / EVIDENCE
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(card_evidence.assemble_bytes(card_evidence.parse_text(json.dumps(doc), message)))
            for arguments in (('add', '.'), ('commit', '-qm', message)):
                subprocess.run(('git', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                                *arguments), cwd=repo, check=True)
            return staging.git(repo, 'rev-parse', 'HEAD')

        main = document((SECOND, THIRD))
        main['syntax']['registrations'].append({'id': 'prowl', 'mechanic': 'prowl', 'fixtures': ['p.json']})
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            subprocess.run(('git', 'init', '-q'), cwd=repo, check=True)
            base = commit(repo, document((SECOND,)), 'Base evidence')
            candidate = commit(repo, document((FIRST, SECOND)), 'Packet evidence')
            staging.git(repo, 'checkout', '-q', base)
            commit(repo, main, 'Main registers prowl')
            manifest = {'packets': [{'candidate': {'commit': candidate, 'base_commit': base},
                                     'job': {'job_id': 'corpus-ev-fixture',
                                             'cards': [{'oracle_id': FIRST, 'source': {'set': 'DRK'}}]}}]}
            self.assertEqual(cases_only.carry_evidence(repo, repo, manifest), [EVIDENCE])
            carried = card_evidence.parse_text(staging.git(repo, 'show', 'HEAD:' + EVIDENCE), EVIDENCE)
            current = card_evidence.parse_text(json.dumps(main), 'main')
            self.assertEqual(carried.profile, current.profile)
            self.assertEqual(sorted(carried), [FIRST, SECOND, THIRD])
            self.assertEqual((carried[SECOND], carried[THIRD]), (current[SECOND], current[THIRD]))


class CasesOnlyTests(unittest.TestCase):
    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        # The fleet lease binds committed workflow inputs; a development tree is not one.
        clean = {**lease.binding(), 'clean_inputs': True}
        for module in (lease, resources):
            self.enterContext(patch.object(module, 'binding', return_value=clean))
        self.enterContext(patch('card_agent_snapshots.materialize'))
        self.calls, self.bases = [], []

    def tick(self, config=None):
        return integrator.tick(config or self.config)

    def passing(self):
        def narrow(root, evidence, *, timeout=5400, environment=None, base=None):
            self.calls.append('narrow')
            self.bases.append(base)
            self.assertEqual(staging.git(root, 'status', '--porcelain'), '')
            return {'status': 'passed', 'failures': [], 'logs': []}

        def full(config, request, root, report, evidence, *, remote_authority=False):
            self.calls.append('full')
            self.assertFalse(remote_authority)
            self.assertEqual(request['integration_resource']['intent']['stage'], 'preflight')
            self.assertEqual(request['integration_resource']['intent']['request']['round'], request['round'])
            self.assertEqual(report['target'], staging.git(root, 'rev-parse', 'HEAD'))
            directory = Path(evidence) / 'check-fixture'
            directory.mkdir(parents=True, exist_ok=True)
            return {'status': 'passed', 'report': report, 'directory': str(directory), 'failures': []}
        return patch.object(preflight, 'narrow', side_effect=narrow), patch.object(preflight, 'full', side_effect=full)

    def test_a_cases_only_batch_seals_without_a_request_when_the_preflight_passes(self):
        jobs = [self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2)]
        narrow, full = self.passing()
        with narrow, full:
            result = self.tick()
        self.assertEqual((result['status'], result['automatic'], result['executor']), ('sealed', True, 'coordinator'))
        self.assertEqual(self.calls, ['narrow', 'full'])
        # Narrow parses the cases the batch changed since its target, as its first stage.
        self.assertEqual(self.bases, [self.f.base])
        self.assertEqual(self.f.status(), 'review-required')
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')
        # The plain merge of prepare stopped on the shared evidence file; the pre-merge rules settled it.
        self.assertEqual(self.f.events('merge-prepared')[-1]['status'], 'conflict')
        requested = self.f.events(integrator.REQUESTED)
        self.assertEqual([(r['round'], r['cause'], r.get('executor')) for r in requested], [(1, 'cases-only', 'coordinator')])
        self.assertEqual([entry['candidate'] for entry in requested[0]['evidence']['premerge']['merged']],
                         [jobs[1]['job_id']])
        self.assertEqual(self.f.events(cases_only.PATH)[-1]['path'], 'no-model')
        sealed = self.f.events(cases_only.SEALED)
        self.assertEqual((len(sealed), sealed[0]['round']), (1, 1))
        with closing(staging.connect(self.f.db)) as db:
            sealed_row = db.execute('SELECT receipt,worktree FROM batches').fetchone()
        receipt = json.loads(sealed_row[0])
        self.assertEqual(receipt['commit'], sealed[0]['commit'])
        self.assertEqual(set(receipt['review']['resolutions'].values()), {cases_only.RESOLUTION})
        self.assertEqual(set(receipt['review']['resolutions']), {'path:' + EVIDENCE})
        self.assertEqual(receipt['review']['obligations'], receipt['manifest']['obligations'])
        for packet in receipt['manifest']['packets']:
            baseline.ancestor(self.f.repo, packet['candidate']['commit'], receipt['commit'])
        # Every candidate's own rows are in the merged aggregate before the checks: the pre-merge unions
        # evidence files by row since 2026-09-24, so the carry step has nothing left to add; it still covers a
        # pre-merge that kept one side.
        self.assertEqual(staging.git(sealed_row[1], 'show', 'HEAD:' + EVIDENCE) + '\n', evidence(BASE_ROW, row(1), row(2)))
        self.assertIn(requested[0]['evidence']['premerge']['carried_evidence'], ([], [EVIDENCE]))
        self.assertEqual(staging.git(sealed_row[1], 'status', '--porcelain'), '')
        record = json.loads((cases_only.directory(self.config, result['batch'], 1) / 'turn-resource.json').read_text())
        self.assertEqual((record['phase'], record['intent']['model']), ('released', cases_only.MODEL))
        self.assertEqual(self.f.events(integrator.SUBMITTED)[-1]['commit'], receipt['commit'])

        def validated(database, identity):
            with closing(staging.connect(database)) as db, db:
                db.execute("UPDATE batches SET status='validated-handoff' WHERE id=?", (identity,))
            return {}
        with patch.object(execution, 'validate', side_effect=validated):
            self.assertEqual(self.tick()['status'], 'validated')

    def test_a_failing_preflight_falls_back_to_a_model_request_carrying_the_failure(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        failed = {'status': 'failed', 'failures': [{'check': 'workspace-tests', 'message': 'cards::quicksand_taps'}],
                  'failed_tests': 1, 'canceled_tests': 0, 'logs': []}
        with patch.object(preflight, 'narrow', return_value=failed), \
                patch.object(preflight, 'full', side_effect=AssertionError('full ran after a failed narrow')):
            result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'merge'))
        self.assertIn('narrow check failed', result['feedback'])
        self.assertIn('cards::quicksand_taps', result['feedback'])
        request = integrator.next_request(self.config)
        self.assertEqual((request['kind'], request['round']), ('integrate', 2))
        closed = self.f.events(integrator.SUBMITTED)[0]
        self.assertEqual((closed['round'], closed['executor'], closed['failed'], closed['commit']), (1, 'coordinator', 'narrow', None))
        fell = self.f.events(cases_only.FALLBACK)[-1]
        self.assertEqual((fell['stage'], fell['round']), ('narrow', 1))
        self.assertIn('quicksand', fell['error'])
        # The model's round starts from the mechanically merged tree and its submission is sealed as ever.
        for commit in request['candidates']:
            baseline.ancestor(self.f.repo, commit, request['head'])
        commit, report = self.f.resolve(request)
        self.assertEqual(integrator.submit(self.config, request['batch'], 2, commit, report)['status'], 'sealed')
        self.assertEqual(self.f.events(cases_only.SEALED), [])

    def test_a_failing_full_preflight_falls_back_with_its_findings(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        narrow, _ = self.passing()
        failed = {'status': 'failed', 'failures': [{'check': 'full', 'message': 'publication changed a non-generated path'}],
                  'directory': '/evidence/check-x', 'logs': []}
        with narrow, patch.object(preflight, 'full', return_value=failed):
            result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'merge'))
        self.assertIn('full check failed', result['feedback'])
        self.assertIn('non-generated path', result['feedback'])
        self.assertEqual(self.calls, ['narrow'])
        self.assertEqual(self.f.events(cases_only.FALLBACK)[-1]['stage'], 'full')

    def test_a_narrow_that_failed_only_on_reviewed_tests_reaccepts_them_and_seals(self):
        """Revalidation 4fa2a01f7c (2026-10-24) went to a model round for this one commit."""
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        results = [SELECTION_FAILED, {'status': 'passed', 'failures': [], 'logs': []}]

        def narrow(root, evidence, *, timeout=5400, environment=None, base=None):
            self.calls.append('narrow')
            return results.pop(0)

        def reaccept(config, request, root, failed, where):
            self.assertIs(failed, SELECTION_FAILED)
            return staging.git(root, 'rev-parse', 'HEAD')
        _, full = self.passing()
        with patch.object(preflight, 'narrow', side_effect=narrow), full, \
                patch.object(cases_only, 'reaccept_selection', side_effect=reaccept) as accepted:
            result = self.tick()
        self.assertEqual(result['status'], 'sealed', result)
        self.assertEqual((self.calls, accepted.call_count), (['narrow', 'narrow', 'full'], 1))
        sealed = self.f.events(cases_only.SEALED)[-1]
        self.assertEqual(sealed['timing'][cases_only.SELECTION_REACCEPTED], sealed['commit'])
        self.assertEqual(self.f.events(cases_only.FALLBACK), [])

    def test_a_narrow_that_failed_on_the_census_refreshes_it_and_seals(self):
        """Revalidation b1b99c9439 (2026-10-25) went to a model round for this one regenerated file."""
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        results = [CENSUS_FAILED, {'status': 'passed', 'failures': [], 'logs': []}]

        def narrow(root, evidence, *, timeout=5400, environment=None, base=None):
            self.calls.append('narrow')
            return results.pop(0)

        def refresh(root, failed, where):
            self.assertIs(failed, CENSUS_FAILED)
            return staging.git(root, 'rev-parse', 'HEAD')
        _, full = self.passing()
        with patch.object(preflight, 'narrow', side_effect=narrow), full, \
                patch.object(cases_only, 'refresh_census', side_effect=refresh) as refreshed, \
                patch.object(cases_only, 'reaccept_selection') as accepted:
            result = self.tick()
        self.assertEqual(result['status'], 'sealed', result)
        self.assertEqual((self.calls, refreshed.call_count, accepted.call_count), (['narrow', 'narrow', 'full'], 1, 0))
        sealed = self.f.events(cases_only.SEALED)[-1]
        self.assertEqual(sealed['timing'][cases_only.CENSUS_REFRESHED], sealed['commit'])
        self.assertEqual(self.f.events(cases_only.FALLBACK), [])

    def test_a_candidate_that_rewrote_another_cards_evidence_goes_to_the_model(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2, row(7, 'b'))
        with patch.object(preflight, 'narrow', side_effect=AssertionError('checks ran on an unmerged tree')):
            result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 1, 'merge'))
        self.assertIn('unassigned Oracle identity', result['feedback'])
        fell = self.f.events(cases_only.FALLBACK)[-1]
        self.assertEqual((fell['stage'], fell['round']), ('merge', None))
        self.assertNotIn('executor', self.f.events(integrator.REQUESTED)[0])

    def test_a_batch_with_a_crate_change_never_takes_the_path(self):
        self.f.admit_cases('alpha', 1)
        # The job id says harvest; the diff says a crate changed, and the diff decides.
        self.f.admit_crate('beta', 2, job_id='drk-ev-beta')
        with patch.object(preflight, 'narrow', side_effect=AssertionError('the coordinator ran checks for a crate change')):
            result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 1, 'merge'))
        self.assertNotIn('executor', self.f.events(integrator.REQUESTED)[0])
        self.assertEqual(integrator.next_request(self.config)['kind'], 'integrate')
        chosen = self.f.events(cases_only.PATH)[-1]
        self.assertEqual(chosen['path'], 'model')
        self.assertIn('drk-ev-beta changes crates/', chosen['reason'])
        self.assertEqual(self.f.events(cases_only.SEALED) + self.f.events(cases_only.FALLBACK), [])

    def test_the_freezer_and_the_path_share_one_classification(self):
        cases = self.f.admit_cases('alpha', 1)
        crate = self.f.admit_crate('gamma', 3)
        with closing(staging.connect(self.f.db)) as db:
            ready = {value['id']: value['candidate'] for value in integrator.candidates(db)}
        repo = self.config['repo']
        self.assertIsNone(cases_only.classify(repo, ready[cases['job_id']]))
        self.assertTrue(cases_only.is_cases_only(repo, ready[cases['job_id']]))
        self.assertIn('changes crates/', cases_only.classify(repo, ready[crate['job_id']]))
        self.assertFalse(cases_only.is_cases_only(repo, ready[crate['job_id']]))
        manifest = {'packets': [{'job': crate, 'candidate': ready[crate['job_id']]}]}
        self.assertEqual(cases_only.ineligible(repo, manifest), crate['job_id'] + ' ' + cases_only.classify(repo, ready[crate['job_id']]))
        # Both read the one verdict: a candidate that classifies differently freezes and integrates differently together.
        with patch.object(cases_only, 'classify', return_value='changes nothing'):
            self.assertFalse(cases_only.is_cases_only(repo, ready[cases['job_id']]))
            self.assertEqual(cases_only.ineligible(repo, {'packets': [{'job': cases, 'candidate': ready[cases['job_id']]}]}),
                             cases['job_id'] + ' changes nothing')

    def test_a_class_packet_over_several_sets_is_cases_only_to_the_path_and_the_freezer(self):
        import card_agent_contract as contract
        from test_card_agent_class_execution import spread_job

        generated, job = spread_job(self.f.base)
        self.assertEqual(contract.job_sets(job), ['TST', 'TSU'])
        staging.admit(self.f.db, job)
        files = {path: text for rows in generated.values() for row in rows.values()
                 for path, text in row['files'].items()}
        for card in job['cards']:
            code, identity = contract.card_set(card), card['oracle_id']
            files[f'fixtures/card-support/{code}/cards/{identity[:2]}/{identity}.json'] = '{"promoted": true}\n'
        for code in contract.job_sets(job):
            files[f'fixtures/cardpacks/sets/{code}-playtest.evidence'] = evidence(BASE_ROW)
        self.f.reviewed(job, files)
        other = self.f.admit_cases('alpha', 1)
        repo = self.config['repo']
        with closing(staging.connect(self.f.db)) as db:
            ready = integrator.candidates(db)
        verdicts = {value['id']: cases_only.classify(repo, value['candidate']) for value in ready}
        self.assertEqual(verdicts, {job['job_id']: None, other['job_id']: None})
        candidate = next(value['candidate'] for value in ready if value['id'] == job['job_id'])
        self.assertIsNone(cases_only.ineligible(repo, {'packets': [{'job': job, 'candidate': candidate}]}))
        for value in ready:
            value['cases_only'] = cases_only.is_cases_only(repo, value['candidate'])
        composed = integrator.compose(ready, integrator.configuration(self.config), time.time())
        self.assertEqual(composed['kind'], integrator.CASES_ONLY)
        self.assertEqual(sorted(value['id'] for value in composed['packets']), sorted([job['job_id'], other['job_id']]))

    def test_freeze_groups_cases_only_packets_ahead_of_a_capability_packet(self):
        self.f.admit_crate('gamma', 3)
        light = [self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2)]
        narrow, full = self.passing()
        with narrow, full:
            result = self.tick()
        self.assertEqual((result['status'], result['kind']), ('sealed', integrator.CASES_ONLY))
        self.assertEqual(sorted(result['frozen']), sorted(job['job_id'] for job in light))
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM packets WHERE id=?", ('drk-parsed-consumer-gamma',)).fetchone()[0], 'reviewed')
        composed = self.f.events(integrator.COMPOSED)
        self.assertEqual(len(composed), 1)
        self.assertEqual((composed[0]['batch'], composed[0]['kind'], sorted(composed[0]['packets'])),
                         (result['batch'], integrator.CASES_ONLY, sorted(result['frozen'])))
        self.assertEqual((composed[0]['cases_only_ready'], composed[0]['model_ready'], composed[0]['cases_only_chosen']), (2, 1, 2))
        self.assertIn('at least min_cases_only_batch 2', composed[0]['reason'])
        waiting = composed[0]['waiting']
        self.assertEqual((waiting['model']['job_id'], waiting['model']['passed_over']), ('drk-parsed-consumer-gamma', 0))
        self.assertEqual(waiting['cases-only']['job_id'], 'drk-parsed-consumer-alpha')
        self.assertGreaterEqual(waiting['model']['wait_seconds'], waiting['cases-only']['wait_seconds'])
        self.assertEqual(composed[0]['limits']['cases_only_batch_size'], 12)

    def test_a_lone_cases_only_packet_rides_along_with_the_capability_packet(self):
        self.f.admit_crate('gamma', 3)
        self.f.admit_cases('alpha', 1)
        with patch.object(preflight, 'narrow', side_effect=AssertionError('a mixed batch took the no-model path')):
            result = self.tick()
        self.assertEqual((result['status'], result['kind']), ('requested', integrator.MODEL))
        self.assertEqual(sorted(result['frozen']), ['drk-parsed-consumer-alpha', 'drk-parsed-consumer-gamma'])
        composed = self.f.events(integrator.COMPOSED)[-1]
        self.assertEqual((composed['kind'], composed['cases_only_ready'], composed['model_ready']), (integrator.MODEL, 1, 1))
        self.assertIn('fewer than min_cases_only_batch 2', composed['reason'])
        # Three cases-only packets would have made their own batch; the setting raises the bar.
        self.assertEqual(integrator.configuration(self.config)['min_cases_only_batch'], 2)

    def frozen_without(self):
        """A batch composed after the packets reviewed so far, which none of them joined."""
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'batch-frozen', {'id': 'elsewhere', 'manifest_digest': 'x' * 64})
            staging.record(db, integrator.COMPOSED, {'batch': 'elsewhere', 'kind': integrator.MODEL, 'packets': []})

    def test_a_capability_packet_passed_over_too_long_gets_the_model_batch(self):
        self.f.admit_crate('gamma', 3)
        self.frozen_without()
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        config = {**self.config, 'max_kind_wait_seconds': 0}
        # Within the allowance the same state freezes the cases-only batch.
        self.assertEqual(integrator.compose(self.ready(), integrator.configuration(self.config), time.time() + 60,
                                            {integrator.MODEL: 1, integrator.CASES_ONLY: 0})['kind'], integrator.CASES_ONLY)
        with patch.object(preflight, 'narrow', side_effect=AssertionError('a mixed batch took the no-model path')):
            result = integrator.tick(config, now=time.time() + 60)
        self.assertEqual((result['status'], result['kind']), ('requested', integrator.MODEL))
        self.assertEqual(sorted(result['frozen']), ['drk-parsed-consumer-alpha', 'drk-parsed-consumer-beta', 'drk-parsed-consumer-gamma'])
        composed = self.f.events(integrator.COMPOSED)[-1]
        self.assertIn('model packet drk-parsed-consumer-gamma has waited', composed['reason'])
        self.assertEqual((composed['waiting']['model']['passed_over'], composed['waiting']['cases-only']['passed_over']), (1, 0))

    def ready(self):
        with closing(staging.connect(self.f.db)) as db:
            ready = integrator.candidates(db)
        for value in ready:
            value['cases_only'] = cases_only.is_cases_only(self.config['repo'], value['candidate'])
        return ready

    def test_a_cases_only_packet_passed_over_too_long_gets_its_own_batch(self):
        self.f.admit_cases('alpha', 1)
        self.frozen_without()
        staging.set_capacity(self.f.db, 16)
        for number in range(8):
            self.f.admit_crate(f'crate{number}', 10 + number)
        config = {**self.config, 'batch_size': 8, 'max_kind_wait_seconds': 0}
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(integrator.passed_over(db, self.ready()), {integrator.CASES_ONLY: 1, integrator.MODEL: 0})
        narrow, full = self.passing()
        with narrow, full:
            result = integrator.tick(config, now=time.time() + 60)
        self.assertEqual((result['status'], result['kind'], result['frozen']), ('sealed', integrator.CASES_ONLY, ['drk-parsed-consumer-alpha']))
        composed = self.f.events(integrator.COMPOSED)[-1]
        self.assertIn('cases-only packet drk-parsed-consumer-alpha has waited', composed['reason'])
        self.assertEqual((composed['cases_only_ready'], composed['model_ready']), (1, 8))

    def test_a_retarget_of_the_same_batch_passes_nobody_over(self):
        self.f.admit_crate('gamma', 3)
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'batch-frozen', {'id': 'successor', 'manifest_digest': 'x' * 64})
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(integrator.passed_over(db, self.ready()), {integrator.CASES_ONLY: 0, integrator.MODEL: 0})
        self.frozen_without()
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(integrator.passed_over(db, self.ready()), {integrator.CASES_ONLY: 0, integrator.MODEL: 1})

    def test_an_interrupted_round_blocks_while_it_owns_a_lease_and_goes_to_the_model_once_cleared(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        # A first round runs from `start`, whose failure is the tick's; the service loop records it and goes on.
        with patch.object(preflight, 'narrow', side_effect=OSError('host vanished under the check')), \
                self.assertRaisesRegex(OSError, 'host vanished'):
            self.tick()
        batch = integrator.status(self.config)['active']['batch']
        record = cases_only.directory(self.config, batch, 1) / 'turn-resource.json'
        self.assertEqual(json.loads(record.read_text())['phase'], 'retained')
        self.assertEqual(integrator.next_request(self.config)['status'], 'integrating-without-model')
        blocked = self.tick()
        self.assertEqual(blocked['status'], 'blocked')
        self.assertIn(str(record), self.f.events(integrator.BLOCKED)[-1]['reason'])
        self.assertEqual(self.tick()['status'], 'blocked')
        integrator.unblock(self.config, batch, 'reservation recovered by hand')
        result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'merge'))
        self.assertIn('interrupted', result['feedback'])
        self.assertEqual(self.f.events(integrator.SUBMITTED)[0]['failed'], 'interrupted')
        self.assertEqual(integrator.next_request(self.config)['round'], 2)

    def test_a_round_that_stopped_after_its_lease_goes_straight_to_the_model(self):
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        narrow, full = self.passing()
        with narrow, full, patch.object(cases_only, 'seal', side_effect=RuntimeError('database vanished')), \
                self.assertRaisesRegex(RuntimeError, 'database vanished'):
            self.tick()
        result = self.tick()
        self.assertEqual((result['status'], result['round'], result['cause']), ('requested', 2, 'merge'))
        self.assertIn('lease phase released', result['feedback'])

    def test_a_signed_coordinator_preflight_is_adopted_and_publishes_like_a_workers(self):
        """The whole adoption contract, with only the deterministic checks replaced by a fixture result."""
        config = integrator.configuration({**self.config, 'adopt_preflight': True, 'require_preflight': True,
                                           'workflow_receipt': '/fixture-workflow-receipt.json'})
        tools = {**attestation.tooling_binding(), 'clean_inputs': True}
        for module in (attestation, adoption):
            self.enterContext(patch.object(module, 'tooling_binding', return_value=tools))
        self.enterContext(patch.object(integrator, 'tested_tooling', return_value=tools['input_digest']))
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        census = []

        @contextmanager
        def observed():
            yield census

        def full(config, request, root, report, evidence, *, remote_authority=False):
            directory = Path(evidence).resolve() / 'check-fixture'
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
            census[:] = [{'pgid': 100 + index, 'stopped': True, 'command': entry['command'], 'evidence': 'fixture'}
                         for index, entry in enumerate([step] * 3 + checks)]
            return result
        narrow, _ = self.passing()
        with narrow, patch.object(preflight, 'full', side_effect=full), patch.object(cases_only, 'observe_groups', observed):
            result = integrator.tick(config)
        self.assertEqual(result['status'], 'sealed', result)
        batch = result['batch']
        sealed = self.f.events(cases_only.SEALED)[-1]
        self.assertTrue(sealed['producer'].startswith('integrator-'))
        with closing(staging.connect(self.f.db)) as db:
            receipt = json.loads(db.execute('SELECT receipt FROM batches WHERE id=?', (batch,)).fetchone()[0])
            retained = db.execute('SELECT COUNT(*) FROM history WHERE kind=?', (adoption.RETAINED,)).fetchone()[0]
        self.assertEqual(retained, 1)
        self.assertEqual(receipt['review']['preflight']['preflight_sha256'], sealed['preflight_sha256'])
        with patch.object(execution, 'validate', side_effect=AssertionError('duplicate validation')), \
                patch.object(execution, 'normalize_publication', side_effect=AssertionError('duplicate normalization')):
            self.assertEqual(integrator.step_validate(config, batch)['status'], 'validated')
        with closing(staging.connect(self.f.db)) as db:
            row = db.execute('SELECT status,receipt FROM batches WHERE id=?', (batch,)).fetchone()
            accepted = json.loads(row['receipt'])
            self.assertEqual(row['status'], 'validated-handoff')
            self.assertEqual(accepted['preflight_adoption']['producer'], sealed['producer'])
            adoption.require_history(db, accepted, config['repo'])
        proof = handoff.proof(config['database'], batch, config['repo'], accepted['manifest']['target'])
        self.assertEqual((proof['status'], proof['commit']), ('accepted-handoff', accepted['commit']))


SELECTION_FAILED = {'status': 'failed', 'logs': [],
                    'failures': [{'check': 'test-selection', 'message': 'required Rust lanes added unaccepted test t'}],
                    'test_selection': {'selected': 2, 'added': ['t'], 'removed': [], 'declared_missing': []}}
# Stands in for scripts/accept-rust-test-selection.py: writes the selection the test names in FAKE_SELECTION.
FAKE_ACCEPT = '''import json, os
names = json.loads(os.environ["FAKE_SELECTION"])
open("policy/required-tests.json", "w").write(json.dumps({"selected_tests": names}))
raise SystemExit(int(os.environ.get("FAKE_EXIT", "0")))
'''


class SelectionReacceptTests(unittest.TestCase):
    """The pre-merge keeps main's accepted selection; tests a reviewed commit accepted are accepted again."""

    def setUp(self):
        import tempfile
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root, self.where = Path(directory.name) / 'tree', Path(directory.name) / 'round'
        (self.root / 'scripts').mkdir(parents=True)
        self.where.mkdir()
        staging.git(self.root, 'init', '-q')
        (self.root / 'scripts/accept-rust-test-selection.py').write_text(FAKE_ACCEPT)
        self.base = self.commit(['a'], 'Base')
        self.reviewed = self.commit(['a', 't'], 'Reviewed candidate accepts t')
        staging.git(self.root, 'checkout', '-q', self.base)
        self.request = {'manifest': {'packets': [{'candidate': {'commit': self.reviewed}}]}}
        self.selection = ['a', 't']
        self.enterContext(patch.object(cases_only.lanes, 'prior_commit', return_value=None))
        self.enterContext(patch.object(cases_only, 'environment', side_effect=lambda where: {
            **os.environ, 'FAKE_SELECTION': json.dumps(self.selection), **self.extra}))
        self.extra = {}

    def commit(self, names, message):
        (self.root / 'policy').mkdir(exist_ok=True)
        (self.root / cases_only.SELECTION).write_text(json.dumps({'selected_tests': names}))
        staging.git(self.root, 'add', '.')
        staging.git(self.root, *cases_only.IDENTITY, 'commit', '-qm', message)
        return staging.git(self.root, 'rev-parse', 'HEAD')

    def reaccept(self, failed=SELECTION_FAILED):
        return cases_only.reaccept_selection({}, self.request, self.root, failed, self.where)

    def assertUnchanged(self):
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD'), self.base)
        self.assertEqual(staging.git(self.root, 'status', '--porcelain'), '')

    def test_tests_a_candidate_accepted_are_accepted_in_one_commit(self):
        commit = self.reaccept()
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD'), commit)
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD^'), self.base)
        self.assertEqual(cases_only.accepted_tests(self.root, 'HEAD'), {'a', 't'})
        self.assertEqual(staging.git(self.root, 'log', '-1', '--format=%s'), 'Accept the Rust test selection')
        self.assertEqual(staging.git(self.root, 'status', '--porcelain'), '')

    def test_the_retargeted_proposal_counts_as_reviewed(self):
        self.request = {'manifest': {'packets': [{'candidate': {'commit': self.base}}]}}
        self.assertIsNone(self.reaccept())
        with patch.object(cases_only.lanes, 'prior_commit', return_value=self.reviewed):
            self.assertIsNotNone(self.reaccept())

    def test_an_added_test_no_reviewed_commit_accepted_stays_the_models(self):
        failed = {**SELECTION_FAILED, 'test_selection': {**SELECTION_FAILED['test_selection'], 'added': ['t', 'u']}}
        self.assertIsNone(self.reaccept(failed))
        self.assertUnchanged()

    def test_other_findings_removals_and_declared_tests_stay_the_models(self):
        selection = SELECTION_FAILED['test_selection']
        for failed in ({**SELECTION_FAILED, 'failures': SELECTION_FAILED['failures'] + [{'check': 'clippy-all-features'}]},
                       {**SELECTION_FAILED, 'test_selection': {**selection, 'removed': ['a']}},
                       {**SELECTION_FAILED, 'test_selection': {**selection, 'declared_missing': ['d']}},
                       {**SELECTION_FAILED, 'test_selection': {**selection, 'added': []}}):
            self.assertIsNone(self.reaccept(failed))
        self.assertUnchanged()

    def test_a_rewrite_beyond_the_reviewed_additions_is_undone(self):
        for selection, extra in ((['a', 't', 'u'], {}), (['t'], {}), (['a', 't'], {'FAKE_EXIT': '1'})):
            self.selection, self.extra = selection, extra
            self.assertIsNone(self.reaccept())
            self.assertUnchanged()



CENSUS_FAILED = {'status': 'failed', 'logs': [], 'failures': [{'check': 'card-scale-architecture', 'message':
                 'architecture debt: middle-tier census: census is missing supported identity 9b3bec05'}]}
# Stands in for scripts/check-card-scale-architecture.py: refresh-census writes FAKE_CENSUS (and FAKE_EXTRA, when
# set, beside it); check exits FAKE_CHECK_EXIT.
FAKE_ARCHITECTURE = '''import os, sys
if sys.argv[1] == "refresh-census":
    open("policy/card-scale-middle-tier-census.json", "w").write(os.environ["FAKE_CENSUS"])
    if os.environ.get("FAKE_EXTRA"):
        open(os.environ["FAKE_EXTRA"], "w").write("x")
    raise SystemExit(0)
raise SystemExit(int(os.environ.get("FAKE_CHECK_EXIT", "0")))
'''


class CensusRefreshTests(unittest.TestCase):
    """The pre-merge keeps main's census; a refresh the architecture check then accepts is committed alone."""

    def setUp(self):
        import tempfile
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root, self.where = Path(directory.name) / 'tree', Path(directory.name) / 'round'
        (self.root / 'scripts').mkdir(parents=True)
        (self.root / 'policy').mkdir()
        self.where.mkdir()
        staging.git(self.root, 'init', '-q')
        (self.root / 'scripts/check-card-scale-architecture.py').write_text(FAKE_ARCHITECTURE)
        (self.root / cases_only.CENSUS).write_text('{"cards": []}')
        (self.root / 'policy/other.json').write_text('{}')
        staging.git(self.root, 'add', '.')
        staging.git(self.root, *cases_only.IDENTITY, 'commit', '-qm', 'Base')
        self.base = staging.git(self.root, 'rev-parse', 'HEAD')
        self.extra = {}
        self.enterContext(patch.object(cases_only, 'environment', side_effect=lambda where: {
            **os.environ, 'FAKE_CENSUS': '{"cards": ["new"]}', **self.extra}))

    def refresh(self, failed=CENSUS_FAILED):
        return cases_only.refresh_census(self.root, failed, self.where)

    def assertUnchanged(self):
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD'), self.base)
        self.assertEqual(staging.git(self.root, 'status', '--porcelain'), '')

    def test_a_census_the_check_accepts_is_committed_alone(self):
        commit = self.refresh()
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD'), commit)
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD^'), self.base)
        self.assertEqual(staging.git(self.root, 'show', '--name-only', '--format=%s', 'HEAD').splitlines(),
                         ['Refresh the middle-tier census', '', cases_only.CENSUS])
        self.assertEqual(staging.git(self.root, 'status', '--porcelain'), '')

    def test_beside_a_selection_finding_the_census_is_still_refreshed(self):
        failed = {**CENSUS_FAILED, 'failures': CENSUS_FAILED['failures'] + [{'check': 'test-selection'}]}
        self.assertIsNotNone(self.refresh(failed))

    def test_other_findings_stay_the_models(self):
        for failures in ([{'check': 'test-selection'}], CENSUS_FAILED['failures'] + [{'check': 'clippy-all-features'}]):
            self.assertIsNone(self.refresh({**CENSUS_FAILED, 'failures': failures}))
            self.assertUnchanged()

    def test_a_refresh_the_check_refuses_or_that_writes_more_is_undone(self):
        for extra in ({'FAKE_CHECK_EXIT': '1'}, {'FAKE_EXTRA': 'policy/other.json'}, {'FAKE_EXTRA': 'policy/new.json'}):
            self.extra = extra
            self.assertIsNone(self.refresh())
            self.assertUnchanged()


if __name__ == '__main__':
    unittest.main()
