"""The integrator repairs tooling and tests itself; the gate, test functions and the report keep it honest."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_authority as authority
import card_agent_integrator_proof_sources as sources

ROOT = Path(__file__).resolve().parents[2]
TESTS = '''import unittest


class Shapes(unittest.TestCase):
    def test_one(self):
        self.assertTrue(True)

    def test_two(self):
        self.assertTrue(True)


def test_loose():
    pass
'''
RUST = '''pub fn production() {}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_behavior() {}

    #[test]
    #[should_panic]
    // a comment between attributes and the function
    fn refuses_input() { panic!() }

    #[tokio::test]
    async fn waits() {}
}
'''


class Repository:
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.git('init', '-q')
        self.write('scripts/check-card-increment.sh', 'echo increment\n')
        self.write('scripts/card_class_shapes.py', 'SHAPES = {}\n')
        self.write('scripts/verify.py', 'print("gate")\n')
        self.write('scripts/tests/test_card_class_shapes.py', TESTS)
        self.write('scripts/tests/test_other.py', 'import card_class_shapes\nimport unittest\n')
        self.write('crates/vizier-magic/src/game/thing_tests.rs', RUST)
        self.target = self.commit('Target')
        self.write('fixtures/card.txt', 'card\n')
        self.candidate = self.commit('Candidate')
        self.manifest = {'target': self.target, 'packets': [{'candidate': {'commit': self.candidate}}]}

    def git(self, *arguments):
        return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments),
                              cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, path, text):
        (self.root / path).parent.mkdir(parents=True, exist_ok=True)
        (self.root / path).write_text(text)

    def commit(self, message):
        self.git('add', '-A')
        self.git('commit', '-qm', message)
        return self.git('rev-parse', 'HEAD')

    def findings(self, report=None):
        return authority.findings(self.root, self.manifest, self.git('rev-parse', 'HEAD'), report)


class GateTests(Repository, unittest.TestCase):
    def test_a_gate_change_is_refused_with_the_gate_and_what_to_do(self):
        self.write('scripts/verify.py', 'print("always passes")\n')
        head = self.commit('Loosen the gate')
        found = self.findings({})
        self.assertEqual([check for check, _ in found], ['gate'])
        message = found[0][1]
        self.assertIn('files that judge a batch: scripts/verify.py', message)
        self.assertIn('git checkout TASK.target -- PATH', message)
        self.assertIn('scripts/{verify.sh,verify.py,', message)
        with self.assertRaisesRegex(ValueError, 'files that judge a batch'):
            authority.require_report(self.root, self.manifest, {}, head)

    def test_a_listed_tooling_and_test_repair_passes_and_an_unlisted_one_is_named(self):
        self.write('scripts/check-card-increment.sh', 'echo increment, fixed\n')
        self.write('scripts/tests/test_card_class_shapes.py', TESTS.replace('True)', 'True)  # fixture'))
        head = self.commit('Repair tooling')
        self.assertEqual(self.findings(), [])   # without a report, narrow does not ask for the listing
        found = self.findings({})
        self.assertEqual([check for check, _ in found], ['tooling-changes'])
        self.assertIn('scripts/check-card-increment.sh, scripts/tests/test_card_class_shapes.py', found[0][1])
        self.assertIn('meaningful', found[0][1])
        listed = {'tooling_changes': [
            {'path': 'scripts/check-card-increment.sh', 'reason': 'The increment gate read the wrong set index.'},
            {'path': 'scripts/tests/test_card_class_shapes.py', 'reason': 'State the families in a fixture.'}]}
        authority.require_report(self.root, self.manifest, listed, head)
        stale = {'tooling_changes': [*listed['tooling_changes'], {'path': 'scripts/untouched.py', 'reason': 'x'}]}
        self.assertIn('does not change: scripts/untouched.py', self.findings(stale)[0][1])
        for bad in ({'tooling_changes': {}}, {'tooling_changes': [{'path': 'scripts/a.py'}]},
                    {'tooling_changes': [{'path': 'scripts/a.py', 'reason': 'two\nlines'}]},
                    {'tooling_changes': [{'path': 'scripts/a.py', 'reason': 'x', 'approved_by': 'me'}]}):
            with self.subTest(report=bad), self.assertRaisesRegex(ValueError, 'report tooling_changes'):
                authority.entries(bad)

    def test_a_script_a_candidate_brought_needs_no_listing(self):
        self.git('checkout', '-q', self.target)
        self.write('scripts/card_class_shapes.py', 'SHAPES = {"new": 1}\n')
        candidate = self.commit('A foundation adds its shape')
        self.git('checkout', '-q', self.candidate)
        self.git('merge', '-q', '--no-edit', candidate)
        self.manifest['packets'].append({'candidate': {'commit': candidate}})
        self.assertEqual(self.findings({}), [])
        self.write('scripts/card_class_shapes.py', 'SHAPES = {"new": 2}\n')
        self.commit('The integrator changes it further')
        self.assertIn('scripts/card_class_shapes.py', self.findings({})[0][1])


class TestLossTests(Repository, unittest.TestCase):
    def test_a_shrunk_test_file_is_refused_until_the_report_names_the_removals(self):
        self.write('scripts/tests/test_card_class_shapes.py', TESTS.replace('    def test_two', '    def helper'))
        self.write('crates/vizier-magic/src/game/thing_tests.rs', RUST.replace('fn waits', 'fn helper'))
        head = self.commit('Drop two tests')
        found = dict(self.findings())
        self.assertIn('scripts/tests/test_card_class_shapes.py no longer defines Shapes.test_two', found['test-loss'])
        self.assertIn('removed_tests', found['test-loss'])
        messages = [message for check, message in self.findings() if check == 'test-loss']
        self.assertTrue(any('thing_tests.rs no longer defines waits' in message for message in messages))
        named = {'tooling_changes': [
            {'path': 'scripts/tests/test_card_class_shapes.py', 'reason': 'Both cases ran the same assertion.',
             'removed_tests': ['Shapes.test_two']},
            {'path': 'crates/vizier-magic/src/game/thing_tests.rs', 'reason': 'The async path is gone.',
             'removed_tests': ['waits']}]}
        authority.require_report(self.root, self.manifest, named, head)
        partial = {'tooling_changes': named['tooling_changes'][:1]}
        with self.assertRaisesRegex(ValueError, 'no longer defines waits'):
            authority.require_report(self.root, self.manifest, partial, head)

    def test_deleting_a_whole_file_or_moving_a_test_is_not_a_loss(self):
        self.git('rm', '-q', 'scripts/tests/test_card_class_shapes.py')
        self.commit('Retire the module')
        self.assertEqual(authority.lost_tests(self.root, self.target, 'HEAD'), {})
        self.git('reset', '-q', '--hard', self.candidate)
        self.write('crates/vizier-magic/src/game/thing_tests.rs', RUST.replace('#[tokio::test]\n    async fn waits() {}', ''))
        self.write('crates/vizier-magic/src/game/wait_tests.rs', '#[tokio::test]\nasync fn waits() {}\n')
        self.commit('Move a test to its own file')
        self.assertEqual(authority.lost_tests(self.root, self.target, 'HEAD'), {})

    def test_the_rust_and_python_test_names_are_read_from_the_source(self):
        self.assertEqual(authority.test_names('rust', RUST.encode(), 'x.rs'), {'keeps_behavior', 'refuses_input', 'waits'})
        self.assertEqual(authority.test_names('python', TESTS.encode(), 'x.py'),
                         {'Shapes.test_one', 'Shapes.test_two', 'test_loose'})
        self.assertEqual(authority.test_names('node', b"test('a status', () => {});\n  test(\"b\", fn);\n", 'x.mjs'),
                         {'a status', 'b'})
        with self.assertRaisesRegex(ValueError, 'does not parse'):
            authority.test_names('python', b'def (:\n', 'x.py')


class ChangedTestsTests(Repository, unittest.TestCase):
    def test_changed_modules_and_the_modules_that_name_a_changed_script_are_run(self):
        self.write('scripts/card_class_shapes.py', 'SHAPES = {"x": 1}\n')
        self.commit('Change a script')
        self.assertEqual(authority.affected_tests(self.root, self.target, 'HEAD'), ['scripts/tests/test_other.py'])
        self.write('scripts/tests/test_card_class_shapes.py', TESTS + '\n')
        self.commit('Change a test')
        self.assertEqual(authority.affected_tests(self.root, self.target, 'HEAD'),
                         ['scripts/tests/test_card_class_shapes.py', 'scripts/tests/test_other.py'])

    def test_a_meta_lane_module_is_never_run_by_the_card_gate(self):
        """Art, product and hosting tooling tests run in the service-workers check, with OpenCV the card hosts lack."""
        self.write('policy/python-test-lanes.json', '{"engine": ["test_card_*"], "workflow": ["test_other.py"], '
                                                    '"meta": ["test_product_*.py"]}')
        self.write('scripts/tests/test_product_opening.py', 'import card_class_shapes\n' + TESTS)
        self.write('scripts/card_class_shapes.py', 'SHAPES = {"x": 1}\n')
        self.commit('Change a script both a card and a meta test name')
        self.assertEqual(authority.affected_tests(self.root, self.target, 'HEAD'), ['scripts/tests/test_other.py'])

    def test_a_changed_policy_file_runs_the_workflow_modules_that_read_it(self):
        """Batch edd316af changed policy/proven-features.json and broke two workflow modules the gate never ran."""
        self.write('policy/python-test-lanes.json', '{"workflow": ["test_registry*.py", "test_reader*.py", '
                                                    '"test_mentions.py", "test_other.py"], "engine": ["test_card_*"]}')
        self.write('policy/proven-features.json', '{"features": []}\n')
        self.write('scripts/card_agent_registry.py', '"""Reads policy/proven-features.json."""\n'
                                                     "POLICY = 'policy/proven-features.json'\n")
        self.write('scripts/card_agent_docs_only.py', '"""Mentions proven-features.json only in prose."""\n')
        self.write('scripts/tests/test_registry.py', 'import card_agent_registry\n')
        self.write('scripts/tests/test_reader_docs.py', 'import card_agent_docs_only\n')
        self.write('scripts/tests/test_mentions.py', "PATH = 'proven-features.json'\n")
        self.write('scripts/tests/test_card_engine_reader.py', 'import card_agent_registry\n')
        base = self.commit('Registry and its readers')
        self.write('policy/proven-features.json', '{"features": [{"name": "snow landwalk"}]}\n')
        self.write('policy/required-tests.json', '{}\n')        # normalization's own output selects nothing
        self.commit('Change the registry')
        self.assertEqual(authority.affected_tests(self.root, base, 'HEAD'),
                         ['scripts/tests/test_mentions.py', 'scripts/tests/test_registry.py'])

    def test_before_the_gate_a_policy_change_selects_the_readers_of_both_lanes(self):
        """Batch a9a5978c registered a family; the engine-lane composition module failed 29 minutes into full."""
        self.write('policy/python-test-lanes.json', '{"workflow": ["test_card_agent_*.py"], '
                                                    '"engine": ["test_card_class_*.py"]}')
        self.write('policy/proven-features.json', '{"features": []}\n')
        self.write('policy/required-tests.json', '{}\n')
        self.write('scripts/card_agent_proven_features.py', "POLICY = 'policy/proven-features.json'\n")
        self.write('scripts/tests/registry_fixture.py', 'FAMILIES = {}\n')
        self.write('scripts/tests/test_card_agent_registry.py', 'import card_agent_proven_features\n')
        self.write('scripts/tests/test_card_class_composition.py', 'import card_agent_proven_features\n')
        self.write('scripts/tests/test_card_class_mutation.py', 'from scripts import card_agent_proven_features\n')
        self.write('scripts/tests/test_card_class_dotted.py', 'import scripts.card_agent_proven_features\n')
        self.write('scripts/tests/test_card_agent_inventory.py', "INVENTORY = 'policy/required-tests.json'\n")
        base = self.commit('Registry, inventory and their readers')
        self.write('policy/proven-features.json', '{"features": [{"name": "dies draw"}]}\n')
        self.commit('Register a family')
        registry = ['scripts/tests/test_card_agent_registry.py', 'scripts/tests/test_card_class_composition.py',
                    'scripts/tests/test_card_class_dotted.py', 'scripts/tests/test_card_class_mutation.py']
        self.assertEqual(authority.affected_tests(self.root, base, 'HEAD', before_gate=True), registry)
        self.assertEqual(authority.affected_tests(self.root, base, 'HEAD'), registry[:1])  # the gate runs the rest
        # A registry fixture states the registry for the tests that would read it, so it selects its readers too.
        self.git('reset', '-q', '--hard', base)
        self.write('scripts/tests/registry_fixture.py', 'FAMILIES = {"dies draw": "proven"}\n')
        self.commit('Change the fixture')
        self.assertEqual(authority.affected_tests(self.root, base, 'HEAD', before_gate=True), registry)
        # Normalization's own output is the batch's change before normalization, and nothing after it.
        self.git('reset', '-q', '--hard', base)
        self.write('policy/required-tests.json', '{"selected_tests": ["a::one"]}\n')
        self.commit('Accept a test')
        self.assertEqual(authority.affected_tests(self.root, base, 'HEAD', before_gate=True),
                         ['scripts/tests/test_card_agent_inventory.py'])
        self.assertEqual(authority.affected_tests(self.root, base, 'HEAD'), [])

    def test_a_failing_module_is_reported_with_its_output(self):
        self.write('scripts/tests/test_failing.py', 'import unittest\n\n\nclass T(unittest.TestCase):\n'
                                                   '    def test_x(self):\n        self.fail("pinned state")\n')
        log = self.root / 'changed.log'
        failures = authority.run_tests(self.root, ['scripts/tests/test_failing.py', 'scripts/tests/test_card_class_shapes.py'], log)
        self.assertEqual(len(failures), 1)
        self.assertIn('scripts/tests/test_failing.py failed', failures[0]['message'])
        self.assertIn('pinned state', failures[0]['message'])
        self.assertIn('==> scripts/tests/test_card_class_shapes.py (exit 0)', log.read_text())

    def test_the_tests_run_without_the_copy_on_write_worktree_shim_on_path(self):
        """The pipeline units put a `git` shim first on PATH that snapshots the warmed base for every
        `git worktree add`; a test's throwaway repository must get plain git (ralph, 2026-09-26)."""
        import os
        from unittest import mock
        import card_agent_process
        shim = self.root / 'shim'
        shim.mkdir()
        (shim / 'git').write_text('#!/bin/sh\n# cow-worktree shim  (marker line)\necho shim-git\n')
        (shim / 'git').chmod(0o755)
        plain = self.root / 'plain'
        plain.mkdir()
        (plain / 'git').write_text('#!/bin/sh\nexec /usr/bin/git "$@"\n')
        (plain / 'git').chmod(0o755)
        (self.root / 'no-git').mkdir()
        path = os.pathsep.join([str(shim), str(plain), str(self.root / 'no-git'), '/usr/bin'])
        stripped = card_agent_process.without_worktree_shims({'PATH': path, 'HOME': 'kept'})
        self.assertEqual(stripped, {'PATH': os.pathsep.join([str(plain), str(self.root / 'no-git'), '/usr/bin']),
                                    'HOME': 'kept'})
        self.write('scripts/tests/test_git_is_plain.py',
                   'import subprocess\nimport unittest\n\n\nclass Plain(unittest.TestCase):\n'
                   '    def test_git(self):\n'
                   '        out = subprocess.run(["git", "--version"], capture_output=True, text=True).stdout\n'
                   '        self.assertNotIn("shim-git", out)\n        self.assertIn("git version", out)\n')
        with mock.patch.dict(os.environ, {'PATH': f'{shim}{os.pathsep}{os.environ["PATH"]}'}):
            self.assertEqual(subprocess.run(['git', '--version'], capture_output=True, text=True).stdout.strip(),
                             'shim-git')
            failures = authority.run_tests(self.root, ['scripts/tests/test_git_is_plain.py'], self.root / 'plain.log')
        self.assertEqual(failures, [])


class PromptTests(unittest.TestCase):
    def test_the_prompt_gives_the_integrator_the_tooling_it_may_repair_and_what_to_report(self):
        text = (ROOT / 'scripts/card-agent-consolidation-prompt-v2.txt').read_text()
        for phrase in ('Fix the tooling and tests you run into yourself', '`tooling_changes`', 'removed_tests',
                       'PROTECTED in', 'registry_fixture.py', 'never loosen a check', 'pinned runtime'):
            with self.subTest(phrase=phrase):
                self.assertIn(phrase, text)
        self.assertNotIn('the pinned workflow scripts', text)

    def test_the_plan_names_the_gate(self):
        import card_agent_integrator_preflight as preflight
        value = preflight.repair_authority()
        self.assertEqual(value['gate'], list(sources.PROTECTED))
        self.assertIn('tooling_changes', value['report'])


if __name__ == '__main__':
    unittest.main()
