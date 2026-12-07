"""Counterexample ownership, retained pins and non-success replay semantics."""
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_discovery_batch as batch
import card_agent_discovery_intake as intake
import card_agent_discovery_run as run
import card_agent_optimistic_integrator_worker as worker

SOURCE = 'a' * 40
FIX = 'b' * 40


class IntakeTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.queue = self.root / 'intake'
        self.runner = self.root / 'runner'
        self.pack = self.root / 'pack'
        self.runner.write_bytes(b'pinned diagnostic binary')
        self.pack.write_bytes(b'pinned cardpack')

    def capture(self, name, *, seed=1, stage='root', error='InvalidObservation', view=True):
        directory = self.root / name
        directory.mkdir()
        case = {'contract': intake.CONTRACT, 'kind': 'failure', 'source_commit': SOURCE,
                'cardpack_hash': 'c' * 64, 'stage': stage, 'error': error, 'seed': seed,
                'step': 0, 'player': 1, 'checkpoint': 'position.pb', 'view': 'view.pb' if view else None}
        (directory / 'position.pb').write_bytes(b'position' + str(seed).encode())
        (directory / 'view.pb').write_bytes(b'original recipient view')
        (directory / 'found.case.json').write_text(json.dumps(case))
        pins = {'contract': intake.CONTRACT, 'source_commit': SOURCE, 'cardpack_hash': 'c' * 64,
                'runner': str(self.runner), 'pack': str(self.pack),
                'runner_sha256': intake.file_hash(self.runner), 'pack_sha256': intake.file_hash(self.pack)}
        (directory / 'run.json').write_text(json.dumps(pins))
        return directory

    def test_duplicate_runs_retain_all_distinct_reproducers(self):
        one = self.capture('one')
        intake.ingest(self.queue, one)
        intake.ingest(self.queue, one)
        intake.ingest(self.queue, self.capture('two', seed=2))
        manifest = intake.reserve(self.queue, SOURCE, 'batch')
        self.assertEqual(len(manifest['issues']), 1)
        self.assertEqual(len(manifest['issues'][0]['cases']), 2)
        self.assertEqual(intake.reserve(self.queue, SOURCE, 'batch'), manifest)
        self.assertEqual(intake.reserve(self.queue, SOURCE, 'other')['issues'], [])
        self.runner.write_bytes(b'new build')
        intake.ingest(self.queue, one)
        for case in manifest['issues'][0]['cases']:
            self.assertEqual(intake.file_hash(case['runner']), case['runner_sha256'])

    def test_every_case_must_pass_and_late_occurrence_stays_pending(self):
        intake.ingest(self.queue, self.capture('one'))
        intake.ingest(self.queue, self.capture('two', seed=2))
        manifest = intake.reserve(self.queue, SOURCE, 'batch')
        ids = {case['case_id'] for case in manifest['issues'][0]['cases']}
        with self.assertRaises(ValueError):
            intake.finish(self.queue, manifest, FIX, {next(iter(ids))})
        intake.ingest(self.queue, self.capture('late', seed=3))
        intake.finish(self.queue, manifest, FIX, ids)
        next_batch = intake.reserve(self.queue, FIX, 'next')
        self.assertEqual(len(next_batch['issues'][0]['cases']), 1)

    def test_release_keeps_old_manifest_and_requires_new_batch_id(self):
        intake.ingest(self.queue, self.capture('one'))
        before = intake.reserve(self.queue, SOURCE, 'batch')
        with self.assertRaises(ValueError):
            intake.reserve(self.queue, FIX, 'batch')
        intake.release(self.queue, 'batch')
        with self.assertRaises(ValueError):
            intake.reserve(self.queue, SOURCE, 'batch')
        after = intake.reserve(self.queue, FIX, 'next')
        self.assertEqual(before['issues'], after['issues'])

    def test_a_payment_failure_replays_only_with_its_actor_view(self):
        """The runner reruns the sweep's payment plan from the recorded view; older payment cases kept none."""
        intake.ingest(self.queue, self.capture('old-payment', stage='payment', error='InvalidAction', view=False))
        intake.ingest(self.queue, self.capture('payment', seed=2, stage='payment', error='InvalidAction'))
        manifest = intake.reserve(self.queue, SOURCE, 'batch')
        cases = sorted((case['artifacts'].get('view') is not None, case['replayable'])
                       for issue in manifest['issues'] for case in issue['cases'])
        self.assertEqual(cases, [(False, False), (True, True)])

    def test_budget_findings_are_retained_outside_fix_batches(self):
        intake.ingest(self.queue, self.capture('budget', stage='root_work_limit'))
        self.assertEqual(intake.reserve(self.queue, SOURCE, 'batch')['issues'], [])

    def test_concurrent_batches_cannot_claim_the_same_family(self):
        intake.ingest(self.queue, self.capture('one'))
        intake.ingest(self.queue, self.capture('two', error='IncompleteKnowledge'))
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda name: intake.reserve(self.queue, SOURCE, name, 1), ('one', 'two')))
        families = [{issue['issue_id'] for issue in manifest['issues']} for manifest in results]
        self.assertEqual(len(families[0] | families[1]), 2)
        self.assertFalse(families[0] & families[1])

    def test_unbound_run_and_artifact_traversal_are_refused(self):
        directory = self.capture('one')
        pins = json.loads((directory / 'run.json').read_text())
        pins['source_commit'] = 'unbound'
        (directory / 'run.json').write_text(json.dumps(pins))
        with self.assertRaises(ValueError):
            intake.ingest(self.queue, directory)
        pins['source_commit'] = SOURCE
        (directory / 'run.json').write_text(json.dumps(pins))
        case = json.loads((directory / 'found.case.json').read_text())
        case['checkpoint'] = '../pack'
        (directory / 'found.case.json').write_text(json.dumps(case))
        refused = intake.ingest(self.queue, directory)
        self.assertEqual(refused['status'], 'failure')
        self.assertEqual(refused['cases'], 0)

    def test_replay_never_resolves_stale_or_timed_out_cases(self):
        intake.ingest(self.queue, self.capture('one'))
        manifest = intake.reserve(self.queue, SOURCE, 'batch')
        with patch.object(run, 'source', return_value=FIX), patch.object(run, 'execute', return_value=(124, 'log')):
            result = run.replay_batch(self.root, self.runner, self.pack, manifest, self.root / 'replay',
                                      resolve_intake=self.queue)
        self.assertEqual(result['status'], 'unresolved')
        self.assertEqual(intake.reserve(self.queue, SOURCE, 'batch'), manifest)

    def test_interrupted_capture_keeps_completed_cases_visible(self):
        directory = self.capture('one')
        (directory / 'partial.case.json').write_text('{"kind":')
        result = intake.ingest(self.queue, directory)
        self.assertEqual(result['cases'], 1)
        self.assertEqual(len(result['rejected']), 1)
        events = directory / 'events.jsonl'
        events.write_text('{"kind":"run"}\n{"kind":')
        values, malformed = run.events(events)
        self.assertEqual(values, [{'kind': 'run'}])
        self.assertTrue(malformed)

    def test_changed_artifact_cannot_receive_replay_credit(self):
        intake.ingest(self.queue, self.capture('one'))
        manifest = intake.reserve(self.queue, SOURCE, 'batch')
        case = manifest['issues'][0]['cases'][0]
        (Path(case['case']).parent / 'checkpoint.pb').write_bytes(b'changed')
        with self.assertRaises(ValueError):
            run.verify_case(case)

    def test_resolution_requires_executable_verdict_for_every_case(self):
        intake.ingest(self.queue, self.capture('one'))
        intake.ingest(self.queue, self.capture('two', seed=2))
        manifest = intake.reserve(self.queue, SOURCE, 'batch')
        def completed(argv, destination, timeout):
            destination.mkdir()
            (destination / 'events.jsonl').write_text(json.dumps({
                'kind': 'replay', 'source_commit': FIX, 'status': 'passed'}) + '\n')
            return 0, 'log'
        with patch.object(run, 'source', return_value=FIX), patch.object(run, 'execute', side_effect=completed):
            result = run.replay_batch(self.root, self.runner, self.pack, manifest, self.root / 'replay',
                                      resolve_intake=self.queue)
        self.assertEqual(result['status'], 'passed')
        self.assertEqual(result['resolution']['status'], 'resolved')
        self.assertEqual(intake.reserve(self.queue, FIX, 'next')['issues'], [])

    def test_discovery_configuration_is_explicit_and_trusted(self):
        config = {'ssh': 'local', 'remote_executor': '/executor', 'remote_config': '/config',
                  'remote_repo': '/repo', 'remote_database': '/db', 'state_dir': '/state'}
        with self.assertRaises(ValueError):
            worker.configuration({**config, 'discovery_intake': '/intake'})
        value = worker.configuration({**config, 'execution_mode': 'trusted-integrator', 'discovery_intake': '/intake'})
        self.assertEqual(value['discovery_max_fixes'], 4)

    def test_opt_in_hook_preserves_packet_authority_on_resume(self):
        intake.ingest(self.queue, self.capture('one'))
        request = {'batch': 'batch', 'target': SOURCE, 'manifest': {'unchanged': True}}
        directory = self.root / 'worker'
        directory.mkdir()
        config = {'discovery_intake': str(self.queue), 'discovery_max_fixes': 4}
        attached = batch.attach(config, request, directory)
        self.assertEqual(attached['manifest'], request['manifest'])
        self.assertFalse(attached['discovery_intake']['validated'])
        self.assertEqual(batch.attach(config, request, directory), attached)
        retained = (directory / 'discovery-intake.json').read_bytes()
        retargeted = batch.attach(config, {**request, 'target': FIX}, directory)
        self.assertEqual(retargeted['discovery_intake']['selected_base'], SOURCE)
        self.assertEqual(retargeted['discovery_intake']['current_target'], FIX)
        self.assertEqual((directory / 'discovery-intake.json').read_bytes(), retained)
        task_request = {**attached, 'round': 1, 'cause': 'new', 'head': SOURCE, 'candidates': [],
                        'manifest_digest': 'd', 'feedback': []}
        self.assertEqual(worker.task(task_request, full=True)['discovery_intake'], attached['discovery_intake'])

    def test_disabled_hook_has_no_side_effects(self):
        request = {'batch': 'batch', 'target': SOURCE}
        self.assertIs(batch.attach({}, request, self.root), request)
        self.assertFalse(self.queue.exists())


if __name__ == '__main__':
    unittest.main()
