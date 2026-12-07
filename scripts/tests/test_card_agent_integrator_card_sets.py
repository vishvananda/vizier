"""Narrow runs full's normalization-0 and the gate's card-sets check on a scratch copy of HEAD."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_card_sets as card_sets

# Stand-ins run in the scratch copy: preparation writes a marker (or fails when the tree says so), and the check
# refuses C13 as the gate did for batch 6e3c76b1 while the tree holds REFUSE.
PREPARE = """import os, pathlib, sys
if os.environ.get('VIZIER_CARD_AGENT_EXECUTOR') != '1':   # promotions refuse outside the trusted executor
    sys.exit('ValueError: cohort pending cases require the trusted executor')
if pathlib.Path('CRASH').exists():
    sys.exit('ValueError: runtime definition 891 does not match sorted source')
pathlib.Path('fixtures/prepared').write_text('prepared')
if pathlib.Path('TRANSCRIPT').exists():   # normalization rewrites the client transcript as the tree says
    pathlib.Path('fixtures/client-kernel/transcript-v1.json').write_text(pathlib.Path('TRANSCRIPT').read_text())
"""
CHECK = """#!/bin/sh
[ -f fixtures/prepared ] || { echo "check ran before preparation" >&2; exit 9; }
if [ -f REFUSE ]; then echo "C13 support record is stale: Grazing Gladehart" >&2; exit 2; fi
if [ -f PACK ]; then echo "fixtures/cardpacks/sets/C13-playtest.vzc differs" >&2; exit 2; fi
exit 0
"""


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@x', *arguments), cwd=root, check=True,
                          capture_output=True, text=True).stdout.strip()


class PublicationPreviewTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'repo'
        self.evidence = Path(temporary.name) / 'evidence'
        self.evidence.mkdir()
        (self.root / 'fixtures').mkdir(parents=True)
        (self.root / 'fixtures/README').write_text('fixtures')
        (self.root / 'fixtures/client-kernel').mkdir()
        (self.root / 'fixtures/client-kernel/transcript-v1.json').write_text('{"stamp": 42}')
        (self.root / 'scripts').mkdir()
        (self.root / 'scripts/prepare.py').write_text(PREPARE)
        check = self.root / 'scripts/check-card-sets.sh'
        check.write_text(CHECK)
        check.chmod(0o755)
        git(self.root, 'init', '-q')
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', 'base')
        self.base = git(self.root, 'rev-parse', 'HEAD')
        self.request = {'manifest': {'target': self.base, 'packets': []}}
        commands = []
        self.commands = commands

        def command(request, evidence, scratch):
            commands.append((request, evidence, scratch))
            return (sys.executable, str(scratch / 'scripts/prepare.py'))
        for target, replacement in ((card_sets, 'normalization_command'),):
            patcher = patch.object(target, replacement, side_effect=command)
            patcher.start()
            self.addCleanup(patcher.stop)
        patcher = patch('card_agent_snapshots.materialize')
        self.materialize = patcher.start()
        self.addCleanup(patcher.stop)

    def commit(self, path, text='x'):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', path)

    def preview(self, base=None, request=True):
        return card_sets.preview(self.root, base or self.base, self.evidence,
                                 request=self.request if request else None)

    def clean(self):
        self.assertEqual(git(self.root, 'worktree', 'list').count('\n'), 0)
        self.assertEqual(git(self.root, 'status', '--porcelain'), '')
        self.assertFalse((self.root / 'fixtures/prepared').exists())   # nothing is written to the batch tree

    def test_a_tree_that_prepares_and_checks_clean_passes(self):
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        failures, record = self.preview()
        self.assertEqual((failures, record['status']), ([], 'passed'))
        [(request, evidence, scratch)] = self.commands
        self.assertEqual((request, evidence, scratch.name), (self.request, self.evidence.resolve() / 'card-sets-evidence',
                                                             'card-sets-scratch'))
        self.materialize.assert_called_once()
        self.clean()

    def test_the_hook_runs_on_the_prepared_copy_under_the_executor_environment(self):
        """Batch d4851496 (2026-09-28): the preview ran without the marker full's normalization runs under."""
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        seen = []
        failures, record = card_sets.preview(
            self.root, self.base, self.evidence, request=self.request, environment={'PATH': '/usr/bin:/bin'},
            after=lambda scratch, env: seen.append(((scratch / 'fixtures/prepared').exists(),
                                                    env['VIZIER_CARD_AGENT_EXECUTOR'], env['PATH'],
                                                    env['CARGO_TARGET_DIR'] == str(scratch / 'target'),
                                                    (scratch / 'target').resolve() == (self.root / 'target').resolve())))
        self.assertEqual((failures, record['status']), ([], 'passed'))
        # Generators read the checkout's own target/ by path: without a shim's snapshot it links the worktree's.
        self.assertEqual(seen, [(True, '1', '/usr/bin:/bin', True, True)])
        self.assertTrue(card_sets.applies(self.root, self.base, self.request))
        self.assertFalse(card_sets.applies(self.root, self.base, {}))
        self.clean()

    def normalized_preview(self):
        """A crate whose integration test compiles the client transcript in, and a stand-in cargo whose test holds
        while the transcript's stamp is 42, as the retained transcript test's expectation did."""
        test = self.root / 'crates/client/tests/retained.rs'
        test.parent.mkdir(parents=True)
        test.write_text('const T: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), '
                        '"/../../fixtures/client-kernel/transcript-v1.json"));\n')
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', 'client test')
        cargo = self.root.parent / 'cargo-stand-in.py'
        cargo.write_text('import json, sys\n'
                         'print("ARGS", " ".join(sys.argv[1:]))\n'
                         'ok = json.load(open("fixtures/client-kernel/transcript-v1.json"))["stamp"] == 42\n'
                         'print("test retained_protocol_transcript ... " + ("ok" if ok else "FAILED"))\n'
                         'sys.exit(0 if ok else 101)\n')
        with patch.object(card_sets, 'CARGO', (sys.executable, str(cargo))):
            return self.preview()

    def test_a_test_that_compiles_in_a_rewritten_artifact_runs_on_the_normalized_copy(self):
        """Batches ae266d4d and a6df59f5 (2026-09-29) passed narrow and failed full's verify three times in tests
        that compile in what normalization rewrites (the client transcript, the supported pack)."""
        self.commit('TRANSCRIPT', '{"stamp": 43}')
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        failures, record = self.normalized_preview()
        self.assertEqual(record['normalized_tests'], 'failed')
        [finding] = failures
        self.assertEqual(finding['check'], card_sets.NORMALIZED_TESTS)
        self.assertIn('fixtures/client-kernel/transcript-v1.json', finding['message'])
        self.assertIn('-p client --test retained', finding['message'])
        self.assertIn('retained_protocol_transcript', finding['message'])
        self.clean()

    def test_rewritten_artifacts_the_tests_accept_and_untouched_ones_pass(self):
        self.commit('TRANSCRIPT', '{"stamp": 42}\n')
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        failures, record = self.normalized_preview()
        self.assertEqual((failures, record['status']), ([], 'passed'))
        self.assertIn('--- normalized tests ---', (self.evidence / 'narrow-card-sets.log').read_text())

    def test_a_library_test_is_filtered_by_its_module_and_a_crate_root_runs_whole(self):
        root = self.root / 'mapped'
        for path, text in (('crates/engine/src/game/analysis/rules_profile.rs', 'a'),
                           ('crates/engine/src/whole_effect_tests.rs', 'a'),
                           ('crates/engine/src/lib.rs', 'b'), ('crates/engine/src/bin/tool.rs', 'a')):
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / path).write_text(f'const X: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), '
                                     f'"/../../fixtures/{text}.vzc"));\n')
        runs = card_sets.compiled_in(root)
        self.assertEqual(runs['fixtures/a.vzc'], {('engine', '--lib', None, 'rules_profile'),
                                                  ('engine', '--lib', None, 'whole_effect')})
        self.assertEqual(runs['fixtures/b.vzc'], {('engine', '--lib', None, None)})

    def test_a_refused_support_record_is_a_finding_with_its_repair(self):
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        self.commit('REFUSE')
        [finding], record = self.preview()
        self.assertEqual((finding['check'], record['refusals']),
                         ('card-sets', ['C13 support record is stale: Grazing Gladehart']))
        self.assertIn('scripts/update-card-set.sh C13', finding['message'])
        self.assertIn('Do not edit support records by hand', finding['message'])
        self.clean()

    def test_another_card_sets_failure_names_the_check_and_its_tail(self):
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        self.commit('PACK')
        [finding], record = self.preview()
        self.assertEqual((finding['check'], record['status']), ('card-sets', 'failed'))
        self.assertIn('C13-playtest.vzc differs', finding['message'])
        self.clean()

    def test_a_failed_preparation_is_normalizations_failure_in_full(self):
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        self.commit('CRASH')
        [finding], record = self.preview()
        self.assertEqual((finding['check'], record['status']), ('publication-preparation', 'failed'))
        self.assertIn('runtime definition 891 does not match sorted source', finding['message'])
        self.assertIn('normalization-0', finding['message'])
        self.clean()

    def test_unrelated_changes_and_a_request_without_a_manifest_are_skipped(self):
        self.commit('design/notes.md')
        self.assertEqual(self.preview()[1]['status'], 'skipped')
        self.commit('fixtures/card-support/C13/cards/f1/record.json')
        self.assertEqual(self.preview(request=False)[1]['status'], 'skipped')
        self.assertEqual(self.commands, [])


if __name__ == '__main__':
    unittest.main()
