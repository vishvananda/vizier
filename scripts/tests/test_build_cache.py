from __future__ import annotations

import importlib.util
from contextlib import redirect_stderr, redirect_stdout
import io
from unittest.mock import patch
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import build_cache_guard as guard
import prune_build_cache as pruning
from test_verify import verify
from test_run_rust_tests import runner

SCRIPT = Path(__file__).resolve().parents[1] / "check-build-cache.py"
SPEC = importlib.util.spec_from_file_location("vizier_build_cache", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
build_cache = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = build_cache
SPEC.loader.exec_module(build_cache)


class BuildCacheTests(unittest.TestCase):
    def test_prune_help_and_unknown_arguments_preserve_caches(self) -> None:
        prune_script = SCRIPT.with_name("prune-build-cache.sh")
        for arguments, expected_code in (
            (["--help"], 0),
            (["-h"], 0),
            (["--dry-run", "--json"], 0),
            (["--unexpected"], 2),
        ):
            with self.subTest(arguments=arguments), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                (root / "scripts").mkdir()
                (root / "Cargo.toml").touch()
                copied_script = root / "scripts" / prune_script.name
                shutil.copyfile(prune_script, copied_script)
                for name in ('prune_build_cache.py', 'build_cache_guard.py',
                             'build_cache_processes.py', 'repository_paths.py',
                             'repository_process.py'):
                    shutil.copyfile(SCRIPT.with_name(name), root / 'scripts' / name)
                sentinels = []
                for relative in (*build_cache.MANAGED_CACHE_PATHS, Path("target/release")):
                    cache = root / relative
                    cache.mkdir(parents=True)
                    sentinel = cache / "keep"
                    sentinel.write_text("retained")
                    sentinels.append(sentinel)
                completed = subprocess.run(
                    ["bash", str(copied_script), *arguments],
                    capture_output=True,
                    text=True,
                    timeout=120,
                    check=False,
                )
                self.assertEqual(completed.returncode, expected_code, completed.stderr)
                if '--dry-run' in arguments:
                    self.assertEqual(Path(json.loads(completed.stdout)['root']).resolve(), root.resolve())
                for sentinel in sentinels:
                    self.assertEqual(sentinel.read_text(), "retained")

    def test_healthy_cache_and_disk_pass(self) -> None:
        self.assertEqual(
            build_cache.health_failures(10 * build_cache.GIB, 30 * build_cache.GIB, 100 * build_cache.GIB),
            [],
        )

    def test_oversized_managed_cache_fails(self) -> None:
        failures = build_cache.health_failures(
            21 * build_cache.GIB,
            30 * build_cache.GIB,
            100 * build_cache.GIB,
        )

        self.assertEqual(len(failures), 1)
        self.assertIn("managed Cargo caches", failures[0])

    def test_low_disk_requires_both_absolute_and_fractional_pressure(self) -> None:
        small_disk = build_cache.health_failures(
            1 * build_cache.GIB,
            8 * build_cache.GIB,
            32 * build_cache.GIB,
        )
        pressured_disk = build_cache.health_failures(
            1 * build_cache.GIB,
            8 * build_cache.GIB,
            400 * build_cache.GIB,
        )

        self.assertEqual(small_disk, [])
        self.assertEqual(len(pressured_disk), 1)
        self.assertIn("filesystem has", pressured_disk[0])


class EntrypointTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        (self.root / 'Cargo.toml').touch()
        (self.root / 'target/debug').mkdir(parents=True)
        (self.root / 'target/debug/sentinel').write_text('keep while validating')
        self.output = io.StringIO()
        self.enterContext(redirect_stdout(self.output))
        self.enterContext(redirect_stderr(self.output))

    def assert_owned(self, *_):
        report = pruning.prune(self.root)
        self.assertEqual(report['status'], 'busy', report)
        self.assertEqual(report['busy_lock'], str(self.root / 'target' / guard.USE_LOCK))
        self.assertTrue((self.root / 'target/debug/sentinel').is_file())
        return 0

    def test_verifier_holds_reader_lease_until_execution_returns(self):
        with patch.object(verify, 'ROOT', self.root), \
                patch.object(verify, 'execute_verification', side_effect=self.assert_owned):
            self.assertEqual(verify.main([]), 0)
        self.assertEqual(pruning.prune(self.root)['status'], 'pruned')

    def test_verifier_plan_and_list_do_not_create_reader_locks(self):
        with patch.object(verify, 'ROOT', self.root), \
                patch.object(verify.validation_plan, 'describe', return_value={}), \
                patch.object(verify.cache_guard, 'use', side_effect=AssertionError('read-only invocation took a lease')):
            self.assertEqual(verify.main(['--plan']), 0)
            self.assertEqual(verify.main(['--list']), 0)
        self.assertFalse((self.root / 'target' / guard.USE_LOCK).exists())

    def test_rust_runner_holds_lease_for_compile_and_run_only(self):
        with patch.object(runner, 'ROOT', self.root), \
                patch.object(runner, 'install_termination_handler'), \
                patch.object(runner, 'execute_tests', side_effect=self.assert_owned):
            for flag in ('--compile-only', '--run-only'):
                self.assertEqual(runner.main([flag, str(self.root / 'manifest.json')]), 0)
        self.assertEqual(pruning.prune(self.root)['status'], 'pruned')

    def test_bad_lease_reports_in_turn_error_before_any_verification(self):
        outside = self.root / 'source-keep'
        outside.write_text('source')
        (self.root / 'target' / guard.USE_LOCK).symlink_to(outside)
        with patch.object(verify, 'ROOT', self.root), \
                patch.object(verify, 'execute_verification', side_effect=AssertionError('unowned execution')):
            self.assertEqual(verify.main([]), 2)
        self.assertIn('cannot complete validation safely', self.output.getvalue())
        self.assertEqual(outside.read_text(), 'source')


class PruningSafetyTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve() / 'source'
        self.root.mkdir()
        (self.root / 'Cargo.toml').write_text('[package]\nname="cache_fixture"\nversion="0.1.0"\nedition="2024"\n')
        for relative in (*pruning.MANAGED, 'target/release', 'target/fast',
                         'target/verify', 'target/generated'):
            cache = self.root / relative
            cache.mkdir(parents=True)
            (cache / 'sentinel').write_bytes(b'retained unless managed')


    def test_nested_readers_block_pruning_until_all_readers_finish(self):
        with guard.use(self.root):
            with guard.use(self.root):
                self.assertEqual(pruning.prune(self.root)['status'], 'busy')
            self.assertEqual(pruning.prune(self.root, dry_run=True)['status'], 'busy')
        self.assertEqual(pruning.prune(self.root)['status'], 'pruned')


    def test_cache_symlinks_and_lock_symlinks_cannot_remove_outside_files(self):
        outside = self.root.parent / 'outside'
        outside.mkdir()
        (outside / 'keep').write_text('outside')
        for relative in ('target/debug', 'target'):
            with self.subTest(relative=relative):
                cache = self.root / relative
                saved = cache.with_name(cache.name + '-original')
                cache.rename(saved)
                cache.symlink_to(outside, target_is_directory=True)
                self.assertEqual(pruning.prune(self.root)['status'], 'error')
                self.assertEqual((outside / 'keep').read_text(), 'outside')
                cache.unlink()
                saved.rename(cache)
        lock = self.root / 'target/debug/.cargo-lock'
        lock.symlink_to(outside / 'keep')
        self.assertEqual(pruning.prune(self.root)['status'], 'error')
        self.assertEqual((outside / 'keep').read_text(), 'outside')


    def test_directory_substitution_during_admission_fails_without_following_it(self):
        cache = self.root / 'target/debug'
        moved = cache.with_name('moved')
        outside = self.root.parent / 'outside'
        outside.mkdir()
        (outside / 'keep').write_text('outside')

        def substitute(*_):
            cache.rename(moved)
            cache.symlink_to(outside, target_is_directory=True)
            return []

        with patch.object(pruning, 'consumers', side_effect=substitute):
            report = pruning.prune(self.root)
        self.assertEqual(report['status'], 'error', report)
        self.assertEqual((outside / 'keep').read_text(), 'outside')
        self.assertTrue((moved / 'sentinel').is_file())


    def test_unknown_process_inventory_does_not_allow_cleanup(self):
        with patch.object(pruning, 'consumers', side_effect=ValueError('inventory unavailable')):
            report = pruning.prune(self.root)
        self.assertEqual(report['status'], 'error', report)
        self.assertTrue((self.root / 'target/debug/sentinel').is_file())



if __name__ == "__main__":
    unittest.main()
