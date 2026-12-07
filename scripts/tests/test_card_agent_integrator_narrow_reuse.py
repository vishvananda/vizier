"""A narrow stage reuses its last pass only when nothing it reads has changed since."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_narrow_reuse as reuse


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@x', *arguments), cwd=root, check=True,
                          capture_output=True, text=True).stdout.strip()


class NarrowReuseTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'repo'
        self.evidence = Path(temporary.name) / 'evidence'
        self.evidence.mkdir()
        files = {'crates/engine/src/lib.rs': 'fn a() {}\n', 'fixtures/cards/a.json': '{}\n', 'design/notes.md': 'x\n',
                 'compliance/cases/a.mtg': 'x\n', 'web/index.html': 'x\n',
                 'scripts/run-rust-tests.py': 'import rust_test_lanes\n',
                 'scripts/rust_test_lanes.py': 'def f():\n    import card_agent_paths\n',
                 'scripts/card_agent_paths.py': 'ROOT = 1\n',
                 'scripts/prepare-compliance-corpus.py': 'import card_derived\n', 'scripts/card_derived.py': '\n',
                 'scripts/generate-deck-catalog.py': 'x = 1\n', 'scripts/check-card-sets.sh': 'exit 0\n',
                 'scripts/tests/test_x.py': '\n'}
        for path, text in files.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)
        git(self.root, 'init', '-q')
        self.commit()
        self.passes().passed('placeholder')   # an empty round record exists and is extended below
        passes = self.passes()
        for name in reuse.RULES:
            passes.passed(name)

    def commit(self, path=None, text='changed\n'):
        if path:
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', path or 'base')

    def passes(self, base='base', executor='tooling'):
        return reuse.Passes(self.evidence, self.root, base, executor)

    def reusable(self, **kwargs):
        passes = self.passes(**kwargs)
        return {name for name in reuse.RULES if passes.reusable(name)}

    def test_the_same_commit_reuses_every_stage_that_passed(self):
        self.assertEqual(self.reusable(), set(reuse.RULES))

    def test_a_tooling_fix_outside_the_rust_runners_imports_keeps_the_rust_chain_and_the_cases(self):
        self.commit('scripts/generate-deck-catalog.py')
        found = self.reusable()
        self.assertTrue(set(reuse.RUST_CHAIN) <= found)
        self.assertTrue({'case-parse', 'changed-cases', 'conformance', 'format', 'structure'} <= found)
        # The architecture check and the scratch-copy normalization run the tree's tooling, so they rerun.
        self.assertFalse({'card-sets', 'card-scale-architecture'} & found)

    def test_the_rust_runner_or_anything_it_imports_reruns_the_rust_chain(self):
        for path in ('scripts/run-rust-tests.py', 'scripts/card_agent_paths.py'):   # the second only lazily
            with self.subTest(path=path):
                self.commit(path, path + '\n')
                self.assertFalse(set(reuse.RUST_CHAIN) & self.reusable())

    def test_data_and_source_changes_rerun_what_reads_them(self):
        self.commit('fixtures/cards/a.json')
        found = self.reusable()
        self.assertFalse(set(reuse.RUST_CHAIN) & found)
        self.assertFalse({'case-parse', 'conformance', 'card-sets'} & found)
        self.assertTrue({'format', 'structure'} <= found)
        self.commit('design/notes.md')
        self.assertNotIn('structure', self.reusable())       # the structure crate's build script reads design/
        self.assertNotIn('clippy-all-features', self.reusable())

    def test_a_shell_script_under_scripts_is_always_an_input_of_stages_that_run_tooling(self):
        self.commit('scripts/check-card-sets.sh')
        found = self.reusable()
        self.assertFalse({'case-parse', 'workspace-tests', 'card-sets'} & found)

    def test_the_compile_only_stages_ignore_what_only_the_tests_open_at_runtime(self):
        """Normalization re-records the characterization baseline, the bench keys and the support records after
        narrow passed; clippy and the test build read none of them, the tests and the corpus view do."""
        def passed_here():
            passes = self.passes()
            for name in reuse.RULES:
                passes.passed(name)
        for path in ('policy/card-scale-behavior.json', 'fixtures/bench/board-keys.txt'):
            with self.subTest(path=path):
                passed_here()
                self.commit(path)
                found = self.reusable()
                self.assertTrue({'clippy-all-features', 'rust-test-build', 'conformance', 'case-parse'} <= found, found)
                self.assertFalse({'workspace-tests', 'test-selection'} & found)
        passed_here()
        self.commit('fixtures/card-support/A/cards/1.json')
        found = self.reusable()
        self.assertTrue({'clippy-all-features', 'rust-test-build'} <= found)
        self.assertNotIn('conformance', found)       # the corpus view reads the support records
        passed_here()
        self.commit('fixtures/cardpacks/sets/LEA-playtest.evidence')   # card-sets evidence is not compiled in
        self.assertTrue({'clippy-all-features', 'rust-test-build'} <= self.reusable())
        for path in ('fixtures/cardpacks/supported-playtest.vzc', 'fixtures/counters-v10.json', 'proto/a.proto',
                     'crates/engine/src/lib.rs'):
            with self.subTest(path=path):
                passed_here()
                self.commit(path)
                self.assertFalse({'clippy-all-features', 'rust-test-build'} & self.reusable())

    def test_gate_reuse_names_the_gate_stages_narrow_passes_stand_in_for(self):
        self.commit('policy/card-scale-behavior.json')
        head = git(self.root, 'rev-parse', 'HEAD~1')
        found = reuse.gate_reuse(self.evidence, self.root, 'base', 'tooling')
        self.assertEqual(found, {'clippy-all-features': head, 'workspace-test-build': head, 'conformance': head,
                                 'format': head, 'structure': head})
        self.assertIn('workspace-tests', reuse.GATE_STAGES)   # its pass here carries no execution evidence
        self.assertEqual(reuse.gate_reuse(self.evidence, self.root, 'other', 'tooling'), {})
        self.commit('crates/engine/src/lib.rs')     # every stage the gate may take reads the crates
        self.assertEqual(reuse.gate_reuse(self.evidence, self.root, 'base', 'tooling'), {})

    def test_a_test_pass_stands_in_for_the_gates_only_with_execution_evidence_that_still_matches(self):
        execution = {'selected_tests': ['a::one'], 'wall_seconds': 3.0,
                     'measurements': [{'name': 'rust-test:a::one', 'elapsed_seconds': 0.5}]}
        self.passes().passed('workspace-tests', execution=execution)
        head = git(self.root, 'rev-parse', 'HEAD')
        record = reuse.json.loads((self.evidence / reuse.RECORD).read_text())['passes']['workspace-tests']
        self.assertEqual(reuse.execution_evidence(self.evidence, record),
                         {'contract': reuse.EXECUTION_CONTRACT, 'commit': head, **execution})
        self.assertEqual(reuse.gate_reuse(self.evidence, self.root, 'base', 'tooling')['workspace-tests'], head)
        evidence = self.evidence / record['evidence']['path']
        evidence.write_text(evidence.read_text().replace('3.0', '1.0'))
        self.assertIsNone(reuse.execution_evidence(self.evidence, record))
        self.assertNotIn('workspace-tests', reuse.gate_reuse(self.evidence, self.root, 'base', 'tooling'))
        for broken in ({**execution, 'selected_tests': []}, {**execution, 'wall_seconds': -1},
                       {**execution, 'measurements': [{'name': 'x'}]}):
            with self.subTest(broken=broken):
                self.passes().passed('workspace-tests', execution=broken)
                record = reuse.json.loads((self.evidence / reuse.RECORD).read_text())['passes']['workspace-tests']
                self.assertIsNone(reuse.execution_evidence(self.evidence, record))

    def test_the_card_sets_check_on_the_normalized_tree_stands_in_for_the_gates_and_the_preview_never_does(self):
        self.commit('design/notes.md')      # neither card-sets rule reads design/
        head = git(self.root, 'rev-parse', 'HEAD~1')
        self.assertEqual(reuse.gate_reuse(self.evidence, self.root, 'base', 'tooling')['card-sets'], head)
        preview_only = self.evidence.parent / 'preview-only'
        preview_only.mkdir()
        reuse.Passes(preview_only, self.root, 'base', 'tooling').passed('card-sets')
        self.assertNotIn('card-sets', reuse.gate_reuse(preview_only, self.root, 'base', 'tooling'))
        self.commit('fixtures/card-support/DRK/x.json')   # the check reads the records normalization writes
        self.assertNotIn('card-sets', reuse.gate_reuse(self.evidence, self.root, 'base', 'tooling'))

    def test_a_python_test_change_reruns_nothing_that_ignores_it(self):
        self.commit('scripts/tests/test_x.py')
        self.assertEqual(self.reusable(), set(reuse.RULES))

    def test_another_target_or_executor_reuses_nothing(self):
        self.assertEqual(self.reusable(base='other'), set())
        self.assertEqual(self.reusable(executor='new-tooling'), set())

    def test_the_analysis_lane_is_reused_on_its_own_and_not_needed_for_the_chain(self):
        record = reuse.json.loads((self.evidence / reuse.RECORD).read_text())
        record['passes'].pop('required-analysis-tests')
        (self.evidence / reuse.RECORD).write_text(reuse.json.dumps(record))
        passes = self.passes()
        self.assertTrue(passes.take(*reuse.RUST_CHAIN))
        self.assertIsNone(passes.reusable('required-analysis-tests'))
        self.commit('scripts/generate-deck-catalog.py')
        self.assertTrue(self.passes().take(*reuse.RUST_CHAIN))

    def test_a_chain_is_taken_whole_and_only_passes_are_kept(self):
        passes = self.passes()
        self.assertTrue(passes.take(*reuse.RUST_CHAIN))
        self.assertEqual(set(passes.reused), set(reuse.RUST_CHAIN))
        record = reuse.json.loads((self.evidence / reuse.RECORD).read_text())
        record['passes'].pop('workspace-tests')
        (self.evidence / reuse.RECORD).write_text(reuse.json.dumps(record))
        passes = self.passes()
        self.assertFalse(passes.take(*reuse.RUST_CHAIN))
        self.assertEqual(passes.reused, {})


if __name__ == '__main__':
    unittest.main()


class ImportedAtTests(unittest.TestCase):
    def test_imported_at_matches_the_working_tree_and_reads_in_one_process(self) -> None:
        """Publication's walk over a commit must agree with the gate's walk over the checkout, cheaply."""
        import subprocess, time
        import card_agent_integrator_narrow_reuse as narrow_reuse
        root = narrow_reuse.ROOT if hasattr(narrow_reuse, 'ROOT') else Path(__file__).resolve().parents[2]
        if subprocess.run(('git', '-C', str(root), 'status', '--porcelain', '--', 'scripts'),
                          capture_output=True, text=True).stdout.strip():
            self.skipTest('scripts/ has uncommitted changes; the commit and the checkout would differ')
        head = subprocess.run(('git', '-C', str(root), 'rev-parse', 'HEAD'), capture_output=True, text=True).stdout.strip()
        for rule in (narrow_reuse.COMPILE, narrow_reuse.CASES, narrow_reuse.RULES['format']):
            started = time.monotonic()
            at_commit = narrow_reuse.imported_at(root, head, rule.entries)
            elapsed = time.monotonic() - started
            self.assertEqual(at_commit, narrow_reuse.imported(root, rule.entries), rule.entries)
            self.assertLess(elapsed, 20, f'{rule.entries}: {elapsed:.1f}s')
