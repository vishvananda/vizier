"""The full preflight waits for the narrow checks to pass on the same Rust sources."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_preflight as preflight

RUNNER = '''#!/usr/bin/env python3
import json
import sys
from pathlib import Path
Path(__file__).with_name('calls.txt').open('a').write(' '.join(sys.argv[1:]) + '\\n')
if '--compile-only' in sys.argv:
    sys.exit(0)
if '--list-selection' in sys.argv:
    print(json.dumps({'primary': ['a::one'], 'analysis': ['b::three']}))
    sys.exit(0)
failing = Path(__file__).resolve().parents[1].joinpath('crates/failing.txt').read_text().split()
if 'analysis' in sys.argv:            # the required analysis lane, which narrow runs once it is otherwise passing
    sys.exit(0)
assert '--keep-going' in sys.argv
for name in ('a::one', 'a::two', 'b::three', *[n for n in failing if n not in ('a::one', 'a::two', 'b::three')]):
    print(f'test {name} ... ' + ('FAILED (0.010s)' if name in failing else 'ok (0.010s)'))
    if name in failing:
        print('thread panicked at ' + name)
        if 'specialized_paths_preserve_production_hashes' in name:   # the shard prints what it computed
            print('assertion `left == right` failed: current characterization:')
            print(Path(__file__).resolve().parents[1].joinpath('crates/characterization.json').read_text().rstrip())
            print('  left: [CaseHash { .. }]')
            print(' right: [CaseHash { .. }]')
sys.exit(1 if failing else 0)
'''
SHARD = 'vizier_compliance::characterization_tests::specialized_paths_preserve_production_hashes_01'
BENCH = 'vizier_magic::state::hash_key::tests::the_bench_boards_keys_are_what_they_were'


def characterization(trace, event):
    return [{'cluster': 'c', 'card': 'Balance', 'case': 'compliance/cases/sets/2ED/balance.mtg',
             'command_trace_hash': trace, 'event_chain_hash': event}]


class NarrowTestsLock(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'worktree'
        self.evidence = Path(temporary.name) / 'preflight'
        (self.root / 'scripts').mkdir(parents=True)
        (self.root / 'crates').mkdir()
        (self.root / 'scripts/run-rust-tests.py').write_text(RUNNER)
        self.write_policy(['a::one'], ['b::three'])
        (self.root / '.gitignore').write_text('scripts/calls.txt\n__pycache__/\n')
        for name in ('Cargo.toml', 'Cargo.lock'):
            (self.root / name).write_text('')
        (self.root / 'policy/card-scale-behavior.json').write_text(json.dumps(
            {'schema': 1, 'hash_domains': {}, 'cases': characterization('trace', 'event')}, indent=2) + '\n')
        (self.root / 'crates/characterization.json').write_text(json.dumps(characterization('trace', 'event'), indent=2))
        self.git('init', '-q')
        self.commit('a::two b::three')
        self.base = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=self.root, text=True).strip()
        # The case runs are another module's (test_card_agent_integrator_conformance); here they record their turn.
        self.conformance, self.case_findings = [], []
        self.enterContext(mock.patch.object(preflight.conformance, 'check_changed',
                                            side_effect=lambda *a, **k: self.cases('changed')))
        self.enterContext(mock.patch.object(preflight.conformance, 'check_all',
                                            side_effect=lambda *a, **k: self.cases('all')))

    def cases(self, stage):
        self.conformance.append(stage)
        return list(self.case_findings), {'lane': 'release', 'cases': 0, 'log': str(self.evidence / f'{stage}.log')}

    def write_policy(self, primary, analysis):
        """The accepted selection the candidate tree carries, which narrow compares against what it would run."""
        (self.root / 'policy').mkdir(exist_ok=True)
        selected = sorted([*primary, *analysis])
        (self.root / 'policy/required-tests.json').write_text(json.dumps({
            'canonical_stage': 'workspace-tests', 'selected_test_count': len(selected),
            'selected_tests_sha256': hashlib.sha256(('\n'.join(selected) + '\n').encode()).hexdigest(),
            'required': [], 'selected_tests': selected}))
        (self.root / 'policy/required-analysis-tests.json').write_text(json.dumps({
            'schema': 1, 'tests': [{'name': name, 'reason': 'fixture'} for name in analysis]}))

    def git(self, *arguments):
        subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments),
                       cwd=self.root, check=True, capture_output=True)

    def commit(self, failing, **files):
        (self.root / 'crates/failing.txt').write_text(failing)
        for name, text in files.items():
            (self.root / name).write_text(text)
        self.git('add', '-A')
        self.git('commit', '-qm', 'change')

    def run_narrow(self):
        """The gate's cheap stages are stubbed: `lint` fails while crates/lint.txt exists."""
        stages = (('lint', ('sh', '-c', 'test ! -e crates/lint.txt || { echo lint finding; exit 1; }')),)
        with mock.patch.object(preflight, 'NARROW_STAGES', stages):
            return preflight.narrow(self.root, self.evidence)

    def test_every_failure_is_named_and_full_waits_for_a_pass_on_the_same_rust_sources(self):
        refused = preflight.require_narrow_passed(self.root, self.evidence)
        self.assertIn('run it first', refused['failures'][0]['message'])
        self.commit('a::two b::three', **{'crates/lint.txt': ''})
        # A fast-tier finding ends the run before the long stages (batch 66954988, 2026-10-04: six hour-long passes).
        result = self.run_narrow()
        self.assertEqual((result['status'], result['tier'], [(f['check'], f['message'].strip()) for f in result['failures']],
                          result['failed_tests']), ('failed', 'fast', [('lint', 'lint finding')], 0))
        self.assertIn('workspace-tests', result['skipped'])
        self.assertIn('long stages were skipped', result['next_action'])
        self.assertIsNotNone(preflight.require_narrow_passed(self.root, self.evidence))
        (self.root / 'crates/lint.txt').unlink()
        self.commit('a::two b::three')
        result = self.run_narrow()  # with the fast tier clean, every long-stage failure is named at once
        self.assertEqual(([(f['check'], f['message'].strip()) for f in result['failures']], result['failed_tests']),
                         ([('workspace-tests', 'a::two'), ('workspace-tests', 'b::three')], 2))
        self.assertNotIn('tier', result)
        self.commit('')
        self.assertEqual(self.run_narrow()['status'], 'passed')
        self.assertIsNone(preflight.require_narrow_passed(self.root, self.evidence))
        # Normalization commits regenerated fixtures; that is not a reason to run the tests again.
        self.commit('', **{'fixtures.json': '{}'})
        self.assertIsNone(preflight.require_narrow_passed(self.root, self.evidence))
        self.commit('', **{'crates/lib.rs': 'fn main() {}'})
        self.assertIn('last passed before', preflight.require_narrow_passed(self.root, self.evidence)['failures'][0]['message'])

    def test_a_clean_test_pass_carries_the_selection_and_times_the_gate_would_record(self):
        """Batch 8c81724f's gate (2026-10-27) ran the primary tests for 1,331 s at the commit narrow had passed."""
        runner = self.root / 'scripts/run-rust-tests.py'
        runner.write_text(RUNNER.replace(
            "    print(f'test {name} ... '",
            "    print('VIZIER_TEST ' + name)\n"
            "    import os\n"
            "    if os.environ.get('VIZIER_TIMING_FILE'):\n"
            "        Path(os.environ['VIZIER_TIMING_FILE']).open('a').write(json.dumps("
            "{'name': 'rust-test:' + name, 'elapsed_seconds': 0.01, 'limit_seconds': 30}) + '\\n')\n"
            "    print(f'test {name} ... '"))
        self.commit('')
        self.assertEqual(self.run_narrow()['status'], 'passed')
        import card_agent_integrator_narrow_reuse as narrow_reuse
        record = json.loads((self.evidence / narrow_reuse.RECORD).read_text())['passes']['workspace-tests']
        execution = narrow_reuse.execution_evidence(self.evidence, record)
        self.assertEqual(execution['selected_tests'], ['a::one', 'a::two', 'b::three'])
        self.assertEqual([item['name'] for item in execution['measurements']],
                         ['rust-test:a::one', 'rust-test:a::two', 'rust-test:b::three'])
        self.assertGreaterEqual(execution['wall_seconds'], 0)
        self.assertIn('workspace-tests', narrow_reuse.gate_reuse(self.evidence, self.root, None, preflight.executor_identity()))

    def test_lint_checks_committed_head_with_narrows_fast_tier_and_shares_its_passes(self):
        """Batch 8c81724f (2026-10-27) spent three narrow runs, 19:28 to 20:56, on clippy findings its repairs made."""
        import card_agent_integrator_narrow_reuse as narrow_reuse
        self.commit('a::two', **{'crates/lint.txt': ''})
        stages = (('format', ('sh', '-c', 'echo format ok')),
                  ('clippy-all-features', ('sh', '-c', 'test ! -e crates/lint.txt || { echo "error: missing semicolon"; exit 1; }'),
                   'target/verify-checks'))
        with mock.patch.object(preflight, 'narrow_stages', return_value=stages):
            result = preflight.lint(self.root, self.evidence, base='target')
            self.assertEqual((result['status'], [f['check'] for f in result['failures']]),
                             ('failed', ['clippy-all-features']))
            self.assertIn('rerun --checks lint', result['next_action'])
            self.assertFalse((self.evidence / preflight.NARROW_RECORD).exists())   # never a narrow result
            (self.root / 'crates/lint.txt').unlink()
            self.assertEqual(preflight.lint(self.root, self.evidence, base='target')['failures'][0]['message'],
                             'commit the worktree first; this check binds committed sources')
            self.commit('a::two')
            result = preflight.lint(self.root, self.evidence, base='target')
            self.assertEqual(result['status'], 'passed')
            self.assertIn('--checks narrow', result['next_action'])
            # The passes are narrow's: a second lint (or narrow on the same target) takes them instead of running.
            again = preflight.lint(self.root, self.evidence, base='target')
            self.assertEqual(set(again['reused']), {'format', 'clippy-all-features'})
        passes = narrow_reuse.Passes(self.evidence, self.root, 'target', preflight.executor_identity())
        self.assertTrue(passes.reusable('clippy-all-features'))
        self.assertFalse(narrow_reuse.Passes(self.evidence, self.root, 'other', preflight.executor_identity())
                         .reusable('format'))
        self.assertTrue((self.evidence / 'lint-clippy-all-features.log').exists())

    def test_a_stage_that_names_a_target_builds_there_and_the_others_keep_the_default(self):
        """The gate lints in target/verify-checks; narrow's lint builds there too so the gate's is incremental."""
        import os
        self.commit('')
        stages = (('probe', ('sh', '-c', 'echo "${CARGO_TARGET_DIR-unset}"')),
                  ('lint', ('sh', '-c', 'echo "${CARGO_TARGET_DIR-unset}"'), 'target/verify-checks'),
                  ('after', ('sh', '-c', 'echo "${CARGO_TARGET_DIR-unset}"')))
        with mock.patch.object(preflight, 'NARROW_STAGES', stages), mock.patch.dict(os.environ):
            os.environ.pop('CARGO_TARGET_DIR', None)
            self.assertEqual(preflight.narrow(self.root, self.evidence)['status'], 'passed')
        self.assertEqual((self.evidence / 'narrow-probe.log').read_text().strip(), 'unset')
        self.assertEqual((self.evidence / 'narrow-lint.log').read_text().strip(), str(self.root / 'target/verify-checks'))
        self.assertEqual((self.evidence / 'narrow-after.log').read_text().strip(), 'unset')
        self.assertEqual(preflight.NARROW_STAGES[-1][2], 'target/verify-checks')

    def test_the_fast_tier_checks_the_dependency_policy_before_clippy(self):
        """A kernel crate depending on a game crate compiles and lints clean; only the policy check refuses it."""
        names = [name for name, *_ in preflight.NARROW_STAGES]
        self.assertEqual(names.index('dependency-policy'), names.index('structure') + 1)
        self.assertLess(names.index('dependency-policy'), names.index('clippy-all-features'))
        command = dict((name, command) for name, command, *_ in preflight.NARROW_STAGES)['dependency-policy']
        self.assertEqual(command, ('python3', 'scripts/check-dependencies.py'))

    def test_a_test_the_inventory_never_accepted_fails_narrow_not_the_full_gate(self):
        """Eleven of seventeen long full-preflight failures through 2026-09-21 were this, found 20 minutes in."""
        self.commit('')
        self.assertEqual(self.run_narrow()['status'], 'passed')
        self.write_policy([], ['b::three'])        # the candidate added a::one without accepting it
        self.commit('')
        result = self.run_narrow()
        self.assertEqual(result['status'], 'failed')
        messages = [f['message'] for f in result['failures'] if f['check'] == 'test-selection']
        self.assertTrue(messages, result['failures'])
        self.assertTrue(any('accept-rust-test-selection.py' in message for message in messages), messages)
        self.assertTrue(any('fingerprint changed' in message or 'unaccepted test' in message
                            for message in messages), messages)
        # The analysis lane and conformance only run once the cheap stages agree, so a failing narrow stays cheap.
        calls = (self.root / 'scripts/calls.txt').read_text()
        self.assertIn('--list-selection', calls)

    def test_a_normalization_preview_that_cannot_run_is_recorded_and_does_not_fail_narrow(self):
        """Batch fbcca4fd (2026-09-28) met a preview that could not run in the integrator's sandbox as a finding."""
        self.commit('')
        request = {'target': self.base, 'manifest': {'target': self.base, 'packets': []}}
        log = self.evidence / 'case.log'
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                mock.patch.object(preflight, 'authority_findings', return_value=([], None)), \
                mock.patch.object(preflight, 'characterization_baseline', return_value=None), \
                mock.patch.object(preflight, 'parse_cases', return_value=([], {'log': str(log)})), \
                mock.patch.object(preflight.conformance, 'check_changed', return_value=([], {'log': str(log)})), \
                mock.patch.object(preflight.conformance, 'check_all', return_value=([], {'log': str(log)})), \
                mock.patch.object(preflight.card_sets, 'preview', side_effect=KeyError('job_id')):
            result = preflight.narrow(self.root, self.evidence, request=request)
        self.assertNotIn('card-sets', {f['check'] for f in result['failures']}, result['failures'])
        self.assertEqual(result['card_sets']['status'], 'unavailable')
        self.assertIn('KeyError', result['card_sets']['reason'])

    def deferred_narrow(self, parsed_on_head, preview):
        self.commit('')
        request = {'target': self.base, 'manifest': {'target': self.base, 'packets': []}}
        log = self.evidence / 'case.log'
        parses = iter([(parsed_on_head, {'log': str(log)}), ([], {'log': str(log)})])
        changed = mock.Mock(return_value=([], {'log': str(log)}))
        self.corpus = mock.Mock(return_value=([], {'log': str(log)}))
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                mock.patch.object(preflight, 'authority_findings', return_value=([], None)), \
                mock.patch.object(preflight, 'characterization_baseline', return_value=None), \
                mock.patch.object(preflight, 'parse_cases', side_effect=lambda *a, **k: next(parses)), \
                mock.patch.object(preflight.conformance, 'check_changed', changed), \
                mock.patch.object(preflight.conformance, 'check_all', self.corpus), \
                mock.patch.object(preflight.card_sets, 'applies', return_value=True), \
                mock.patch.object(preflight.card_sets, 'preview', side_effect=preview):
            return preflight.narrow(self.root, self.evidence, request=request), changed

    def test_a_card_only_normalization_compiles_in_is_parsed_on_the_normalized_copy(self):
        """Batch d4851496 (2026-09-28): five set cases named cards the refreshed candidates add."""
        unknown = [{'check': 'case-parse', 'path': 'compliance/cases/sets/XLN/atzocan-archer.mtg',
                    'message': 'compliance/cases/sets/XLN/atzocan-archer.mtg:3:1: unknown canonical card name '
                               '"Atzocan Archer"'}]

        def preview(root, base, output_parent, *, after, **kwargs):
            after(Path('/scratch'), {'VIZIER_CARD_AGENT_EXECUTOR': '1'})
            return [], {'status': 'passed'}
        result, changed = self.deferred_narrow(unknown, preview)
        self.assertNotIn('case-parse', {f['check'] for f in result['failures']}, result['failures'])
        self.assertEqual(changed.call_args.args[0], Path('/scratch'))   # the cases also run on the normalized copy
        # And the corpus: batch ae266d4d (2026-09-29) failed narrow's corpus on HEAD with the same unknown names.
        self.assertEqual([call.args[0] for call in self.corpus.call_args_list], [Path('/scratch')])
        self.assertEqual(result['conformance']['tree'], 'normalized copy')

    def test_held_back_names_wait_behind_a_normalization_that_failed(self):
        unknown = [{'check': 'case-parse', 'message': 'x.mtg:3:1: unknown canonical card name "Atzocan Archer"'}]

        def failed(root, base, output_parent, *, after, **kwargs):
            return [{'check': 'publication-preparation', 'message': 'normalization-0 failed'}], {'status': 'failed'}
        result, changed = self.deferred_narrow(unknown, failed)
        self.assertEqual([f['check'] for f in result['failures']], ['publication-preparation'])
        self.assertEqual(result['case_parse']['status'], 'deferred-unjudged')
        changed.assert_not_called()

    def test_a_case_the_grammar_refuses_is_not_held_back(self):
        refused = [{'check': 'case-parse', 'message': 'a.mtg:1:1: expected a canonical card name or @ definition'}]
        result, changed = self.deferred_narrow(refused, lambda *a, after, **k: ([], {'status': 'passed'}))
        self.assertIn('case-parse', {f['check'] for f in result['failures']})
        changed.assert_not_called()

    def test_a_rust_stage_finding_names_every_error_and_no_build_progress(self):
        """Batch ae266d4d (2026-09-29): cargo stopped at vizier-content-magic-compiler's lint, and vizier-magic's two waited a
        whole narrow; the finding's tail was mostly Checking lines."""
        clippy = dict((name, command) for name, command, *_ in preflight.NARROW_STAGES)['clippy-all-features']
        self.assertIn('--keep-going', clippy[:clippy.index('--')])
        output = ('    Checking vizier-collection v0.1.0\n'
                  'error: this function has too many lines (211/200)\n   --> crates/vizier-magic/src/game/actions.rs:542:5\n'
                  '    |\n542 | /     pub(super) fn finish_cast_with_sources(\n\n'
                  '   Compiling wasmtime v48.0.1\n'
                  'error: this function has too many lines (219/200)\n   --> crates/vizier-magic/src/game/mode.rs:141:5\n\n'
                  'error: could not compile `vizier-magic` (lib) due to 2 previous errors\n')
        shown = preflight.diagnostics(output)
        self.assertTrue(shown.startswith('2 error(s):'), shown)
        self.assertIn('actions.rs:542:5', shown)
        self.assertIn('mode.rs:141:5', shown)
        self.assertNotIn('Checking', shown)
        self.assertNotIn('Compiling', shown)
        self.assertNotIn('could not compile', shown)
        self.assertEqual(preflight.diagnostics('no diagnostics here\n'), 'no diagnostics here\n')   # the tail, as before

    def test_the_card_sets_preview_runs_beside_the_rust_stages_and_its_findings_still_count(self):
        """Batch ae266d4d (2026-09-29): the preview took about 14 of each narrow's 32 minutes, before any Rust stage."""
        self.commit('')
        request = {'target': self.base, 'manifest': {'target': self.base, 'packets': []}}
        log = self.evidence / 'case.log'
        marker = self.root / 'crates/lint-ran.txt'

        def preview(*args, **kwargs):
            import time
            deadline = time.monotonic() + 20
            while not marker.exists():   # the lint stage writes it; a preview run before the stages never sees it
                if time.monotonic() > deadline:
                    return [{'check': 'card-sets', 'message': 'the preview ran before the Rust stages'}], {'status': 'failed'}
                time.sleep(0.05)
            return [{'check': 'card-sets', 'message': 'C13 support record is stale'}], {'status': 'failed'}
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('sh', '-c', f'touch {marker}')),)), \
                mock.patch.object(preflight, 'authority_findings', return_value=([], None)), \
                mock.patch.object(preflight, 'characterization_baseline', return_value=None), \
                mock.patch.object(preflight, 'parse_cases', return_value=([], {'log': str(log)})), \
                mock.patch.object(preflight.conformance, 'check_changed', return_value=([], {'log': str(log)})), \
                mock.patch.object(preflight.conformance, 'check_all', return_value=([], {'log': str(log)})) as corpus, \
                mock.patch.object(preflight.card_sets, 'preview', side_effect=preview):
            result = preflight.narrow(self.root, self.evidence, request=request)
        self.assertIn({'check': 'card-sets', 'message': 'C13 support record is stale'}, result['failures'])
        corpus.assert_not_called()   # a preview finding still keeps narrow from paying for the corpus

    def normalizing_request(self):
        return {'target': self.base, 'manifest': {'target': self.base, 'packets': []}, 'manifest_digest': 'd' * 64}

    def head(self):
        return subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=self.root, text=True).strip()

    def fake_normalization(self, *, after=None, fail_stage=None):
        """Full's normalization as a stub: one regenerated catalog, committed as the executor commits it."""
        def normalize(receipt, root, directory, *, reuse=None):
            if after is not None:
                self.assertTrue(after.exists(), 'normalization ran before the lint tier')
            if fail_stage is not None:
                (Path(directory) / f'normalization-{fail_stage}.log').write_text('runtime definition 891 does not match\n')
                raise subprocess.CalledProcessError(1, ['normalize'])
            catalog = root / 'fixtures/cards/sets/XLN/candidates.jsonl'
            catalog.parent.mkdir(parents=True, exist_ok=True)
            catalog.write_text('{"name": "Atzocan Archer"}\n')
            subprocess.run(('git', 'add', '-A'), cwd=root, check=True)
            subprocess.run(('git', '-c', 'user.name=Vizier Card Agent', '-c', 'user.email=card-agent@vizier.invalid',
                            'commit', '-qm', 'Normalize optimistic consolidation artifacts'), cwd=root, check=True)
            head = self.head()
            receipt.update(proposal_commit=receipt['commit'], normalization=[{'commit': head}] * 3, commit=head,
                           tree=subprocess.check_output(('git', 'rev-parse', 'HEAD^{tree}'), cwd=root, text=True).strip())
        return normalize

    def card_sets_script(self, refusal=''):
        script = self.root / 'scripts/check-card-sets.sh'
        script.write_text('#!/bin/sh\necho card-sets >> "$(dirname "$0")/calls.txt"\n'
                          + (f'echo "{refusal}"; exit 1\n' if refusal else 'exit 0\n'))
        script.chmod(0o755)

    def run_normalizing_narrow(self, live=None, **patches):
        marker = self.root / 'crates/lint-ran.txt'
        log = self.evidence / 'case.log'
        stack = mock.patch.multiple(
            preflight, NARROW_STAGES=(('lint', ('sh', '-c', f'touch {marker}')),), admit_build=mock.DEFAULT,
            authority_findings=mock.DEFAULT, parse_cases=mock.DEFAULT)
        with stack as patched, mock.patch('card_agent_snapshots.materialize'), \
                mock.patch.object(preflight.card_sets, 'preview', side_effect=AssertionError('the scratch preview ran')), \
                mock.patch.object(preflight.execution, 'normalize_publication',
                                  side_effect=patches.pop('normalize', self.fake_normalization(after=marker))):
            patched['authority_findings'].return_value = ([], None)
            patched['parse_cases'].return_value = ([], {'log': str(log)})
            return preflight.narrow(self.root, self.evidence, request=self.normalizing_request(),
                                    live={'vocabulary': None} if live is None else live, **patches)

    def test_narrow_normalizes_the_tree_after_the_lint_tier_and_every_later_stage_runs_on_it(self):
        """Batch 02fb90ddb8 (2026-10-16): the gate reran clippy, the test build, the corpus and card-sets (793 s)
        because normalization had rewritten 51 paths they read after narrow passed on the un-normalized tree."""
        self.card_sets_script()
        self.commit('')
        before = self.head()
        result = self.run_normalizing_narrow()
        self.assertEqual(result['status'], 'passed', result.get('failures'))
        self.assertTrue(result['normalized'])
        self.assertEqual(result['normalization']['status'], 'passed')
        head = self.head()
        self.assertNotEqual(head, before)
        self.assertEqual(result['normalization']['proposal_commit'], before)
        # The lint tier passed on the tree the model committed; the compile tier, the tests and the gate's card-sets
        # check passed on the normalized tree, so the gate may take them.
        passes = json.loads((self.evidence / 'narrow-reuse.json').read_text())['passes']
        self.assertEqual(passes['lint']['commit'], before)
        self.assertEqual({passes[name]['commit'] for name in ('rust-test-build', 'workspace-tests', 'card-sets-gate')}, {head})
        self.assertEqual(result['card_sets'], {'status': 'passed', 'tree': 'normalized',
                                               'log': str(self.evidence.resolve() / 'narrow-card-sets.log')})
        self.assertIn('card-sets', (self.root / 'scripts/calls.txt').read_text())
        import card_agent_integrator_narrow_reuse as narrow_reuse
        taken = narrow_reuse.gate_reuse(self.evidence, self.root, self.base, preflight.executor_identity())
        self.assertEqual({taken['card-sets'], taken['workspace-test-build']}, {head})
        self.assertEqual(json.loads((self.evidence / preflight.NARROW_RECORD).read_text())['commit'], head)

    def test_a_refused_support_record_on_the_normalized_tree_is_the_gates_finding_with_its_repair(self):
        self.card_sets_script('C13 support record is stale: Grazing Gladehart')
        self.commit('')
        result = self.run_normalizing_narrow()
        found = [f for f in result['failures'] if f['check'] == 'card-sets']
        self.assertEqual(len(found), 1, result['failures'])
        self.assertIn('scripts/update-card-set.sh C13', found[0]['message'])
        self.assertEqual(result['card_sets']['refusals'], ['C13 support record is stale: Grazing Gladehart'])
        self.assertNotIn('card-sets-gate', json.loads((self.evidence / 'narrow-reuse.json').read_text())['passes'])

    def test_a_normalization_failure_is_the_stages_finding_and_the_long_stages_wait(self):
        self.card_sets_script()
        self.commit('')
        result = self.run_normalizing_narrow(normalize=self.fake_normalization(fail_stage=0))
        self.assertEqual(result['status'], 'failed')
        self.assertEqual((result['normalization']['status'], result['normalization']['stage']), ('failed', 0))
        self.assertEqual([f['check'] for f in result['failures']], ['publication-preparation'])
        self.assertIn('runtime definition 891', result['failures'][0]['message'])
        self.assertEqual(result['tier'], 'fast')
        self.assertIn('workspace-tests', result['skipped'])
        self.assertFalse(result['normalized'])

    def test_a_normalization_failure_is_named_by_its_stage_on_the_fallback_path_too(self):
        """A tree whose tooling differs from the runtime runs the bench board refresh after publication, so the
        test inventory is the third stage and the characterization refresh the fourth (2026-10-19). Named by
        position, the inventory's failure read as the characterization refresh's and the refresh's as neither."""
        self.card_sets_script()
        (self.root / 'fixtures/bench').mkdir(parents=True)
        self.commit('', **{'scripts/bench_board_keys.py': '', 'fixtures/bench/board-keys.txt': ''})
        for stage, check in ((0, 'publication-preparation'), (1, 'normalization'), (2, 'normalization'),
                             (3, 'characterization-refresh')):
            with self.subTest(stage=stage):
                result = self.run_normalizing_narrow(normalize=self.fake_normalization(fail_stage=stage))
                (self.root / 'crates/lint-ran.txt').unlink()   # the stub lint tier's marker, for the next run
                self.assertEqual((result['normalization']['status'], result['normalization']['stage']),
                                 ('failed', stage))
                self.assertEqual([f['check'] for f in result['failures']], [check])

    def test_the_lint_tier_runs_first_and_a_finding_there_skips_normalization(self):
        self.card_sets_script()
        self.commit('', **{'crates/lint.txt': ''})
        with mock.patch.object(preflight, 'NARROW_STAGES',
                               (('lint', ('sh', '-c', 'test ! -e crates/lint.txt || { echo lint finding; exit 1; }')),)), \
                mock.patch.object(preflight, 'authority_findings', return_value=([], None)), \
                mock.patch.object(preflight.execution, 'normalize_publication',
                                  side_effect=AssertionError('normalized a tree the lint tier refused')):
            result = preflight.narrow(self.root, self.evidence, request=self.normalizing_request(), live={'vocabulary': None})
        self.assertEqual(result['normalization'], {'status': 'skipped', 'reason': 'the lint tier found something first'})
        self.assertEqual([f['check'] for f in result['failures']], ['lint'])

    def test_narrows_own_baseline_is_restored_before_it_normalizes_again_but_a_hand_edit_is_named(self):
        """A crate fix after narrow normalized leaves a baseline the refresh would refuse as unproven: the executor
        restores the target's, which it re-records; a baseline the model wrote keeps the staleness finding."""
        self.card_sets_script()
        self.commit('')
        (self.root / 'policy/card-scale-behavior.json').write_text(json.dumps(
            {'schema': 1, 'hash_domains': {}, 'cases': characterization('trace', 'moved')}, indent=2) + '\n')
        subprocess.run(('git', 'add', '-A'), cwd=self.root, check=True)
        subprocess.run(('git', '-c', 'user.name=Vizier Card Agent', '-c', 'user.email=card-agent@vizier.invalid',
                        'commit', '-qm', 'Normalize optimistic consolidation artifacts'), cwd=self.root, check=True)
        self.commit('', **{'crates/lib.rs': 'fn fixed() {}\n'})    # a characterization input changed since
        self.assertIsNotNone(preflight.characterization_baseline(self.root, self.base))
        result = self.run_normalizing_narrow()
        self.assertEqual(result['status'], 'passed', result.get('failures'))
        self.assertTrue(result['baseline_restored'])
        target = subprocess.check_output(('git', 'show', f'{self.base}:policy/card-scale-behavior.json'), cwd=self.root)
        self.assertEqual(subprocess.check_output(('git', 'show', 'HEAD:policy/card-scale-behavior.json'), cwd=self.root), target)
        # A hand edit after that is the model's, so narrow names the restore and does not normalize.
        (self.root / 'policy/card-scale-behavior.json').write_text(json.dumps(
            {'schema': 1, 'hash_domains': {}, 'cases': characterization('trace', 'by-hand')}, indent=2) + '\n')
        self.commit('')
        result = self.run_normalizing_narrow()
        self.assertEqual([f['check'] for f in result['failures']], ['characterization-baseline'])
        self.assertNotIn('baseline_restored', result)
        self.assertEqual(result['normalization']['status'], 'skipped')

    def test_without_a_frozen_manifest_or_with_a_vocabulary_refresh_narrow_keeps_the_scratch_preview(self):
        self.commit('')
        log = self.evidence / 'case.log'
        for index, (request, live) in enumerate((
                (self.normalizing_request(), {'vocabulary': {'record': 'r'}}),
                ({'target': self.base, 'manifest': {'target': self.base, 'packets': []}}, {'vocabulary': None}))):
            evidence = self.evidence.parent / f'preflight-{index}'   # each run's own round record
            with self.subTest(live=live), \
                    mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                    mock.patch.object(preflight, 'authority_findings', return_value=([], None)), \
                    mock.patch.object(preflight, 'parse_cases', return_value=([], {'log': str(log)})), \
                    mock.patch.object(preflight.card_sets, 'applies', return_value=True), \
                    mock.patch.object(preflight.card_sets, 'preview', return_value=([], {'status': 'passed'})) as preview, \
                    mock.patch.object(preflight.execution, 'normalize_publication',
                                      side_effect=AssertionError('normalized without the frozen manifest and live authority')):
                result = preflight.narrow(self.root, evidence, request=request, live=live)
            preview.assert_called_once()
            self.assertFalse(result['normalized'])
            self.assertNotIn('normalization', result)

    def test_the_selection_delta_names_every_change_and_the_declared_tests_the_build_lacks(self):
        """The gate names the first added and first removed test; the packet union refuses a declared test later."""
        self.write_policy(['a::one', 'a::two'], ['b::three'])      # a::two is accepted and no longer built
        self.commit('')
        request = {'target': self.base, 'manifest': {'target': self.base, 'packets': [
            {'job': {'evidence': {'runtime_tests': ['vizier-magic::game::tests::missing_one', 'a::one']}}}]}}
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                mock.patch.object(preflight, 'authority_findings', return_value=([], None)):
            result = preflight.narrow(self.root, self.evidence, request=request)
        messages = [f['message'] for f in result['failures'] if f['check'] == 'test-selection']
        self.assertTrue(any('0 added, 1 removed (a::two)' in m and 'test-loss rule' in m and preflight.ACCEPT_COMMAND in m
                            for m in messages), messages)
        # The declared filter's package name becomes the built binary's selection name (card_agent_rust_test.parse).
        self.assertTrue(any(m.startswith('vizier_magic::game::tests::missing_one is declared by a frozen job') for m in messages), messages)
        self.assertEqual((result['test_selection']['removed'], result['test_selection']['declared_missing']),
                         (['a::two'], ['vizier_magic::game::tests::missing_one']))

    def test_moved_event_hashes_are_the_refreshs_to_re_record_and_a_moved_trace_its_refusal(self):
        """Batch a9a5978c re-recorded the baseline by hand to pass narrow and met the refresh's refusal in full."""
        self.commit(SHARD, **{'crates/characterization.json': json.dumps(characterization('trace', 'moved'), indent=2)})
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)):
            result = preflight.narrow(self.root, self.evidence, base=self.base)
        self.assertEqual((result['status'], result['failures']), ('passed', []))
        self.assertEqual(result['characterization_preview']['verdict'], 'rerecorded')
        self.assertIn('Leave policy/card-scale-behavior.json', result['characterization_preview']['message'])
        self.assertEqual(self.conformance, ['changed', 'all'])       # it passed, so the corpus ran too
        self.commit(SHARD, **{'crates/characterization.json': json.dumps(characterization('other', 'moved'), indent=2)})
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)):
            result = preflight.narrow(self.root, self.evidence, base=self.base)
        self.assertEqual([f['check'] for f in result['failures']], ['characterization-preview'])
        self.assertIn('repair the behavior, do not re-record', result['failures'][0]['message'])
        # Without the base there is no target baseline to compare with, and the shard failure stands.
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)):
            self.assertEqual([f['check'] for f in preflight.narrow(self.root, self.evidence)['failures']], ['workspace-tests'])

    def test_a_moved_bench_key_carries_publication_preparations_verdict(self):
        self.commit(BENCH)
        refused = {'status': 'refused', 'finding': {'check': 'bench-board-keys', 'message': 'changed what the key reads'}}
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                mock.patch.object(preflight, 'bench_prediction', return_value=refused) as predicted:
            result = preflight.narrow(self.root, self.evidence, base=self.base)
        predicted.assert_called_once()
        self.assertEqual([f['check'] for f in result['failures']], ['workspace-tests', 'bench-board-keys'])
        self.assertEqual(result['bench_board_keys'], refused)
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                mock.patch.object(preflight, 'bench_prediction', return_value={'status': 'rerecorded', 'message': 'pack'}):
            result = preflight.narrow(self.root, self.evidence, base=self.base)
        self.assertEqual([f['check'] for f in result['failures']], ['workspace-tests'])
        self.assertEqual(result['bench_board_keys']['status'], 'rerecorded')

    def test_the_changed_cases_run_after_case_parse_and_the_corpus_only_once_passing(self):
        self.commit('', **{'crates/lint.txt': ''})
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('sh', '-c', 'test ! -e crates/lint.txt')),)):
            result = preflight.narrow(self.root, self.evidence, base=self.base)
        self.assertEqual((result['status'], result['tier']), ('failed', 'fast'))
        self.assertEqual(self.conformance, [])   # a fast-tier finding skips the case stages entirely
        self.assertIn('changed-cases', result['skipped'])
        self.case_findings = [{'check': 'conformance', 'path': 'compliance/cases/x.mtg', 'message': 'x: cannot_pay'}]
        (self.root / 'crates/lint.txt').unlink()
        self.commit('')
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)):
            result = preflight.narrow(self.root, self.evidence, base=self.base)
        self.assertEqual((result['status'], result['failures']), ('failed', self.case_findings))
        self.assertEqual(self.conformance, ['changed'])              # a failing narrow does not pay for the corpus
        self.assertIn(str(self.evidence / 'changed.log'), result['logs'])
        self.assertEqual(result['changed_cases']['lane'], 'release')

    def test_the_executor_asks_first_when_the_worktree_already_holds_the_batch(self):
        import os
        import card_agent_optimistic_integrator_worker as worker
        head = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=self.root, text=True).strip()
        rounds = self.evidence.parent / 'round-2'
        rounds.mkdir()
        stages = (('lint', ('true',)),)

        def found(candidates):
            with mock.patch.object(preflight, 'NARROW_STAGES', stages), \
                    mock.patch.object(worker, 'model_environment', return_value=dict(os.environ)):
                return worker.initial_findings({}, {'candidates': candidates}, rounds.parent, self.root, rounds)

        self.assertIsNone(found(['0' * 40]))  # a merge still the model's to make
        value = found([head])
        self.assertEqual((value['status'], [f['message'] for f in value['failures']]), ('failed', ['a::two', 'b::three']))
        self.assertIn('initial_checks', worker.task({'manifest': {}, 'initial_checks': value, **{key: None for key in (
            'batch', 'round', 'cause', 'head', 'target', 'candidates', 'manifest_digest', 'feedback')}}, full=True))
        self.commit('')
        self.assertEqual(found([head])['status'], 'passed')
        self.assertIsNone(preflight.require_narrow_passed(self.root, rounds / 'preflight'))  # full may run at once
        (rounds / 'attempt-1').mkdir()
        self.assertIsNone(found([head]))  # a round that already spent an attempt is not asked again

    def test_given_the_request_narrow_shows_the_authority_findings_and_runs_the_changed_python_tests(self):
        self.commit('')
        target = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=self.root, text=True).strip()
        request = {'target': target, 'manifest': {'target': target, 'packets': []}}
        (self.root / 'scripts/tests').mkdir()
        (self.root / 'scripts/verify.py').write_text('print("always passes")\n')
        (self.root / 'scripts/tests/test_registry.py').write_text(
            'import unittest\n\n\nclass Registry(unittest.TestCase):\n    def test_pinned(self):\n'
            '        self.fail("pins the live registry")\n')
        self.commit('')
        stages = (('lint', ('true',)),)
        with mock.patch.object(preflight, 'NARROW_STAGES', stages):
            result = preflight.narrow(self.root, self.evidence, request=request, report={})
        checks = {failure['check']: failure['message'] for failure in result['failures']}
        self.assertEqual(result['status'], 'failed')
        self.assertIn('files that judge a batch: scripts/verify.py', checks['gate'])
        self.assertIn('scripts/tests/test_registry.py', checks['tooling-changes'])
        self.assertIn('pins the live registry', checks['changed-python-tests'])
        self.assertEqual(result['python_tests']['modules'], ['scripts/tests/test_registry.py'])
        self.assertNotIn('had no report', result['next_action'])
        self.assertIsNotNone(preflight.require_narrow_passed(self.root, self.evidence))
        # Run without the report (the executor's own run before the turn), it says what it could not check.
        with mock.patch.object(preflight, 'NARROW_STAGES', stages):
            unreported = preflight.narrow(self.root, self.evidence, request=request)
        self.assertNotIn('tooling-changes', {failure['check'] for failure in unreported['failures']})
        self.assertIn('pass --report PATH to this check before --checks full', unreported['next_action'])
        # Without the request (the cases-only coordinator's call) the authority checks are not narrow's.
        with mock.patch.object(preflight, 'NARROW_STAGES', stages):
            self.assertNotIn('gate', {failure['check'] for failure in preflight.narrow(self.root, self.evidence)['failures']})

    def test_given_the_live_context_narrow_shows_the_handoffs_refusal_of_a_frozen_candidate(self):
        self.commit('')
        refusal = {'check': 'handoff', 'job_id': 'p1', 'message': 'The handoff after your turn ... refuses p1: wrong role'}
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)):
            result = preflight.narrow(self.root, self.evidence, live={'handoff': [refusal]})
            self.assertEqual((result['status'], result['failures']), ('failed', [refusal]))
            self.assertEqual(preflight.narrow(self.root, self.evidence, live=None)['status'], 'passed')
        # An unreachable authority costs narrow nothing: its own checks do not depend on it.
        with mock.patch.object(preflight, 'authority', side_effect=RuntimeError('remote outage')):
            self.assertIsNone(preflight.live_context({}, {}))

    def test_given_the_batch_claims_narrow_holds_the_tree_to_the_serialized_boundaries(self):
        """The handoff's merged-tree rule, on the integrator's tree from Git alone, under the claims the live
        authority computes as the handoff does. Batch db501953 (2026-09-27) built protocol work no packet
        could claim and would have learned it only from the handoff, after the full gate. Since 2026-10-21 the
        integrator may make that change; narrow holds it to the rules of the boundaries it opens."""
        from test_card_agent_serialized_admission import BASE_FILES, WIRE, WIRED
        wire = 'crates/vizier-magic-wire/src/wire/mod.rs'
        test = 'crates/vizier-magic-wire/src/wire/checkpoint_tests.rs'   # what the migration records name
        for path in (*BASE_FILES, test):
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
        self.commit('', **BASE_FILES, **{test: 'fn rejects_codec_55() {}\n'})
        target = subprocess.check_output(('git', 'rev-parse', 'HEAD'), cwd=self.root, text=True).strip()
        self.commit('', **{wire: WIRE.replace('41', '42')})   # the integrator's own wire change
        unclaimed = {'boundaries': [], 'excused_paths': []}
        claiming = {'boundaries': ['state-schema', 'version-migration'], 'excused_paths': []}
        grandfathered = {'boundaries': ['snapshot-codec', 'state-schema'], 'excused_paths': [wire]}

        def findings(claims):
            with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)):
                result = preflight.narrow(self.root, self.evidence, base=target,
                                          live={'handoff': [], 'boundary_claims': claims})
            return result['status'], [f['message'] for f in result['failures'] if f['check'] == preflight.BOUNDARY_CHECK]

        status, (message,) = findings(unclaimed)
        self.assertEqual(status, 'failed')
        self.assertTrue(message.startswith('handoff proposal breaks the serialized admission rules'), message)
        # The wire schema version moved, so of the path's three owners the state schema opens, with its rule.
        self.assertIn(f'claims state-schema and changes {wire}, so public-mtg-schema must move by one', message)
        self.assertIn('You may change a serialized boundary no packet claims', message)
        self.assertNotIn('needs_foundation', message)
        status, (message,) = findings(claiming)   # a claimed change is held to the claim's obligations
        self.assertEqual(status, 'failed')
        self.assertIn('public-mtg-schema must move by one', message)
        self.assertEqual(findings(grandfathered), ('passed', []))   # a pre-rule candidate shipped this path
        self.assertEqual(findings(None), ('passed', []))            # a batch the handoff's rule predates
        self.commit('', **WIRED)   # both public versions moved by one, each with its migration record
        self.assertEqual(findings(claiming), ('passed', []))
        self.assertEqual(findings(unclaimed), ('passed', []))       # the integrator's own move, under the rules

    def test_a_dirty_worktree_and_evidence_inside_it_are_refused(self):
        (self.root / 'crates/new.rs').write_text('')
        self.assertIn('commit the worktree first', preflight.narrow(self.root, self.evidence)['failures'][0]['message'])
        with self.assertRaisesRegex(ValueError, 'outside the candidate worktree'):
            preflight.narrow(self.root, self.root / 'preflight')

    def test_the_architecture_stage_reads_publication_names_when_the_candidate_check_can(self):
        """The full gate checks the normalized tree, whose supported source lists the batch's newly verified
        cards; narrow asks the candidate's own check for those names, unless its check predates the option."""
        self.assertEqual(preflight.narrow_stages(self.root), preflight.NARROW_STAGES)   # no check script here
        script = self.root / preflight.ARCHITECTURE_CHECK
        script.write_text('parser.add_argument("--defer-middle-tier-refresh")\n')
        self.assertEqual(preflight.narrow_stages(self.root), preflight.NARROW_STAGES)
        script.write_text(f'parser.add_argument("{preflight.PUBLICATION_MEMBERSHIP}")\n')
        stages = {name: command for name, command, *_ in preflight.narrow_stages(self.root)}
        self.assertEqual(stages['card-scale-architecture'],
                         ('python3', preflight.ARCHITECTURE_CHECK, 'check', '--defer-middle-tier-refresh',
                          '--publication-membership'))
        self.assertEqual(stages['format'], {name: command for name, command, *_ in preflight.NARROW_STAGES}['format'])
        self.assertEqual([name for name, *_ in preflight.narrow_stages(self.root)],
                         [name for name, *_ in preflight.NARROW_STAGES])
        # The flag rewrites one command; the stage that names a Cargo target keeps it.
        self.assertEqual(preflight.narrow_stages(self.root)[-1][1:], preflight.NARROW_STAGES[-1][1:])
        self.assertEqual(preflight.narrow_stages(self.root)[-1][2], 'target/verify-checks')


if __name__ == '__main__':
    unittest.main()
