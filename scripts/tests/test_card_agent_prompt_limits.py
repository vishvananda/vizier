from pathlib import Path
import unittest


class PromptLimitTests(unittest.TestCase):
    def test_editor_prompts_describe_ceilings_not_repetitions(self):
        root = Path(__file__).resolve().parents[1]
        for name in ('compiler', 'foundation', 'astra-implement'):
            with self.subTest(name=name):
                prompt = (root / f'card-agent-{name}-prompt-v1.txt').read_text()
                self.assertNotIn('(eight passes)', prompt)
                self.assertNotIn('(three passes)', prompt)
                self.assertIn('retry ceiling', prompt)

    def test_compiler_prompt_names_a_real_editing_tool(self):
        prompt = (Path(__file__).resolve().parents[1] / 'card-agent-compiler-prompt-v1.txt').read_text()
        self.assertIn('normal patch tool', prompt)
        self.assertIn('foundation-cases ORACLE_ID CASE_ID...', prompt)

    def test_every_editor_prompt_makes_the_gates_and_result_check_exit_criteria(self):
        root = Path(__file__).resolve().parents[1]
        for name in ('consumer', 'compiler', 'foundation', 'astra-implement'):
            with self.subTest(name=name):
                prompt = ' '.join((root / f'card-agent-{name}-prompt-v1.txt').read_text().split())
                self.assertIn('gates', prompt)
                self.assertIn('result-check FILE', prompt)
                self.assertIn('/tmp', prompt)
                self.assertIn('makes both stale', prompt)
        astra = ' '.join((root / 'card-agent-astra-implement-prompt-v1.txt').read_text().split())
        self.assertNotIn('Leave full workspace lint', astra)
        self.assertIn('rather than leaving lint to validation', astra)

    def test_every_editor_goal_requires_the_exit_gates(self):
        root = Path(__file__).resolve().parents[1]
        for name in ('card-agent-goal-v1.txt', 'card-agent-compiler-goal-v1.txt', 'card-agent-foundation-goal-v1.txt'):
            with self.subTest(name=name):
                goal = ' '.join((root / name).read_text().split())
                self.assertIn('exit gates', goal)
                self.assertIn('result-check', goal)
