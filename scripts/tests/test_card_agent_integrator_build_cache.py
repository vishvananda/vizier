"""Reuse stopped turns' compiled profiles without moving evidence or live state."""

import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_build_cache as cache


class HandoffTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.batches = Path(self.temporary.name).resolve() / 'batches'
        self.previous = self.batches / ('a' * 24)
        self.current = self.batches / ('b' * 24)
        self.oldroot = self.previous / 'worktree'
        self.root = self.current / 'worktree'
        self.root.mkdir(parents=True)
        self.oldroot.mkdir(parents=True)
        subprocess.run(('git', 'init', '-q', str(self.root)), check=True)
        subprocess.run(('git', 'init', '-q', str(self.oldroot)), check=True)
        (self.oldroot / '.gitignore').write_text('target/\n')
        (self.oldroot / 'source.rs').write_text('retained source\n')
        subprocess.run(('git', 'add', '.'), cwd=self.oldroot, check=True)
        subprocess.run(('git', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
                        'commit', '-qm', 'Retain source'), cwd=self.oldroot, check=True)
        self.commit = cache.git(self.oldroot, 'rev-parse', 'HEAD')
        self.round = self.previous / 'round-1'
        self.round.mkdir()
        self.lease = {'phase': 'released', 'quiescence': {'stopped': True},
                      'intent': {'host': platform.node()}}
        self.write(self.round / 'turn-resource.json', self.lease)
        self.write(self.round / 'ready.json', {'commit': self.commit})
        self.write(self.round / 'submitted.json', {'status': 'sealed', 'batch': self.previous.name})
        for name in cache.PROFILES:
            p = self.oldroot / 'target' / name
            p.mkdir(parents=True)
            (p / 'artifact').write_text(name)
        (self.oldroot / 'target/verify').mkdir()
        (self.oldroot / 'target/verify/report.json').write_text('retained test evidence')
        (self.round / 'gate-report.json').write_text('retained gate evidence')

    @staticmethod
    def write(path, value):
        path.write_text(json.dumps(value))

    def run_handoff(self):
        return cache.handoff(self.root, self.current)

    def test_handoff_moves_existing_inodes_and_preserves_source_and_evidence(self):
        inodes = {name: (self.oldroot / 'target' / name / 'artifact').stat().st_ino for name in cache.PROFILES}
        result = self.run_handoff()
        self.assertEqual(result['status'], 'reused', result)
        self.assertFalse(result['validation_credit'])
        self.assertEqual(result['moved'], list(cache.PROFILES))
        for name in cache.PROFILES:
            self.assertEqual((self.root / 'target' / name / 'artifact').stat().st_ino, inodes[name])
            self.assertFalse((self.oldroot / 'target' / name).exists())
        self.assertEqual((self.oldroot / 'source.rs').read_text(), 'retained source\n')
        self.assertEqual((self.oldroot / 'target/verify/report.json').read_text(), 'retained test evidence')
        self.assertEqual((self.round / 'gate-report.json').read_text(), 'retained gate evidence')
        self.assertEqual(cache.git(self.oldroot, 'rev-parse', 'HEAD'), self.commit)
        self.assertEqual(cache.git(self.oldroot, 'status', '--porcelain'), '')
        journal = json.loads((self.current / 'runtime/build-cache-handoff.json').read_text())
        self.assertEqual(journal, result)

    def test_existing_recipient_profiles_are_never_overwritten_and_retry_is_harmless(self):
        own = self.root / 'target/debug'
        own.mkdir(parents=True)
        (own / 'artifact').write_text('current work')
        result = self.run_handoff()
        self.assertNotIn('debug', result['moved'])
        self.assertEqual((own / 'artifact').read_text(), 'current work')
        self.assertTrue((self.oldroot / 'target/debug/artifact').is_file())
        again = self.run_handoff()
        self.assertEqual(again['moved'], [])
        self.assertEqual((own / 'artifact').read_text(), 'current work')

    def test_unreleased_unknown_foreign_or_uncertain_ownership_is_a_cache_miss(self):
        for changed in ({'phase': 'running'}, {'phase': 'finished'}, {'phase': 'retained'},
                        {'quiescence': {'stopped': False}}, {'intent': {'host': 'another-host'}},
                        {'intent': ['malformed']}):
            with self.subTest(changed=changed):
                self.write(self.round / 'turn-resource.json', {**self.lease, **changed})
                self.assertEqual(self.run_handoff()['moved'], [])
                self.assertTrue((self.oldroot / 'target/debug/artifact').is_file())

    def test_any_later_unfinished_round_prevents_donation(self):
        later = self.previous / 'round-2'
        later.mkdir()
        self.assertEqual(self.run_handoff()['moved'], [])
        self.write(later / 'turn-resource.json', {**self.lease, 'phase': 'running'})
        self.assertEqual(self.run_handoff()['moved'], [])

    def test_modified_source_or_mismatched_commit_cannot_donate(self):
        (self.oldroot / 'source.rs').write_text('live repair')
        self.assertEqual(self.run_handoff()['moved'], [])
        (self.oldroot / 'source.rs').write_text('retained source\n')
        self.write(self.round / 'ready.json', {'commit': '0' * 40})
        self.assertEqual(self.run_handoff()['moved'], [])

    def test_recipient_symlink_is_refused_without_writing_through_it(self):
        outside = self.batches.parent / 'outside'
        outside.mkdir()
        (self.root / 'target').symlink_to(outside, target_is_directory=True)
        result = self.run_handoff()
        self.assertEqual(result['moved'], [])
        self.assertEqual(list(outside.iterdir()), [])
        self.assertTrue(result['errors'])

    def test_failed_move_keeps_donor_and_never_falls_back_to_copy(self):
        with patch.object(cache.os, 'rename', side_effect=OSError('different filesystem')):
            result = self.run_handoff()
        self.assertEqual(result['status'], 'miss')
        self.assertEqual(result['moved'], [])
        self.assertEqual(len(result['errors']), len(cache.PROFILES))
        for name in cache.PROFILES:
            self.assertTrue((self.oldroot / 'target' / name / 'artifact').is_file())

    def test_partial_move_is_retained_and_the_next_call_completes_it(self):
        rename = cache.os.rename
        def interrupted(source, destination):
            if source.name == 'release':
                raise OSError('transient filesystem failure')
            return rename(source, destination)
        with patch.object(cache.os, 'rename', side_effect=interrupted):
            first = self.run_handoff()
        self.assertEqual(first['status'], 'reused')
        self.assertNotIn('release', first['moved'])
        second = self.run_handoff()
        self.assertEqual(second['moved'], ['release'])
        self.assertTrue((self.root / 'target/release/artifact').is_file())

    def test_retained_checkpoint_is_eligible_after_ownership_is_released(self):
        self.write(self.round / 'submitted.json', {'status': 'checkpointed', 'batch': self.previous.name})
        self.assertEqual(self.run_handoff()['status'], 'reused')

    @unittest.skipUnless(shutil.which('cargo'), 'Cargo is required for the artifact reuse regression')
    def test_cargo_reuses_unchanged_dependency_and_rebuilds_changed_recipient_source(self):
        dependency = self.batches.parent / 'cache-dependency'
        (dependency / 'src').mkdir(parents=True)
        (dependency / 'Cargo.toml').write_text(
            '[package]\nname="cache-dependency"\nversion="0.1.0"\nedition="2024"\n')
        (dependency / 'src/lib.rs').write_text('pub fn value() -> &\'static str { "dependency" }\n')
        manifest = ('[package]\nname="cache-handoff-fixture"\nversion="0.1.0"\nedition="2024"\n'
                    '[dependencies]\ncache-dependency={path=' + json.dumps(str(dependency)) + '}\n')
        for root, word in ((self.oldroot, 'before'), (self.root, 'after')):
            (root / 'src').mkdir()
            (root / 'Cargo.toml').write_text(manifest)
            (root / 'src/main.rs').write_text(
                'fn main() { println!("' + word + ' {}", cache_dependency::value()); }\n')
        subprocess.run(('git', 'add', 'Cargo.toml', 'src'), cwd=self.root, check=True)
        def build(root):
            command = ('cargo', 'build', '--offline', '--jobs', '1', '--manifest-path',
                       str(root / 'Cargo.toml'), '--target-dir', str(root / 'target'))
            return subprocess.run(command, check=True, capture_output=True, text=True, timeout=60,
                                  env={**os.environ, 'CARGO_INCREMENTAL': '0'})
        build(self.oldroot)
        subprocess.run(('git', 'add', '.'), cwd=self.oldroot, check=True)
        subprocess.run(('git', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
                        'commit', '-qm', 'Retain Cargo fixture'), cwd=self.oldroot, check=True)
        self.write(self.round / 'ready.json', {'commit': cache.git(self.oldroot, 'rev-parse', 'HEAD')})
        artifact = next((self.oldroot / 'target/debug/deps').glob('libcache_dependency-*.rlib'))
        before = artifact.stat()
        self.assertEqual(self.run_handoff()['status'], 'reused')
        completed = build(self.root)
        reused = self.root / 'target/debug/deps' / artifact.name
        self.assertEqual((reused.stat().st_ino, reused.stat().st_mtime_ns),
                         (before.st_ino, before.st_mtime_ns))
        self.assertNotIn('Compiling cache-dependency ', completed.stderr)
        output = subprocess.check_output((str(self.root / 'target/debug/cache-handoff-fixture'),), text=True)
        self.assertEqual(output, 'after dependency\n')


if __name__ == '__main__':
    unittest.main()
