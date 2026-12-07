"""Prune this checkout's idle Cargo caches while retaining ownership locks."""

import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import time

import card_agent_cache_guard as guard
from card_agent_cache_processes import consumers
from card_agent_paths import ROOT

MANAGED = ('target/debug', 'target/verify-checks', 'target/verify-minimal')


def size(path):
    return int(subprocess.check_output(('du', '-sk', str(path)), timeout=30).split()[0]) * 1024


def roots(root):
    if root == Path('/') or not (root / 'Cargo.toml').is_file():
        raise ValueError('refusing to prune outside a repository root')
    result = []
    for relative in MANAGED:
        path = root / relative
        if path.resolve() != path:
            raise ValueError('refusing to follow cache symlink: ' + str(path))
        if path.exists():
            if not path.is_dir() or path.stat().st_uid != os.getuid():
                raise ValueError('cache must be a directory owned by this user: ' + str(path))
            result.append(path)
    return result


def cargo_locks(paths):
    def unreadable(error):
        raise error

    locks = set()
    for root in paths:
        profile = root if root.name == 'debug' else root / 'debug'
        if profile.is_dir():
            locks.add(profile / '.cargo-lock')
        for parent, directories, files in os.walk(root, followlinks=False, onerror=unreadable):
            if '.cargo-lock' in files or '.cargo-lock' in directories:
                locks.add(Path(parent) / '.cargo-lock')
    return sorted(locks)


def is_slot(root):
    return root.name == 'worktree' and any(
        (root.parent / name).exists() or (root.parent / name).is_symlink()
        for name in ('lease.json', 'slot.lock'))


def check_slot(root):
    if not is_slot(root):
        return
    lease = root.parent / 'lease.json'
    if lease.is_symlink() or not lease.is_file():
        raise ValueError('cache slot ownership is not a regular record')
    value = json.loads(lease.read_text())
    if (not isinstance(value, dict) or value.get('contract') != 'card-validation-slot-v1'
            or value.get('phase') != 'released' or value.get('stopped') is not True
            or value.get('clean_source') is not True):
        raise ValueError('cache slot ownership is retained; recover its original owner before pruning')


def remove_contents(descriptor, path, preserved):
    """Keep lock files and their ancestors; never follow child links."""
    for name in os.listdir(descriptor):
        child = path / name
        if child in preserved:
            continue
        mode = os.stat(name, dir_fd=descriptor, follow_symlinks=False).st_mode
        if stat.S_ISDIR(mode):
            if any(child in lock.parents for lock in preserved):
                nested = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=descriptor)
                try:
                    remove_contents(nested, child, preserved)
                finally:
                    os.close(nested)
            else:
                shutil.rmtree(name, dir_fd=descriptor)
        else:
            os.unlink(name, dir_fd=descriptor)


def prune(root=ROOT, *, dry_run=False):
    root = Path(root).absolute()
    started = time.monotonic()
    report = {'root': str(root), 'dry_run': dry_run, 'status': 'pending', 'removed': [],
              'preserved': ['target/release', 'target/fast', 'target/verify', 'target/generated',
                            'Cargo and check lock files'], 'execution_rechecks_ownership': True}
    try:
        paths = roots(root)
        report['filesystem_free_before_bytes'] = shutil.disk_usage(root).free
        report['allocated_before_bytes'] = sum(size(path) for path in paths)
        report['profiles'] = list(map(str, paths))
        if not paths:
            report['status'] = 'nothing-to-prune'
            return report
        cargo = cargo_locks(paths)
        report['cargo_locks'] = list(map(str, cargo))
        if not shutil.rmtree.avoids_symlink_attacks:
            raise ValueError('this Python lacks descriptor-safe cache deletion')
        with ExitStack() as stack:
            locks = {}
            directories = {}
            for path in paths:
                descriptor = guard.open_directory(path)
                stack.callback(os.close, descriptor)
                directories[path] = descriptor
            if is_slot(root):
                slot_lock = root.parent / 'slot.lock'
                locks[slot_lock] = stack.enter_context(guard.lock(slot_lock, exclusive=True, create=not dry_run))
            check_slot(root)
            targets = [root / 'target', *[path for path in paths if path.name != 'debug']]
            for target in targets:
                for name in (guard.USE_LOCK, '.card-agent-check.lock'):
                    path = target / name
                    locks[path] = stack.enter_context(guard.lock(path, exclusive=True, create=not dry_run))
            for path in cargo:
                locks[path] = stack.enter_context(guard.lock(path, exclusive=True, create=not dry_run))
            if cargo_locks(paths) != cargo:
                raise ValueError('Cargo cache layout changed during cleanup admission; rerun the plan')
            report['active_files'] = consumers(paths, locks)
            if report['active_files']:
                report['status'] = 'busy'
                return report
            if dry_run:
                report['status'] = 'planned'
                return report
            for path, descriptor in locks.items():
                guard.same_lock(path, descriptor)
            for path in paths:
                observed, held = path.lstat(), os.fstat(directories[path])
                if (observed.st_dev, observed.st_ino) != (held.st_dev, held.st_ino):
                    raise ValueError('Cargo cache directory changed during cleanup: ' + str(path))
                remove_contents(directories[path], path, set(locks))
                report['removed'].append(str(path))
            report['allocated_after_bytes'] = sum(size(path) for path in paths)
            report['status'] = 'pruned'
    except guard.Busy as error:
        report.update(status='busy', busy_lock=error.path, reason=str(error))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report.update(status='error', reason=str(error))
    finally:
        report['elapsed_seconds'] = time.monotonic() - started
        try:
            report['filesystem_free_after_bytes'] = shutil.disk_usage(root).free
        except OSError:
            report['filesystem_free_after_bytes'] = None
    return report


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--dry-run', action='store_true', help='inspect paths and active consumers without changing files')
    parser.add_argument('--json', action='store_true', help='print complete structured cleanup evidence')
    args = parser.parse_args(arguments)
    report = prune(dry_run=args.dry_run)
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print('Build cache cleanup: ' + report['status'])
        if report.get('reason'):
            print(report['reason'])
        for path in report.get('profiles', []):
            print('Managed cache: ' + path)
        if 'allocated_before_bytes' in report:
            print(f"Allocated managed cache: {report['allocated_before_bytes'] / 1024**3:.2f} GiB")
        for item in report.get('active_files', []):
            print(f"Active cache consumer PID {item['pid']}: {item['path']}")
        if report['status'] == 'pruned':
            reclaimed = report['allocated_before_bytes'] - report['allocated_after_bytes']
            after = report['filesystem_free_after_bytes']
            delta = 'unavailable' if after is None else f"{(after - report['filesystem_free_before_bytes']) / 1024**3:+.2f} GiB"
            print(f'Removed {reclaimed / 1024**3:.2f} GiB allocated cache data; filesystem free-space change {delta}.')
        print('Preserved release artifacts, verification evidence and original lock files.')
        if report['status'] in ('busy', 'error'):
            print('Inspect the reported owner or error, then rerun --dry-run; no active process is stopped.')
    return 0 if report['status'] in ('pruned', 'planned', 'nothing-to-prune') else 75


if __name__ == '__main__':
    raise SystemExit(main())
