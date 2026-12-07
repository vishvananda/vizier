"""Read current-user cache consumers without reporting unrelated process data."""

import argparse
import json
import os
from pathlib import Path
import platform
import subprocess
import sys


def linux_files(user=None):
    user = os.getuid() if user is None else user
    for process in Path('/proc').iterdir():
        if not process.name.isdecimal() or int(process.name) == os.getpid():
            continue
        try:
            if process.stat().st_uid != user:
                continue
            links = [process / 'cwd', process / 'exe', *(process / 'fd').iterdir()]
            for link in links:
                try:
                    yield int(process.name), os.readlink(link).removesuffix(' (deleted)')
                except FileNotFoundError:
                    pass
            for line in (process / 'maps').read_text().splitlines():
                fields = line.split(maxsplit=5)
                if len(fields) == 6 and fields[5].startswith('/'):
                    yield int(process.name), fields[5].removesuffix(' (deleted)')
        except (FileNotFoundError, ProcessLookupError):
            pass
        except PermissionError:
            # Linux can expose a same-user zombie's directory while its fd/maps
            # entries are root-owned. Its descriptors and mappings are gone;
            # a live unreadable process still prevents cleanup.
            try:
                status = (process / 'status').read_text()
            except (FileNotFoundError, ProcessLookupError):
                continue
            if not any(line.split()[:2] == ['State:', 'Z'] for line in status.splitlines()):
                raise


def lsof_files():
    result = subprocess.run(('lsof', '-nP', '-a', '-u', str(os.getuid()), '-F0pn'),
                            capture_output=True, timeout=30)
    if result.returncode not in (0, 1) or result.stderr:
        raise ValueError('cannot inspect open cache files with lsof; no cache is removed')
    pid = None
    for field in result.stdout.split(b'\0'):
        field = field.lstrip(b'\n')
        if field.startswith(b'p'):
            if not field[1:].isdigit():
                raise ValueError('malformed cache process inventory')
            pid = int(field[1:])
        elif field.startswith(b'n') and pid is not None and pid != os.getpid():
            yield pid, os.fsdecode(field[1:])


def selected(files, roots, held_locks=()):
    roots = tuple(map(str, roots))
    held = set(map(str, held_locks))
    return [{'pid': pid, 'path': path} for pid, path in sorted({(pid, path) for pid, path in files
        if path not in held and any(path == root or path.startswith(root + os.sep) for root in roots)})]


def privileged_linux_inventory(roots, held_locks):
    """Use existing noninteractive sudo only to read our user's process files."""
    command = ('sudo', '-n', '--', sys.executable, '-I', str(Path(__file__).resolve()),
               '--user', str(os.getuid()), *map(str, roots))
    result = subprocess.run(command, capture_output=True, text=True, timeout=30)
    if result.returncode:
        raise ValueError('cannot inspect a live Linux cache consumer; read-only process inventory '
                         'requires existing noninteractive sudo access; no cache is removed: '
                         + result.stderr.strip())
    rows = json.loads(result.stdout)
    if (not isinstance(rows, list) or any(not isinstance(row, dict) or set(row) != {'pid', 'path'}
            or type(row['pid']) is not int or row['pid'] <= 0 or not isinstance(row['path'], str)
            for row in rows)):
        raise ValueError('invalid privileged cache process inventory; no cache is removed')
    # The helper has a different PID; the pruning process itself holds directory
    # descriptors and the ownership locks, so exclude it just as linux_files does.
    return selected(((row['pid'], row['path']) for row in rows if row['pid'] != os.getpid()),
                    roots, held_locks)


def consumers(roots, held_locks=()):
    roots, held_locks = tuple(roots), tuple(held_locks)
    if platform.system() != 'Linux':
        return selected(lsof_files(), roots, held_locks)
    try:
        return selected(linux_files(), roots, held_locks)
    except PermissionError:
        return privileged_linux_inventory(roots, held_locks)


def main():
    parser = argparse.ArgumentParser(description='Read cache consumers for the invoking user; never delete files.')
    parser.add_argument('--user', required=True, type=int)
    parser.add_argument('roots', nargs='+')
    args = parser.parse_args()
    caller = int(os.environ.get('SUDO_UID', str(os.getuid())))
    if args.user != caller or any(not Path(root).is_absolute() for root in args.roots):
        parser.error('inventory requires the invoking user and absolute cache roots')
    print(json.dumps(selected(linux_files(args.user), args.roots)))


if __name__ == '__main__':
    main()
