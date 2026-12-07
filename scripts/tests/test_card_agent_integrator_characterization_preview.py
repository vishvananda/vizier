"""Narrow says what full's characterization refresh will do with the hashes a batch moved."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_characterization_preview as preview

BASELINE = 'policy/card-scale-behavior.json'
SHARD = 'vizier_compliance::characterization_tests::specialized_paths_preserve_production_hashes_01'


def case(name, trace, event):
    return {'cluster': 'c', 'card': name, 'case': f'compliance/cases/sets/2ED/{name.lower()}.mtg',
            'command_trace_hash': trace, 'event_chain_hash': event}


def failed_shard(cases, name=SHARD):
    """The runner's log for one failing shard: its FAILED line, then the test's panic line naming the shard and
    its assertion with its JSON."""
    thread = name.split('::', 1)[1]
    return (f'VIZIER_TEST {name}\ntest {name} ... FAILED (0.400s)\n'
            f'thread \'{thread}\' (2678911) panicked at crates/vizier-compliance/src/characterization_tests.rs:90:5:\n'
            'assertion `left == right` failed: current characterization:\n'
            + json.dumps(cases, indent=2) + '\n  left: [CaseHash { .. }]\n right: [CaseHash { .. }]\n')


class PreviewTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        subprocess.run(('git', 'init', '-q'), cwd=self.root, check=True)
        (self.root / 'policy').mkdir()
        (self.root / BASELINE).write_text(json.dumps({'schema': 1, 'hash_domains': {}, 'cases': [
            case('Balance', 't1', 'e1'), case('Channel', 't2', 'e2')]}, indent=2) + '\n')
        subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@x', 'add', '-A'), cwd=self.root, check=True)
        subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@x', 'commit', '-qm', 'target'),
                       cwd=self.root, check=True)
        self.target = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=self.root, text=True).strip()

    def test_moved_event_chains_are_re_recorded_and_moved_traces_refused(self):
        moved_event = failed_shard([case('Balance', 't1', 'e9'), case('Channel', 't2', 'e2')])
        self.assertEqual(preview.classify(self.root, self.target, moved_event),
                         ([], ['compliance/cases/sets/2ED/balance.mtg']))
        moved_trace = failed_shard([case('Balance', 't9', 'e9'), case('Channel', 't2', 'e2')])
        self.assertEqual(preview.classify(self.root, self.target, moved_trace),
                         (['compliance/cases/sets/2ED/balance.mtg'], []))
        unknown = failed_shard([case('Fork', 't1', 'e1')])   # not retained by the target: the refresh cannot prove it
        self.assertEqual(preview.classify(self.root, self.target, unknown), (['compliance/cases/sets/2ED/fork.mtg'], []))

    def test_the_preview_rewrites_narrows_failures_into_the_refreshs_verdict(self):
        other = {'check': 'workspace-tests', 'message': 'vizier_magic::tests::other'}
        failures = [other, {'check': 'workspace-tests', 'message': SHARD}]
        record = preview.preview(self.root, self.target, failed_shard([case('Balance', 't1', 'e9')]), failures)
        self.assertEqual(failures, [other])                       # narrow passes on what full re-records
        self.assertEqual((record['verdict'], record['rerecorded'], record['shards']),
                         ('rerecorded', ['compliance/cases/sets/2ED/balance.mtg'], [SHARD]))
        self.assertIn('Leave policy/card-scale-behavior.json as TASK.target\'s', record['message'])
        failures = [{'check': 'workspace-tests', 'message': SHARD}]
        record = preview.preview(self.root, self.target, failed_shard([case('Balance', 't9', 'e1')]), failures)
        self.assertEqual((record['verdict'], [item['check'] for item in failures]), ('refused', ['characterization-preview']))
        self.assertIn('repair the behavior, do not re-record', failures[0]['message'])
        self.assertIn('compliance/cases/sets/2ED/balance.mtg', failures[0]['message'])

    def test_a_shard_reported_several_times_is_one_shard(self):
        # The runner reports a failing shard in its batched run, each isolated rerun and the summary list: batch
        # 759bd079 (2026-09-27) printed 144 arrays for 156 failure lines, and a count match blocked the batch.
        shard_02 = SHARD.replace('_01', '_02')
        block_01 = failed_shard([case('Balance', 't1', 'e9')])
        block_02 = failed_shard([case('Channel', 't2', 'e8')], shard_02)
        text = block_01 * 3 + block_02 * 3 + f'failures:\n    {SHARD}\n    {shard_02}\n'
        failures = [{'check': 'workspace-tests', 'message': SHARD}] * 4 + [{'check': 'workspace-tests', 'message': shard_02}] * 3
        record = preview.preview(self.root, self.target, text, failures)
        self.assertEqual(failures, [])
        self.assertEqual((record['verdict'], record['shards']), ('rerecorded', [SHARD, shard_02]))
        self.assertEqual(record['rerecorded'], ['compliance/cases/sets/2ED/balance.mtg', 'compliance/cases/sets/2ED/channel.mtg'])
        # Repeats of one shard still do not stand in for another that printed nothing.
        failures = [{'check': 'workspace-tests', 'message': SHARD}] * 4 + [{'check': 'workspace-tests', 'message': shard_02}]
        self.assertIsNone(preview.preview(self.root, self.target, block_01 * 4, failures))
        self.assertEqual(len(failures), 5)
        self.assertEqual(preview.shard_names(['vizier_magic::tests::other', SHARD, SHARD, shard_02]),
                         ['characterization_tests::specialized_paths_preserve_production_hashes_01',
                          'characterization_tests::specialized_paths_preserve_production_hashes_02'])

    def test_without_the_evidence_the_failures_stand(self):
        shard_02 = SHARD.replace('_01', '_02')
        failures = [{'check': 'workspace-tests', 'message': SHARD}, {'check': 'workspace-tests', 'message': shard_02}]
        # Two shards failed and one printed a characterization: the other failed some other way.
        self.assertIsNone(preview.preview(self.root, self.target, failed_shard([case('Balance', 't1', 'e9')]), failures))
        self.assertEqual(len(failures), 2)
        self.assertIsNone(preview.preview(self.root, self.target, 'test x ... FAILED\nno json here\n', failures[:1]))
        self.assertIsNone(preview.preview(self.root, self.target, failed_shard([case('Balance', 't1', 'e9')]),
                                          [{'check': 'lint', 'message': 'unrelated'}]))
        (self.root / BASELINE).unlink()
        subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@x', 'commit', '-qam', 'no baseline'),
                       cwd=self.root, check=True)
        self.assertIsNone(preview.classify(self.root, 'HEAD', failed_shard([case('Balance', 't1', 'e9')])))


if __name__ == '__main__':
    unittest.main()
