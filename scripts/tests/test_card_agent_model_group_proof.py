import json
import os
import signal
import sys
import unittest
from unittest.mock import patch

import card_agent_model_group_proof as proof
import card_agent_optimistic_execution as execution
from card_agent_fixtures import OPTIMISTIC as fixtures


class ModelProofTests(unittest.TestCase):
    setUp = fixtures.OptimisticTests.setUp
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job

    def run_model(self, code, journal, job):
        runner = execution.module('card-agent-runner')
        agent = self.root/'agent'
        agent.write_text('#!' + sys.executable + '\n' + code)
        agent.chmod(0o755)
        paths = {'worktree': self.repo, 'job': self.root/'job.json', 'result': self.root/'result.json',
                 'log': self.root/'agent.log'}
        with patch.dict(os.environ, {proof.ENV: str(journal.resolve())}), \
                patch.object(runner, 'agent_environment', return_value=os.environ.copy()), \
                patch.object(runner, 'write_state'), patch.object(runner, 'persist_tool_state'), \
                patch.object(runner, 'execution_timeout', return_value=10), \
                patch.object(runner, 'validate_result_handoff', side_effect=ValueError('test lifecycle complete')):
            with self.assertRaisesRegex(ValueError, 'test lifecycle complete'):
                runner.run_prepared_attempt(paths, job, agent, stream_log=False, keep_worktree=True)

    def test_a_rejected_run_records_why_the_wrapper_refused_it(self):
        """The park has to name its cause, or the next operator greps a 53 MB log."""
        import subprocess
        runner = execution.module('card-agent-runner')
        job = self.job()
        journal = self.root / 'proof.jsonl'
        proof.initialize(journal, job, job['job_id'])
        agent = self.root / 'rejecting-agent'
        agent.write_text('#!' + sys.executable + '\n'
                         'import sys\n'
                         'print("thinking about the assignment")\n'
                         'print("completed card result left goal active", file=sys.stderr)\n'
                         'sys.exit(1)\n')
        agent.chmod(0o755)
        paths = {'worktree': self.repo, 'job': self.root / 'job.json',
                 'result': self.root / 'result.json', 'log': self.root / 'agent.log'}
        with patch.dict(os.environ, {proof.ENV: str(journal.resolve())}), \
                patch.object(runner, 'agent_environment', return_value=os.environ.copy()), \
                patch.object(runner, 'write_state') as state, \
                patch.object(runner, 'persist_tool_state'), \
                patch.object(runner, 'execution_timeout', return_value=10):
            with self.assertRaises(subprocess.CalledProcessError):
                runner.run_prepared_attempt(paths, job, agent, stream_log=False, keep_worktree=True)
        failed = [call for call in state.call_args_list if call.args[1] == 'agent-failed']
        self.assertEqual(len(failed), 1)
        recorded = failed[0].args[2]
        self.assertEqual(recorded['exit_code'], 1)
        self.assertIn('completed card result left goal active', recorded['output_tail'])
        self.assertLessEqual(len(recorded['output_tail']), 8)

    def test_runner_records_all_normal_model_invocations(self):
        job = self.job()
        journal = self.root/'proof.jsonl'
        proof.initialize(journal, job, job['job_id'])
        self.run_model('pass\n', journal, job)
        self.run_model('pass\n', journal, job)
        observations = proof.observations(journal, job, job['job_id'])
        self.assertEqual(len(observations), 2)
        self.assertTrue(all(item['stopped'] for item in observations))

    def test_runner_records_lingering_detached_model_group(self):
        job = self.job()
        journal = self.root/'proof.jsonl'
        pid = self.root/'owned-child.pid'
        proof.initialize(journal, job, job['job_id'])
        code = ('import subprocess,sys\nfrom pathlib import Path\n'
                'p=subprocess.Popen([sys.executable,"-c","import time;time.sleep(30)"],'
                'stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)\n'
                f'Path({str(pid)!r}).write_text(str(p.pid))\n')
        try:
            self.run_model(code, journal, job)
            observations = proof.observations(journal, job, job['job_id'])
            self.assertEqual(len(observations), 1)
            self.assertFalse(observations[0]['stopped'])
        finally:
            if pid.exists():
                try:
                    os.kill(int(pid.read_text()), signal.SIGTERM)
                except ProcessLookupError:
                    pass

    def test_missing_partial_wrong_attempt_or_unfinished_proof_is_not_stopped(self):
        job = self.job()
        journal = self.root/'proof.jsonl'
        self.assertFalse(proof.observations(journal, job, job['job_id'])[0]['stopped'])
        proof.initialize(journal, job, job['job_id'])
        self.assertFalse(proof.observations(journal, job, 'other')[0]['stopped'])
        proof.started(journal, 123)
        self.assertFalse(proof.observations(journal, job, job['job_id'])[0]['stopped'])
        with journal.open('a') as stream:
            stream.write('{partial')
        self.assertFalse(proof.observations(journal, job, job['job_id'])[0]['stopped'])

    def test_an_attempt_that_started_no_model_has_no_group_to_prove(self):
        job = self.job()
        journal = self.root/'proof.jsonl'
        proof.initialize(journal, job, job['job_id'])
        proof.no_model(journal)
        self.assertEqual(proof.observations(journal, job, job['job_id']), [])
        # It is a whole-attempt statement: beside a started model it proves nothing.
        proof.started(journal, 123)
        self.assertFalse(proof.observations(journal, job, job['job_id'])[0]['stopped'])

    def test_runner_refuses_editor_writable_proof_and_hides_environment(self):
        job = self.job()
        journal = self.repo/'proof.jsonl'
        proof.initialize(journal, job, job['job_id'])
        with patch.dict(os.environ, {proof.ENV: str(journal.resolve())}):
            with self.assertRaisesRegex(ValueError, 'editor-writable'):
                proof.prepare({'worktree': self.repo}, job)
        runner = execution.module('card-agent-runner')
        paths = dict.fromkeys(('job', 'prompt', 'thread', 'goal', 'runtime_tool_state', 'worktree'), self.root/'unused')
        with patch.dict(os.environ, {proof.ENV: str(journal)}):
            environment = runner.agent_environment(paths, {**job, 'model': 'test', 'reasoning_effort': 'test'})
        self.assertNotIn(proof.ENV, environment)


if __name__ == '__main__':
    unittest.main()
