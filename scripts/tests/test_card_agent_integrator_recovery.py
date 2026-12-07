"""A local crash cannot free another host's or a still-running model's slot."""

import json
import os
import signal
import subprocess
import sys
import time
import unittest
from unittest.mock import patch

import card_agent_integrator_lease as lease
import card_agent_integrator_recovery as recovery
import card_agent_optimistic_integrator_worker as worker
import card_agent_process as recovery_process
from card_agent_process import bounded_run
import test_card_agent_integrator_resources as fixtures


class RecoveryTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.IntegratorResourceTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config = self.f.config
        self.f.path = self.f.f.root / 'integrator' / 'resource.json'
        self.path = self.f.path
        for name, value in (('binding', {'commit': 'a' * 40, 'input_digest': 'b' * 64, 'clean_inputs': True}),
                            ('owner_alive', False)):
            patcher = patch.object(recovery, name, return_value=value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def retained(self):
        with self.assertRaisesRegex(OSError, 'transport failed'):
            with self.f.own():
                bounded_run([sys.executable, '-c', 'pass'], check=True)
                raise OSError('transport failed after completed child')
        return json.loads(self.path.read_text())

    def recover(self, apply=False):
        return recovery.recover(self.config, self.path, apply=apply, remote_authority=False)

    def test_inspection_is_read_only_and_complete_stop_evidence_can_be_released(self):
        self.retained()
        before = self.path.read_bytes()
        self.assertEqual(self.recover()['status'], 'recoverable')
        self.assertEqual(self.path.read_bytes(), before)
        self.assertEqual(len(self.f.f.active()), 1)
        self.assertEqual(self.recover(True)['status'], 'released')
        self.assertEqual(self.f.f.active(), [])
        self.assertEqual(self.recover(True)['status'], 'released')

    def test_live_owner_and_unavailable_group_census_retain_capacity(self):
        self.retained()
        with patch.object(recovery, 'owner_alive', return_value=True):
            self.assertEqual(self.recover(True)['status'], 'held')
        with patch.object(recovery, 'inspect_group', return_value={'stopped': False, 'evidence': 'census denied'}):
            self.assertEqual(self.recover(True)['status'], 'held')
        self.assertEqual(len(self.f.f.active()), 1)

    def test_a_group_that_was_still_live_at_the_final_census_is_checked_again_not_refused(self):
        """A browser's helpers outlive it by a moment; the wrapper's census can catch them alive."""
        state = self.retained()
        evidence = json.loads(state['quiescence']['evidence'])
        evidence['groups'][0].update(stopped=False, evidence='owned process-group census: live members')
        state['quiescence'] = {'stopped': False, 'evidence': json.dumps(evidence, sort_keys=True)}
        self.path.write_text(json.dumps(state))
        journal = self.path.with_suffix('.groups.jsonl')
        rows = [json.loads(line) for line in journal.read_text().splitlines()]
        for row in rows:
            if row['kind'] == 'finished':
                row.update(stopped=False, evidence='owned process-group census: live members')
        journal.write_text(''.join(json.dumps(row) + '\n' for row in rows))
        # Still alive now: the capacity stays held.
        with patch.object(recovery, 'inspect_group', return_value={'stopped': False, 'evidence': 'live members'}):
            self.assertEqual(self.recover(True)['status'], 'held')
        self.assertEqual(len(self.f.f.active()), 1)
        # Gone now: the fresh census of that exact group releases it.
        self.assertEqual(self.recover(True)['status'], 'released')
        self.assertEqual(self.f.f.active(), [])

    def test_wrong_host_or_executor_cannot_reclaim_a_mac_reservation(self):
        self.retained()
        with patch.object(recovery.platform, 'node', return_value='ralph'):
            self.assertEqual(self.recover(True)['status'], 'held')
        with patch.object(recovery, 'binding', return_value={
                'commit': 'c' * 40, 'input_digest': 'b' * 64, 'clean_inputs': True}):
            self.assertEqual(self.recover(True)['status'], 'held')
        self.assertEqual(len(self.f.f.active()), 1)

    def killed(self, unfinished=True):
        """The live incident's shape: SIGKILL between a group's `started` row and its `finished` row."""
        state = self.retained()
        state['phase'] = 'running'
        state.pop('quiescence')
        lease.save(self.path, state)
        journal = self.path.with_suffix('.groups.jsonl')
        rows = journal.read_text().splitlines()
        if unfinished:
            journal.write_text(rows[0] + '\n')
        self.pgid = json.loads(rows[0])['pgid']
        self.batch = state['intent']['request']['batch']
        self.census = [{'pid': os.getpid(), 'ppid': 1, 'command': 'python3 recover --record ' + str(self.path),
                        'cwd': str(self.path.parent)},
                       {'pid': 1, 'ppid': 0, 'command': 'init', 'cwd': '/'},
                       {'pid': 7, 'ppid': 1, 'command': 'python3 card-agent-optimistic-integrator.py run',
                        'cwd': '/staging/repo'}]
        patcher = patch.object(recovery, 'live_processes', side_effect=lambda: list(self.census))
        patcher.start()
        self.addCleanup(patcher.stop)
        return state

    def test_running_record_with_a_complete_journal_still_needs_a_reboot_or_the_killed_path(self):
        state = self.killed(unfinished=False)
        self.assertEqual(self.recover()['recovery'], 'killed-running')
        with self.assertRaisesRegex(ValueError, 'needs --reason'):
            self.recover(True)
        self.assertEqual(len(self.f.f.active()), 1)
        another_boot = ('darwin:1:0' if state['owner_process']['boot'].startswith('darwin:')
                        else 'linux:11111111-1111-1111-1111-111111111111')
        with patch.object(recovery, 'boot_identity', return_value=another_boot):
            self.assertEqual(self.recover(True)['status'], 'released')
        self.assertEqual(self.f.f.active(), [])

    def test_killed_running_wrapper_is_released_after_group_and_host_censuses(self):
        self.killed()
        before = self.path.read_bytes()
        inspected = self.recover()
        self.assertEqual((inspected['status'], inspected['recovery']), ('recoverable', 'killed-running'))
        self.assertEqual(self.path.read_bytes(), before)
        with self.assertRaisesRegex(ValueError, 'needs --reason'):
            self.recover(True)
        with self.assertRaisesRegex(ValueError, 'needs --reason'):
            recovery.recover(self.config, self.path, apply=True, remote_authority=False, reason=' ')
        self.assertEqual(len(self.f.f.active()), 1)
        released = recovery.recover(self.config, self.path, apply=True, remote_authority=False,
                                    reason='unit stop SIGKILLed the wrapper; verified no live turn')
        self.assertEqual(released['status'], 'released')
        self.assertEqual(self.f.f.active(), [])
        state = json.loads(self.path.read_text())
        self.assertEqual(state['phase'], 'released')
        evidence = json.loads(state['quiescence']['evidence'])
        self.assertEqual(evidence['operator_reason'], 'unit stop SIGKILLed the wrapper; verified no live turn')
        self.assertEqual(evidence['journal']['unfinished'], [self.pgid])
        self.assertEqual([item['pgid'] for item in evidence['groups']], [self.pgid])
        self.assertEqual(evidence['host_census']['matches'], [])
        self.assertEqual(evidence['host_census']['excluded'], [os.getpid(), 1])
        self.assertEqual(evidence['host_census']['needles'], [state['intent']['token'], str(self.path.parent), self.batch])
        self.assertEqual(evidence['executor']['lineage'], 'exact')
        self.assertEqual(evidence['owner_process'], state['owner_process'])
        # Replay of the same proof, as for any lost release response.
        self.assertEqual(recovery.recover(self.config, self.path, apply=True, remote_authority=False,
                                          reason='again')['status'], 'released')

    def test_killed_running_wrapper_stays_held_while_anything_names_the_turn(self):
        state = self.killed()
        token = state['intent']['token']
        for stranger in ({'command': 'codex exec', 'cwd': str(self.path.parent / 'worktree')},
                         {'command': 'bash -c ' + token, 'cwd': None},
                         {'command': 'cargo test', 'cwd': '/somewhere/batches/' + self.batch + '/worktree'}):
            self.census.append({'pid': 99, 'ppid': 1, **stranger})
            result = self.recover(True)
            self.assertEqual(result['status'], 'held')
            self.assertIn('still name this turn', result['reason'])
            self.assertEqual(result['host_census']['matches'][0]['pid'], 99)
            self.census.pop()
        # The operator's own shell names the record; it is an ancestor, not the turn.
        self.census[1]['command'] = 'bash -c python3 recover --record ' + str(self.path)
        self.assertEqual(self.recover()['status'], 'recoverable')
        with patch.object(recovery, 'inspect_group', return_value={'pgid': self.pgid, 'stopped': False, 'evidence': 'live'}):
            self.assertEqual(self.recover(True)['status'], 'held')
        with patch.object(recovery, 'live_processes', side_effect=OSError('no /proc')):
            self.assertIn('census unavailable', self.recover(True)['reason'])
        with patch.object(recovery, 'live_processes', return_value=[self.census[1]]):
            self.assertIn('census unavailable', self.recover(True)['reason'])
        with patch.object(recovery, 'owner_alive', return_value=True):
            self.assertIn('still present', self.recover(True)['reason'])
        self.assertEqual(len(self.f.f.active()), 1)

    def test_only_a_killed_running_record_may_be_released_by_a_descendant_executor(self):
        self.killed()
        descendant = {'commit': 'c' * 40, 'input_digest': 'd' * 64, 'clean_inputs': True}
        with patch.object(recovery, 'binding', return_value=descendant):
            with patch.object(recovery, 'descendant_executor', return_value=False):
                self.assertIn('exact clean executor pin', self.recover(True)['reason'])
            with patch.object(recovery, 'descendant_executor', return_value=True) as lineage:
                result = recovery.recover(self.config, self.path, apply=True, remote_authority=False,
                                          reason='switched runtime mid-turn')
        lineage.assert_called_with('a' * 40, 'c' * 40)
        self.assertEqual(result['status'], 'released')
        evidence = json.loads(json.loads(self.path.read_text())['quiescence']['evidence'])
        self.assertEqual(evidence['executor'], {'record': 'a' * 40, 'recovering': 'c' * 40, 'lineage': 'descendant'})
        self.assertEqual(self.f.f.active(), [])
        # A retained record wrote its own final census under its pin and keeps that binding.
        self.retained()
        with patch.object(recovery, 'binding', return_value=descendant), \
                patch.object(recovery, 'descendant_executor', return_value=True):
            self.assertIn('exact clean executor pin', self.recover(True)['reason'])
        self.assertEqual(len(self.f.f.active()), 1)

    def test_descendant_executor_is_verified_with_git_ancestry(self):
        repo = self.f.f.repo
        parent = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=repo, text=True).strip()
        subprocess.run(('git', 'commit', '-qm', 'Advance the executor', '--allow-empty'), cwd=repo, check=True)
        head = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=repo, text=True).strip()
        with patch.object(recovery, 'ROOT', repo):
            self.assertTrue(recovery.descendant_executor(parent, head))
            self.assertTrue(recovery.descendant_executor(head, head))
            self.assertFalse(recovery.descendant_executor(head, parent))
            self.assertFalse(recovery.descendant_executor('HEAD', head))

    def test_worker_run_exits_after_a_stop_without_another_pass(self):
        state = self.f.f.root / 'worker-state'
        config = {'ssh': 'local', 'remote_executor': '/x', 'remote_config': '/x/c.json', 'remote_repo': '/x/r',
                  'remote_database': '/x/s.sqlite', 'state_dir': str(state)}
        passes = []
        def once(config):
            passes.append(1)
            os.kill(os.getpid(), signal.SIGTERM)
            time.sleep(1)
            return {'status': 'idle'}
        with patch.object(worker, 'once', side_effect=once):
            result = worker.run(config, sleep=lambda seconds: self.fail('slept after a stop'))
        self.assertEqual(result['status'], 'stopped')
        self.assertEqual(result['stop']['signal'], 'SIGTERM')
        self.assertIn('interrupted', result['last']['error'])
        self.assertEqual(passes, [1])
        self.assertEqual(json.loads((state / 'worker.json').read_text())['result']['status'], 'stopped')
        self.assertIsNone(recovery_process.stop_requested())
        # A stop during the idle wait ends the loop without another pass either.
        def idle(config):
            passes.append(2)
            return {'status': 'idle'}
        def interrupted_sleep(seconds):
            os.kill(os.getpid(), signal.SIGTERM)
            time.sleep(1)
        with patch.object(worker, 'once', side_effect=idle):
            result = worker.run(config, sleep=interrupted_sleep)
        self.assertEqual((result['status'], result['last']['status'], passes), ('stopped', 'idle', [1, 2]))
        attempt = state / 'attempt-1'
        with recovery_process.stop_signals():
            recovery_process.request_stop(signal.SIGTERM)
            with self.assertRaisesRegex(recovery_process.OperationalFailure, 'no new model turn'):
                worker.run_agent(config, state, state, 'prompt', attempt)
        self.assertFalse(attempt.exists())

    def test_lost_release_replays_the_exact_recovery_proof(self):
        self.retained()
        invoke = lease.call
        def lost(config, verb, value, **kwargs):
            invoke(config, verb, value, **kwargs)
            raise OSError('release response lost')
        with patch.object(lease, 'call', side_effect=lost), self.assertRaisesRegex(OSError, 'response lost'):
            self.recover(True)
        previous = json.loads(self.path.read_text())['quiescence']
        self.assertEqual(self.recover(True)['status'], 'released')
        self.assertEqual(json.loads(self.path.read_text())['quiescence'], previous)

    def test_missing_or_changed_journal_never_releases_capacity(self):
        self.retained()
        journal = self.path.with_suffix('.groups.jsonl')
        lines = journal.read_text().splitlines()
        journal.write_text(lines[0] + '\n')
        self.assertEqual(self.recover(True)['status'], 'held')
        journal.unlink()
        with self.assertRaisesRegex(ValueError, 'regular local evidence'):
            self.recover(True)
        self.assertEqual(len(self.f.f.active()), 1)

    def test_recovery_and_model_starts_share_one_exclusive_worker_lock(self):
        with worker.worker_lock(self.config):
            with self.assertRaises(BlockingIOError):
                with worker.worker_lock(self.config):
                    self.fail('another local owner acquired the worker lock')
        with worker.worker_lock(self.config):
            self.assertEqual(recovery.boot_identity(), recovery.process_identity()['boot'])


if __name__ == '__main__':
    unittest.main()
