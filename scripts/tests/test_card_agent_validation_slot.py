"""Fixed validation paths preserve Cargo reuse without trusting old timestamps."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import card_agent_build_freshness as freshness
import card_agent_baseline as baseline
import card_agent_optimistic_execution as execution
import card_agent_validation_slot as slots
from card_agent_process import bounded_run, OperationalFailure


class SlotTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.root = self.directory / 'source'
        self.root.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.email', 'test@example.com')
        self.git('config', 'user.name', 'Test')
        files = {
            '.gitignore': '/target\n',
            'Cargo.toml': '[workspace]\nmembers=["crates/base", "crates/consumer", "crates/independent"]\nresolver="3"\n',
            'Cargo.lock': 'version = 4\n\n[[package]]\nname="base"\nversion="0.1.0"\n\n[[package]]\nname="consumer"\nversion="0.1.0"\ndependencies=["base"]\n\n[[package]]\nname="independent"\nversion="0.1.0"\n',
            'crates/base/Cargo.toml': '[package]\nname="base"\nversion="0.1.0"\nedition="2024"\n',
            'crates/base/src/lib.rs': 'pub fn value() -> u8 { 1 }\n',
            'crates/consumer/Cargo.toml': '[package]\nname="consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nbase={path="../base"}\n',
            'crates/consumer/src/lib.rs': '#[test] fn current_value() { assert!(base::value() > 0); }\n',
            'crates/independent/Cargo.toml': '[package]\nname="independent"\nversion="0.1.0"\nedition="2024"\n',
            'crates/independent/src/lib.rs': '#[test] fn unrelated() { assert_eq!(1+1, 2); }\n',
            'README.md': 'first\n',
        }
        for name, data in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(data)
        self.commit = self.commit_files('Initial fixture')
        self.environment = {**os.environ, 'CARGO_BUILD_JOBS': '2', 'CARGO_INCREMENTAL': '0'}
        self.environment.pop('CARGO_TARGET_DIR', None)
        self.attempt = 0

    def git(self, *args):
        return slots.git(self.root, *args)

    def commit_files(self, message):
        self.git('add', '.')
        self.git('commit', '-qm', message)
        return self.git('rev-parse', 'HEAD')

    @contextmanager
    def checkout(self):
        self.attempt += 1
        evidence = self.directory / f'evidence-{self.attempt}'
        evidence.mkdir()
        with slots.checkout(self.root, self.commit, evidence, self.environment) as result:
            yield result

    def build(self, root):
        env = {**self.environment, 'CARGO_TARGET_DIR': str(root / 'target')}
        command = ('cargo', 'test', '--locked', '--workspace', '--no-run', '--message-format=json')
        result = bounded_run(command, cwd=root, env=env, text=True, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, check=True, timeout=90)
        rows = [json.loads(line) for line in result.stdout.splitlines() if line.startswith('{')]
        return [row for row in rows if row.get('reason') == 'compiler-artifact']

    def test_slot_sources_are_outside_git_metadata_and_shared_by_worktrees(self):
        parent = slots.pool(self.root)
        self.assertFalse(parent.is_relative_to(self.root))
        self.assertNotIn('.git', parent.parts)
        linked = self.directory / 'linked'
        self.git('worktree', 'add', '--quiet', '--detach', str(linked), self.commit)
        self.assertEqual(slots.pool(linked), parent)
        with self.checkout() as (source, info):
            self.assertEqual(info['status'], 'leased', info)
            self.assertNotIn('.git', source.parts)
            self.assertEqual(slots.git(source, 'rev-parse', 'HEAD'), self.commit)

    def test_same_path_reuses_unchanged_packages_across_commits(self):
        with self.checkout() as (first, info):
            self.assertEqual(info['status'], 'leased', info)
            initial = self.build(first)
            self.assertTrue(any(not row['fresh'] for row in initial))
        self.assertTrue(info['released'])
        (self.root / 'README.md').write_text('documentation change\n')
        self.commit = self.commit_files('Update documentation')
        with self.checkout() as (second, info):
            self.assertEqual(first, second)
            self.assertEqual(info['freshness']['invalidated_fingerprint_directories'], 0)
            self.assertTrue(all(row['fresh'] for row in self.build(second)))
        (self.root / 'crates/base/src/lib.rs').write_text('pub fn value() -> u8 { 2 }\n')
        self.commit = self.commit_files('Change one dependency')
        with self.checkout() as (third, info):
            self.assertEqual(third, first)
            rows = self.build(third)
            self.assertTrue(all(row['fresh'] for row in rows if row['target']['name'] == 'independent'))
            self.assertTrue(all(not row['fresh'] for row in rows if row['target']['name'] in {'base', 'consumer'}))
        self.assertEqual(self.git('status', '--porcelain'), '')

    def test_old_mtime_new_content_rebuilds_the_changed_dependency(self):
        with self.checkout() as (root, info):
            self.build(root)
            ledger = freshness.snapshot(root)
            ledger.update(contract=freshness.CONTRACT,
                          configuration=freshness.configuration(root, {**self.environment, 'CARGO_TARGET_DIR': str(root / 'target')}))
        name = 'crates/base/src/lib.rs'
        (self.root / name).write_text('pub fn value() -> u8 { 3 }\n')
        consumer = 'crates/consumer/src/lib.rs'
        (self.root / consumer).write_text('#[test] fn current_value() { assert_eq!(base::value(), 3); }\n')
        self.commit = self.commit_files('Replace source bytes')
        # Reproduce the historical failure: checkout replacement content with
        # a timestamp older than the retained executable/fingerprint.
        slots.git(root, 'switch', '--quiet', '--detach', self.commit)
        os.utime(root / name, (1, 1))
        os.utime(root / consumer, (1, 1))
        effective = {**self.environment, 'CARGO_TARGET_DIR': str(root / 'target')}
        _, change = freshness.prepare(root, ledger, effective)
        self.assertIn(name, change['changed_paths'])
        self.assertGreater((root / name).stat().st_mtime_ns, 1_000_000_000)
        rows = self.build(root)
        self.assertTrue(any(not row['fresh'] and row['target']['name'] == 'base' for row in rows))
        self.assertTrue(all(row['fresh'] for row in rows if row['target']['name'] == 'independent'))
        executable = next(row['executable'] for row in rows
                          if row['target']['name'] == 'consumer' and row['profile']['test'])
        bounded_run((executable, '--exact', 'current_value'), cwd=root, stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE, check=True, timeout=10)

    def test_target_symlink_cannot_redirect_cache_cleanup_or_freshness(self):
        with self.checkout() as (root, info):
            self.assertEqual(info['status'], 'leased')
        other = self.directory / 'outside'
        other.mkdir()
        sentinel = other / 'keep'
        sentinel.write_text('unowned')
        (root / 'target').symlink_to(other, target_is_directory=True)
        with patch.object(slots, 'MAX_POOL_BYTES', 1), self.checkout() as (selected, info):
            self.assertEqual(selected, self.root)
            self.assertEqual(info['status'], 'miss')
        self.assertEqual(sentinel.read_text(), 'unowned')

    def test_different_inherited_cargo_configuration_uses_the_private_candidate(self):
        path = slots.pool(self.root) / '.cargo/config.toml'
        path.parent.mkdir(parents=True)
        path.write_text('[build]\nincremental = false\n')
        with self.checkout() as (root, info):
            self.assertEqual(root, self.root)
            self.assertIn('different Cargo configuration', info['reason'])

    def test_uncommitted_candidate_bytes_are_not_hidden_by_the_fixed_checkout(self):
        receipt = {'commit': self.commit, 'tree': self.git('rev-parse', 'HEAD^{tree}'),
                   'manifest': {'packets': [], 'target': self.commit}}
        (self.root / 'README.md').write_text('uncommitted changed bytes\n')
        self.git('update-index', '--assume-unchanged', 'README.md')
        with patch('card_agent_validation_scope.supported', return_value=True), \
                patch.object(slots, 'checkout') as checkout:
            with self.assertRaisesRegex(ValueError, 'hidden index flags'):
                execution.check_normalized(receipt, self.root, self.directory)
            checkout.assert_not_called()

    def test_corrupt_cache_inventory_cannot_touch_paths_outside_the_checkout(self):
        with self.checkout() as (root, info):
            self.assertTrue(root.is_dir())
        outside = self.directory / 'keep'
        outside.write_text('unowned')
        stamp = outside.stat().st_mtime_ns
        cache = Path(info['slot']) / 'freshness.json'
        value = slots.read(cache)
        value['files'][str(outside)] = ['100644', 'old']
        slots.save(cache, value)
        with self.checkout() as (root, info):
            self.assertEqual(root, self.root)
            self.assertIn('invalid repository path', info['reason'])
        self.assertEqual(outside.stat().st_mtime_ns, stamp)

    def test_changed_python_helpers_cannot_reuse_same_size_timestamp_bytecode(self):
        # This fixture needs actual timestamp bytecode even when the caller
        # disables writes or directs its own bytecode into a separate cache.
        environment = {name: value for name, value in os.environ.items()
                       if name not in {'PYTHONDONTWRITEBYTECODE', 'PYTHONPYCACHEPREFIX'}}
        (self.root / '.gitignore').write_text('/target\n__pycache__/\n')
        (self.root / 'helper.py').write_text('VALUE = 1\n')
        self.commit = self.commit_files('Add helper')
        with self.checkout() as (root, info):
            os.utime(root / 'helper.py', (2000, 2000))
            subprocess.run((sys.executable, '-c', 'import helper; assert helper.VALUE == 1'),
                           cwd=root, env=environment, check=True)
        bytecode = root / '__pycache__'
        self.assertTrue(bytecode.is_dir())
        (self.root / 'helper.py').write_text('VALUE = 2\n')
        self.commit = self.commit_files('Change helper without changing its size')
        slots.git(root, 'switch', '--quiet', '--detach', self.commit)
        os.utime(root / 'helper.py', (2000, 2000))
        # Python rounds source timestamps to seconds. Even the freshness
        # fence's subsecond timestamp would otherwise match the old bytecode.
        with patch.object(freshness.time, 'time_ns', return_value=2_000_000_000_000), self.checkout() as (root, info):
            self.assertFalse(bytecode.exists())
            subprocess.run((sys.executable, '-c', 'import helper; assert helper.VALUE == 2'),
                           cwd=root, env=environment, check=True)

    def test_combined_validation_uses_the_slot_and_binds_the_original_commit(self):
        # A small gate fixture tests routing/evidence, not engine correctness.
        script = self.root / 'scripts/verify.sh'
        script.parent.mkdir()
        script.write_text(f'#!{sys.executable}\n'
            'import json, os, pathlib, subprocess, sys\n'
            'commit=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()\n'
            f'stages={sorted(baseline.STAGES)!r}\n'
            'value={"schema_version":1,"lane":"required","verification_lane":"production-integration",'
            '"git":{"commit":commit},"stages":[{"name":name,"result_code":0} for name in stages],'
            '"failures":[],"failed_stage":None,"worktree_changed":False,"budgets_enforced":True,'
            '"cwd":os.getcwd(),"target_dir":os.environ.get("CARGO_TARGET_DIR")}\n'
            'pathlib.Path(sys.argv[sys.argv.index("--report")+1]).write_text(json.dumps(value))\n')
        script.chmod(0o755)
        self.commit = self.commit_files('Add fixture gate')
        base = self.commit
        previous = None
        for number in range(2):
            evidence = self.directory / f'combined-{number}'
            evidence.mkdir()
            receipt = {'commit': self.commit, 'tree': self.git('rev-parse', 'HEAD^{tree}'),
                       'manifest': {'packets': [], 'target': base}}
            command = ('scripts/verify.sh', '--report', str(evidence / 'gate.json'))
            with patch('card_agent_validation_scope.supported', return_value=True), \
                    patch('card_agent_snapshots.materialize'), \
                    patch.object(execution, 'validation_commands', return_value=[command]):
                result = execution.check_normalized(receipt, self.root, evidence)
            report = json.loads((evidence / 'gate.json').read_text())
            self.assertNotEqual(Path(report['cwd']), self.root)
            self.assertEqual(report['target_dir'], str(Path(report['cwd']) / 'target'))
            self.assertEqual(result['gate_proof']['tested_commit'], self.commit)
            self.assertTrue(result['build_slot']['released'])
            self.assertEqual(self.git('rev-parse', 'HEAD'), self.commit)
            if previous is not None:
                self.assertEqual(previous, report['cwd'])
            previous = report['cwd']
            (self.root / 'README.md').write_text('next candidate\n')
            self.commit = self.commit_files('Prepare next candidate') if number == 0 else self.commit

    def test_the_in_turn_preflight_validates_in_the_candidate_checkout_on_its_own_target(self):
        """Narrow already built the candidate's target this round; the gate and packet union build on it."""
        script = self.root / 'scripts/verify.sh'
        script.parent.mkdir()
        script.write_text(f'#!{sys.executable}\n'
            'import json, os, pathlib, subprocess, sys\n'
            'commit=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()\n'
            f'stages={sorted(baseline.STAGES)!r}\n'
            'value={"schema_version":1,"lane":"required","verification_lane":"production-integration",'
            '"git":{"commit":commit},"stages":[{"name":name,"result_code":0} for name in stages],'
            '"failures":[],"failed_stage":None,"worktree_changed":False,"budgets_enforced":True,'
            '"cwd":os.getcwd(),"target_dir":os.environ.get("CARGO_TARGET_DIR")}\n'
            'pathlib.Path(sys.argv[sys.argv.index("--report")+1]).write_text(json.dumps(value))\n')
        script.chmod(0o755)
        self.commit = self.commit_files('Add fixture gate')
        evidence = self.directory / 'candidate'
        evidence.mkdir()
        receipt = {'commit': self.commit, 'tree': self.git('rev-parse', 'HEAD^{tree}'),
                   'manifest': {'packets': [], 'target': self.commit}}
        command = ('scripts/verify.sh', '--report', str(evidence / 'gate.json'))
        with patch('card_agent_validation_scope.supported', return_value=True), \
                patch('card_agent_snapshots.materialize') as materialize, \
                patch.dict(os.environ), \
                patch.object(execution, 'validation_commands', return_value=[command]):
            os.environ.pop('CARGO_TARGET_DIR', None)
            result = execution.check_normalized(receipt, self.root, evidence, build_slot=False)
        report = json.loads((evidence / 'gate.json').read_text())
        self.assertEqual(Path(report['cwd']), self.root)
        self.assertIsNone(report['target_dir'], 'the candidate builds in its default target, as narrow did')
        self.assertEqual(result['gate_proof']['tested_commit'], self.commit)
        self.assertEqual((result['build_slot']['status'], result['build_slot']['root']), ('candidate', str(self.root)))
        self.assertFalse(slots.pool(self.root).exists(), 'no slot was leased or created')
        materialize.assert_not_called()
        self.assertEqual(self.git('rev-parse', 'HEAD'), self.commit)

    def test_busy_or_unfinished_slots_fall_back_without_resetting_ownership(self):
        first = slots.acquire(self.root)
        second = slots.acquire(self.root)
        self.assertIsNotNone(first)
        self.assertIsNotNone(second)
        self.addCleanup(os.close, first[1])
        self.addCleanup(os.close, second[1])
        with self.checkout() as (root, info):
            self.assertEqual(root, self.root)
            self.assertEqual(info['status'], 'miss')
        state = {'contract': slots.CONTRACT, 'phase': 'running', 'token': 'original'}
        slots.save(first[0] / 'lease.json', state)
        self.assertEqual(slots.read(first[0] / 'lease.json'), state)

    def test_cache_record_failure_preserves_success_without_releasing_the_slot(self):
        original = slots.save
        def failed_cache(path, value):
            if path.name == 'freshness.json':
                raise OSError('fixture cache is unavailable')
            return original(path, value)
        with patch.object(slots, 'save', side_effect=failed_cache), self.checkout() as (root, info):
            self.assertEqual(info['status'], 'leased')
            bounded_run(('true',), cwd=root, check=True, timeout=10)
        self.assertFalse(info['released'])
        self.assertIn('cache is unavailable', info['cache_write_error'])
        self.assertEqual(slots.read(Path(info['slot']) / 'lease.json')['phase'], 'retained')
        with self.checkout() as (other, _):
            self.assertNotEqual(other, root)

    def test_failed_lease_writes_never_leak_a_lock_or_invalidate_a_completed_check(self):
        original = slots.save
        def failed_lease(path, value):
            if path.name == 'lease.json':
                raise OSError('fixture ownership is unavailable')
            return original(path, value)
        with patch.object(slots, 'save', side_effect=failed_lease), self.checkout() as (root, info):
            self.assertEqual(root, self.root)
            self.assertEqual(info['status'], 'miss')
        self.assertIn('ownership is unavailable', info['ownership_write_error'])
        # Acquiring the same slot proves the failed preparation closed its FD.
        with self.checkout() as (root, info):
            self.assertEqual(Path(info['slot']).name, 'slot-00')
        def failed_release(path, value):
            if path.name == 'lease.json' and value.get('phase') == 'released':
                raise OSError('fixture ownership is unavailable')
            return original(path, value)
        with patch.object(slots, 'save', side_effect=failed_release):
            with self.checkout() as (root, info):
                bounded_run(('true',), cwd=root, check=True, timeout=10)
        self.assertFalse(info['released'])
        self.assertEqual(slots.read(Path(info['slot']) / 'lease.json')['phase'], 'running')

    def test_failed_checks_release_only_when_owned_children_have_stopped(self):
        with self.assertRaises(subprocess.CalledProcessError):
            with self.checkout() as (root, info):
                bounded_run(('false',), cwd=root, check=True, timeout=10)
        self.assertTrue(info['released'])
        with self.assertRaises(OperationalFailure):
            with self.checkout() as (root, info):
                raise OperationalFailure('interrupted', ['fixture'], 'unverified process state')
        self.assertFalse(info['released'])
        retained = slots.read(Path(info['slot']) / 'lease.json')
        self.assertEqual(retained['phase'], 'retained')
        with self.checkout() as (other, next_info):
            self.assertNotEqual(other, root)
            self.assertEqual(next_info['status'], 'leased')
        self.assertEqual(slots.read(Path(info['slot']) / 'lease.json'), retained)

    def test_a_successful_leader_with_a_live_child_cannot_release_or_pass(self):
        group = None
        try:
            with self.assertRaisesRegex(OperationalFailure, 'remain live'):
                with self.checkout() as (root, info):
                    code = ('import os, subprocess, sys; '
                            'subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"], '
                            'stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); print(os.getpid())')
                    result = bounded_run((sys.executable, '-c', code), cwd=root, text=True,
                                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True, timeout=10)
                    group = int(result.stdout.strip())
            self.assertFalse(info['released'])
            self.assertEqual(slots.read(Path(info['slot']) / 'lease.json')['phase'], 'retained')
        finally:
            if group is not None:
                os.killpg(group, signal.SIGKILL)

    def test_changed_environment_or_unknown_ignored_input_invalidates_all_profiles(self):
        with self.checkout() as (root, info):
            self.build(root)
        self.environment['RUSTFLAGS'] = '-C debuginfo=0'
        with self.checkout() as (root, info):
            self.assertGreater(info['freshness']['invalidated_fingerprint_directories'], 0)
            self.build(root)
        # Every profile is counted/discovered, including future Cargo profiles.
        custom = root / 'target/custom/.fingerprint/pkg'
        custom.mkdir(parents=True)
        (custom / 'fingerprint').write_text('old')
        (self.root / '.gitignore').write_text('/target\n/fixtures/ignored-input\n')
        self.commit = self.commit_files('Declare ignored fixture')
        with self.checkout() as (root, info):
            self.assertEqual(info['status'], 'leased')
        ignored = root / 'fixtures/ignored-input'
        ignored.parent.mkdir()
        ignored.write_text('undeclared build input')
        with self.checkout() as (root, info):
            self.assertIn('fixtures/ignored-input', info['freshness']['undeclared_ignored_inputs'])
            self.assertFalse(custom.exists())

    def test_quota_counts_release_wasm_and_custom_profiles_but_keeps_evidence(self):
        with self.checkout() as (root, info):
            for name in ('release', 'wasm32-unknown-unknown/release', 'custom'):
                path = root / 'target' / name / 'disposable'
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b'x' * 8192)
        evidence = self.directory / 'evidence-1/build-slot.json'
        original = evidence.read_bytes()
        with patch.object(slots, 'MAX_POOL_BYTES', 1), self.checkout() as (root, info):
            self.assertFalse((root / 'target').exists())
            self.assertGreater(info['pool_allocated_bytes'], 1)
        self.assertEqual(evidence.read_bytes(), original)


if __name__ == '__main__':
    unittest.main()
