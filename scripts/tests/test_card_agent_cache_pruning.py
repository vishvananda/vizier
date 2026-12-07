"""Exercise cleanup against real readers, Cargo ownership and path substitution."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import card_agent_cache_guard as guard
import card_agent_cache_processes as processes
import card_agent_prune_cache as pruning


def stop(child):
    if child.poll() is None:
        child.terminate()
    child.communicate(timeout=10)


@contextmanager
def reader(code, *arguments):
    child = subprocess.Popen([sys.executable, '-c', code, *map(str, arguments)],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        if not select.select([child.stdout], [], [], 10)[0] or child.stdout.readline() != b'ready\n':
            raise AssertionError('fixture reader did not become ready')
        yield child
    finally:
        stop(child)


def inventory(root):
    return {str(path.relative_to(root)): (path.lstat().st_ino,
            path.read_bytes() if path.is_file() and not path.is_symlink() else None)
            for path in root.rglob('*')}


class PruningTests(unittest.TestCase):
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

    def test_prune_preserves_evidence_source_and_original_lock_inodes(self):
        locks = []
        for relative in ('target/debug', 'target/verify-checks/debug', 'target/verify-minimal/debug'):
            profile = self.root / relative
            profile.mkdir(parents=True, exist_ok=True)
            lock = profile / '.cargo-lock'
            lock.write_bytes(b'original')
            locks.append((lock, lock.stat().st_ino))
            (profile / 'deps').mkdir()
            (profile / 'deps/old-object').write_bytes(b'x' * 8192)
        outside = self.root.parent / 'outside'
        outside.mkdir()
        (outside / 'keep').write_bytes(b'outside')
        (self.root / 'target/debug/alias').symlink_to(outside, target_is_directory=True)
        before = inventory(self.root)
        with patch.object(pruning.shutil, 'disk_usage', return_value=shutil._ntuple_diskusage(100, 50, 50)):
            report = pruning.prune(self.root)
        self.assertEqual(report['status'], 'pruned', report)
        self.assertGreater(report['allocated_before_bytes'], report['allocated_after_bytes'])
        self.assertEqual(report['filesystem_free_before_bytes'], report['filesystem_free_after_bytes'])
        for lock, inode in locks:
            self.assertEqual((lock.stat().st_ino, lock.read_bytes()), (inode, b'original'))
        for path in self.root.rglob('*'):
            relative = str(path.relative_to(self.root))
            if not any(relative == managed or relative.startswith(managed + '/') for managed in pruning.MANAGED):
                if relative in before and path.is_file():
                    self.assertEqual(path.read_bytes(), before[relative][1])
        for relative in pruning.MANAGED:
            self.assertFalse((self.root / relative / 'sentinel').exists())
        self.assertEqual((outside / 'keep').read_bytes(), b'outside')

    def test_dry_run_and_help_do_not_create_lock_files_or_bytecode(self):
        scripts = self.root / 'scripts'
        scripts.mkdir()
        for name in ('prune-build-cache.sh', 'card_agent_prune_cache.py',
                     'card_agent_cache_guard.py', 'card_agent_cache_processes.py',
                     'card_agent_paths.py', 'card_agent_process.py'):
            shutil.copyfile(pruning.ROOT / 'scripts' / name, scripts / name)
        before = inventory(self.root)
        for arguments, expected in ((['--dry-run', '--json'], 0), (['--help'], 0), (['--unknown'], 2)):
            result = subprocess.run(['bash', str(scripts / 'prune-build-cache.sh'), *arguments],
                                    capture_output=True, text=True, timeout=40)
            self.assertEqual(result.returncode, expected, result.stderr or result.stdout)
            if '--dry-run' in arguments:
                self.assertEqual(Path(json.loads(result.stdout)['root']).resolve(), self.root)
            self.assertEqual(inventory(self.root), before)

    def test_existing_cargo_lock_prevents_cleanup_without_replacing_inode(self):
        lock = self.root / 'target/debug/.cargo-lock'
        with guard.lock(lock, exclusive=True):
            before = inventory(self.root)
            for dry_run in (True, False):
                report = pruning.prune(self.root, dry_run=dry_run)
                self.assertEqual(report['status'], 'busy', report)
                self.assertEqual(report['busy_lock'], str(lock))
                self.assertEqual(lock.stat().st_ino, before['target/debug/.cargo-lock'][0])
                self.assertEqual((self.root / 'target/debug/sentinel').read_bytes(), b'retained unless managed')

    def test_nested_readers_block_pruning_until_all_readers_finish(self):
        with guard.use(self.root):
            with guard.use(self.root):
                self.assertEqual(pruning.prune(self.root)['status'], 'busy')
            self.assertEqual(pruning.prune(self.root, dry_run=True)['status'], 'busy')
        self.assertEqual(pruning.prune(self.root)['status'], 'pruned')

    def test_new_reader_waits_for_pruner_and_then_can_continue(self):
        code = ('import sys; sys.path.insert(0,sys.argv[1]); import card_agent_cache_guard as g; '
                'print("ready",flush=True);\nwith g.use(sys.argv[2]): print("acquired",flush=True)')
        with reader(code, pruning.ROOT / 'scripts', self.root) as child:
            self.assertEqual(child.stdout.readline(), b'acquired\n')
        # Hold the exclusive guard before starting another reader. The ready marker
        # is outside its lease, so the absence of acquired proves it is waiting.
        with guard.lock(self.root / 'target' / guard.USE_LOCK, exclusive=True):
            child = subprocess.Popen([sys.executable, '-c', code, str(pruning.ROOT / 'scripts'), str(self.root)],
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            self.addCleanup(stop, child)
            self.assertTrue(select.select([child.stdout], [], [], 10)[0])
            self.assertEqual(child.stdout.readline(), b'ready\n')
            self.assertFalse(select.select([child.stdout], [], [], 0.2)[0])
            self.assertIsNone(child.poll())
        output, error = child.communicate(timeout=10)
        self.assertEqual((child.returncode, output), (0, b'acquired\n'))
        self.assertIn(b'Waiting for build cache cleanup lock:', error)

    def test_open_cache_file_blocks_cleanup_and_reports_owner(self):
        sentinel = self.root / 'target/debug/sentinel'
        code = 'import sys; f=open(sys.argv[1],"rb"); print("ready",flush=True); sys.stdin.read()'
        with reader(code, sentinel) as child:
            report = pruning.prune(self.root)
            self.assertEqual(report['status'], 'busy', report)
            self.assertIn({'pid': child.pid, 'path': str(sentinel)}, report['active_files'])
            self.assertIsNone(child.poll())
            self.assertTrue(sentinel.is_file())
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

    def test_retained_slot_and_missing_or_malformed_lease_refuse_cleanup(self):
        root = self.root.parent / 'worktree'
        self.root.rename(root)
        lease = root.parent / 'lease.json'
        for value in ({'contract': 'card-validation-slot-v1', 'phase': 'running'}, [], {'phase': 'released'}):
            lease.write_text(json.dumps(value))
            self.assertEqual(pruning.prune(root)['status'], 'error')
            self.assertTrue((root / 'target/debug/sentinel').is_file())
        lease.unlink()
        self.assertEqual(pruning.prune(root)['status'], 'error')
        lease.write_text(json.dumps({'contract': 'card-validation-slot-v1', 'phase': 'released',
                                     'stopped': True, 'clean_source': True}))
        with guard.lock(root.parent / 'slot.lock', exclusive=True):
            self.assertEqual(pruning.prune(root)['status'], 'busy')
        self.assertEqual(pruning.prune(root)['status'], 'pruned')

    def test_cargo_waits_on_original_inode_and_rebuilds_after_cleanup(self):
        source = self.root / 'src'
        source.mkdir()
        (source / 'main.rs').write_text('fn main() { println!("before"); }\n')
        command = ['cargo', 'build', '--offline', '--color', 'never', '--target-dir', str(self.root / 'target')]
        result = subprocess.run(command, cwd=self.root, capture_output=True, text=True, timeout=45)
        self.assertEqual(result.returncode, 0, result.stderr)
        lock = self.root / 'target/debug/.cargo-lock'
        inode = lock.stat().st_ino
        (source / 'main.rs').write_text('fn main() { println!("after"); }\n')
        original = pruning.remove_contents
        children = []
        with tempfile.TemporaryFile() as log:
            def start_waiting_cargo(descriptor, path, preserved):
                if not children:
                    child = subprocess.Popen(command, cwd=self.root, stdout=log, stderr=log)
                    children.append(child)
                    self.addCleanup(stop, child)
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        output = os.pread(log.fileno(), 10000, 0)
                        if b'Blocking waiting for file lock' in output:
                            break
                        self.assertIsNone(child.poll(), output)
                        time.sleep(0.02)
                    else:
                        self.fail('Cargo did not wait on its existing cache lock: ' + repr(output))
                    self.assertEqual(lock.stat().st_ino, inode)
                original(descriptor, path, preserved)

            with patch.object(pruning, 'remove_contents', side_effect=start_waiting_cargo):
                report = pruning.prune(self.root)
            self.assertEqual(report['status'], 'pruned', report)
            children[0].wait(timeout=45)
            self.assertEqual(children[0].returncode, 0, os.pread(log.fileno(), 10000, 0))
        self.assertEqual(lock.stat().st_ino, inode)
        result = subprocess.run([str(self.root / 'target/debug/cache_fixture')], capture_output=True, timeout=10)
        self.assertEqual((result.returncode, result.stdout), (0, b'after\n'))


class ProcessInventoryTests(unittest.TestCase):
    def test_linux_inventory_includes_open_and_mapped_files_and_ignores_vanished_processes(self):
        with tempfile.TemporaryDirectory() as directory:
            proc = Path(directory)
            live = proc / '87654'
            (live / 'fd').mkdir(parents=True)
            (live / 'cwd').symlink_to('/cache/working')
            (live / 'exe').symlink_to('/cache/executable')
            (live / 'fd/3').symlink_to('/cache/open file (deleted)')
            (live / 'maps').write_text('0001-0002 r-xp 0000 01:02 3 /cache/mapped file\n')
            (live / 'status').write_text('State:\tS (sleeping)\n')
            (proc / '87655').mkdir()  # Disappeared while listing its descriptors.
            (proc / str(os.getpid())).mkdir()
            (proc / 'nonprocess').mkdir()
            with patch.object(processes, 'Path', return_value=proc):
                self.assertEqual(set(processes.linux_files()), {
                    (87654, '/cache/working'), (87654, '/cache/executable'),
                    (87654, '/cache/open file'), (87654, '/cache/mapped file')})
                with patch.object(processes.os, 'readlink', side_effect=PermissionError('cannot inspect')):
                    with self.assertRaises(PermissionError):
                        list(processes.linux_files())

    def test_linux_unreadable_zombie_is_released_but_live_process_blocks_cleanup(self):
        with tempfile.TemporaryDirectory() as directory:
            proc = Path(directory)
            process = proc / '87654'
            (process / 'fd').mkdir(parents=True)
            original = Path.iterdir

            def entries(path):
                if path == process / 'fd':
                    raise PermissionError('process descriptors are inaccessible')
                return original(path)

            with patch.object(processes, 'Path', return_value=proc), \
                    patch.object(Path, 'iterdir', autospec=True, side_effect=entries):
                for state in ('Z (zombie)', 'S (sleeping)', '? (unknown)'):
                    with self.subTest(state=state):
                        (process / 'status').write_text('State:\t' + state + '\n')
                        if state.startswith('Z'):
                            self.assertEqual(list(processes.linux_files()), [])
                        else:
                            with self.assertRaises(PermissionError):
                                list(processes.linux_files())

    def test_lsof_names_spaces_newlines_and_held_locks(self):
        records = (b'p87654\0\nn/cache/a file\0\nn/cache/line\nbreak\0\nn/cache/.cargo-lock\0'
                   b'\nn/unrelated/file\0\np87655\0\nn/cache/again\0\n')
        result = subprocess.CompletedProcess([], 0, records, b'')
        with patch.object(processes.platform, 'system', return_value='Darwin'), \
                patch.object(processes.subprocess, 'run', return_value=result):
            self.assertEqual(processes.consumers(['/cache'], ['/cache/.cargo-lock']), [
                {'pid': 87654, 'path': '/cache/a file'}, {'pid': 87654, 'path': '/cache/line\nbreak'},
                {'pid': 87655, 'path': '/cache/again'}])

    def test_unreadable_linux_inventory_uses_scoped_noninteractive_helper(self):
        rows = [{'pid': 87654, 'path': '/cache/open'},
                {'pid': 87654, 'path': '/cache/.cargo-lock'},
                {'pid': 87654, 'path': '/unrelated/file'},
                {'pid': os.getpid(), 'path': '/cache'}]
        result = subprocess.CompletedProcess([], 0, json.dumps(rows), '')
        with patch.object(processes.platform, 'system', return_value='Linux'), \
                patch.object(processes, 'linux_files', side_effect=PermissionError('protected process')), \
                patch.object(processes.subprocess, 'run', return_value=result) as command:
            self.assertEqual(processes.consumers(['/cache'], ['/cache/.cargo-lock']),
                             [{'pid': 87654, 'path': '/cache/open'}])
        arguments = command.call_args.args[0]
        self.assertEqual(arguments[:3], ('sudo', '-n', '--'))
        self.assertIn('-I', arguments)
        self.assertEqual(arguments[-3:], ('--user', str(os.getuid()), '/cache'))

    def test_failed_privileged_inventory_never_becomes_empty(self):
        result = subprocess.CompletedProcess([], 1, '', 'sudo access unavailable')
        with patch.object(processes.platform, 'system', return_value='Linux'), \
                patch.object(processes, 'linux_files', side_effect=PermissionError('protected process')), \
                patch.object(processes.subprocess, 'run', return_value=result):
            with self.assertRaisesRegex(ValueError, 'no cache is removed'):
                processes.consumers(['/cache'])

    def test_lsof_error_does_not_become_empty_inventory(self):
        result = subprocess.CompletedProcess([], 1, b'', b'permission denied')
        with patch.object(processes.subprocess, 'run', return_value=result):
            with self.assertRaisesRegex(ValueError, 'cannot inspect'):
                list(processes.lsof_files())


if __name__ == '__main__':
    unittest.main()
