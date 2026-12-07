"""A round's second full attempt adopts the normalization stages its committed tree already holds."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_normalization_reuse as reuse
import card_agent_optimistic_execution as execution
import card_agent_preflight_bundle as bundle
from card_agent_process import observe_groups

TOOL = {'executor_commit': 'e' * 40, 'tooling_input_digest': 'tooling'}


class NormalizationReuseTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        base = Path(temporary.name).resolve()
        self.root = base / 'worktree'
        self.root.mkdir()
        self.runs = base / 'runs.txt'
        self.evidence = base / 'preflight'
        self.git('init', '-q', '-b', 'main')
        self.write('source.txt', 'one\n')
        self.commit('source')
        self.attempts = 0
        self.observed = []   # the executor's census of the groups its attempts ran

    def git(self, *arguments):
        return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments),
                              cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, path, text):
        (self.root / path).write_text(text)

    def commit(self, message):
        self.git('add', '-A')
        self.git('commit', '-qm', message)

    def tree(self):
        return self.git('rev-parse', 'HEAD^{tree}')

    def commands(self, directory):
        """Stage 0 generates a tracked file and its preparation report; stage 1 creates its evidence
        directory exactly once, as the characterization refresh does."""
        return [('sh', '-c', f'cat source.txt > generated.txt; echo "{{}}" > "$0/publication-preparation.json"; '
                             f'echo publish >> {self.runs}', str(directory)),
                ('sh', '-c', f'mkdir "$0/characterization" && echo proof > "$0/characterization/record" && '
                             f'echo characterize >> {self.runs}', str(directory))]

    def normalize(self, *, tool=TOOL, manual=False):
        """One attempt's normalization: the executor's, whose groups join its census, or one run by hand
        through the same module, as batch 8037cbf1's model did, which the executor never observed."""
        self.attempts += 1
        directory = self.evidence / (f'manual-{self.attempts}' if manual else f'check-{self.attempts}')
        directory.mkdir(parents=True)
        if manual:
            stages = reuse.Stages(directory, 'manifest', tool=tool)
            return directory, execution.run_normalization(self.commands(directory), self.root, directory, reuse=stages)
        stages = reuse.Stages(directory, 'manifest', tool=tool, owned=list(self.observed))
        with observe_groups() as observed:
            steps = execution.run_normalization(self.commands(directory), self.root, directory, reuse=stages)
        self.observed.extend(observed)
        return directory, steps

    def ran(self):
        return self.runs.read_text().split() if self.runs.exists() else []

    def record(self):
        return json.loads((self.evidence / reuse.RECORD).read_text())

    def test_a_rerun_on_the_normalized_tree_adopts_every_stage_from_the_attempt_that_ran_it(self):
        before = self.tree()
        first, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'])
        self.assertEqual((self.root / 'generated.txt').read_text(), 'one\n')
        record = self.record()
        self.assertEqual([stage['outputs'] for stage in record['stages']], [['generated.txt'], []])
        self.assertEqual([stage['evidence'] for stage in record['stages']],
                         [['publication-preparation.json'], ['characterization']])
        self.assertEqual(record['stages'][0]['pre_tree'], before)
        self.assertEqual(record['stages'][0]['post_tree'], record['stages'][1]['pre_tree'])
        self.assertEqual(record['stages'][1]['command'][-1], reuse.PLACEHOLDER)
        self.assertNotEqual(record['stages'][0]['key'], record['stages'][1]['key'])
        self.assertEqual([step['commit'] for step in steps], [self.git('rev-parse', 'HEAD')] * 2)

        second, again = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'], 'the retained stages ran again')
        self.assertEqual([step['reused']['from'] for step in again], [str(first)] * 2)
        self.assertEqual([step['reused']['key'] for step in again], [stage['key'] for stage in record['stages']])
        self.assertEqual([step['commit'] for step in again], [self.git('rev-parse', 'HEAD')] * 2)
        self.assertEqual([step['log'] for step in again], [step['log'] for step in steps])
        self.assertEqual((second / 'characterization/record').read_text(), 'proof\n')
        self.assertEqual((second / 'publication-preparation.json').read_text(), '{}\n')
        spans = [json.loads(line) for line in (second / 'timeline.jsonl').read_text().splitlines()]
        self.assertEqual({span['binding']['reused_from'] for span in spans}, {str(first)})
        self.assertFalse((second / 'normalization-0.log').exists())

    def test_a_changed_input_a_changed_tool_or_lost_evidence_runs_the_stage_again(self):
        first, _ = self.normalize()
        self.write('source.txt', 'two\n')
        self.commit('change an input')
        self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 2)
        self.assertEqual((self.root / 'generated.txt').read_text(), 'two\n')
        self.normalize(tool={**TOOL, 'executor_commit': 'f' * 40})
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 3)
        (self.evidence / 'check-3' / 'normalization-0.log').unlink()
        _, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 4)
        self.assertNotIn('reused', steps[0])

    def test_an_edited_output_runs_its_stage_and_later_stages_are_adopted_once_the_tree_matches(self):
        self.normalize()
        normalized = self.tree()
        self.write('generated.txt', 'edited by hand\n')
        self.commit('edit a generated output')
        _, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize', 'publish'])
        self.assertEqual(self.tree(), normalized)
        self.assertNotIn('reused', steps[0])
        self.assertIn('reused', steps[1])

    def test_a_stage_run_outside_the_executor_is_not_adopted_even_with_a_matching_digest(self):
        manual, _ = self.normalize(manual=True)
        self.assertEqual(self.ran(), ['publish', 'characterize'])
        self.assertEqual({stage['directory'] for stage in self.record()['stages']}, {str(manual)})
        _, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 2, 'the executor ran what it had not observed')
        self.assertFalse(any('reused' in step for step in steps))
        # A hand run after the executor's replaces the record's stages; the next attempt runs them again.
        self.normalize(manual=True)
        _, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 4)
        self.assertFalse(any('reused' in step for step in steps))
        # With no census at all, as outside the executor, nothing is adopted.
        stages = reuse.Stages(self.evidence / 'check-x', 'manifest', tool=TOOL)
        self.assertIsNone(stages.reusable(self.root, 0, self.commands(self.evidence / 'check-x')[0]))

    def test_an_adopted_publication_stage_leaves_a_fresh_characterization_stage_its_directory(self):
        first, _ = self.normalize()
        shutil.rmtree(first / 'characterization')   # only the characterization stage's evidence is lost
        second, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize', 'characterize'])
        self.assertEqual(steps[0]['reused']['from'], str(first))
        self.assertNotIn('reused', steps[1])
        self.assertEqual((second / 'publication-preparation.json').read_text(), '{}\n')
        self.assertEqual((second / 'characterization/record').read_text(), 'proof\n')
        self.assertEqual([stage['directory'] for stage in self.record()['stages']], [str(first), str(second)])
        # A third attempt adopts each stage from the attempt that ran it.
        third, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize', 'characterize'])
        self.assertEqual([step['reused']['from'] for step in steps], [str(first), str(second)])
        self.assertEqual((third / 'characterization/record').read_text(), 'proof\n')

    def test_a_missing_retained_directory_or_an_unreadable_record_runs_the_stages(self):
        first, _ = self.normalize()
        shutil.rmtree(first)
        _, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 2)
        self.assertFalse(any('reused' in step for step in steps))
        record = self.evidence / reuse.RECORD
        for broken in ('not json', record.read_text()[:-40], json.dumps({'contract': 'card-normalization-reuse-v1',
                                                                          'stages': self.record()['stages']}),
                       json.dumps({'contract': reuse.CONTRACT, 'stages': [None, {'index': 0}]})):
            record.write_text(broken)
            _, steps = self.normalize()
            self.assertFalse(any('reused' in step for step in steps), broken[:40])
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 6)
        self.assertEqual(len(self.record()['stages']), 2)
        _, steps = self.normalize()
        self.assertEqual(self.ran(), ['publish', 'characterize'] * 6, 'the rewritten record is adopted')

    def test_the_bundle_finds_process_evidence_for_an_adopted_stage_the_executor_ran(self):
        self.normalize()
        _, steps = self.normalize()
        self.assertTrue(all('reused' in step for step in steps))
        receipt = {'normalization': steps, 'validation': {'checks': []}}
        bundle.require_groups(receipt, self.observed)
        # The refusal batch 8037cbf1 met: an adopted stage whose command no owned group ran.
        _, manual = self.normalize(manual=True)
        with self.assertRaisesRegex(ValueError, 'preflight commands lack executor-owned process evidence'):
            bundle.require_groups({**receipt, 'normalization': manual}, self.observed)

    def test_the_input_digest_excludes_only_the_outputs(self):
        before = self.tree()
        self.normalize()
        after = self.tree()
        self.assertNotEqual(before, after)
        with_outputs = [reuse.input_digest(self.root, tree, ['generated.txt'], TOOL, ['publish']) for tree in (before, after)]
        self.assertEqual(with_outputs[0], with_outputs[1])
        self.assertNotEqual(reuse.input_digest(self.root, before, [], TOOL, ['publish']),
                            reuse.input_digest(self.root, after, [], TOOL, ['publish']))
        self.assertNotEqual(with_outputs[0], reuse.input_digest(self.root, before, ['generated.txt'], TOOL, ['other']))


if __name__ == '__main__':
    unittest.main()
