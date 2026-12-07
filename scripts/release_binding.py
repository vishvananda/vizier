"""Bind validation to actual committed source.

The binding is evidence for one owned validation operation. It is not a
reusable certificate: no caller can import a JSON 'passed' result.
"""

import hashlib
import os
from pathlib import Path
import stat
import subprocess
import card_agent_review as review


def regular(root, name):
    path = root / name
    if not path.is_relative_to(root) or '..' in Path(name).parts:
        raise ValueError('release input escapes the worktree: ' + name)
    for parent in (path, *path.parents):
        if parent == root:
            break
        if parent.is_symlink():
            raise ValueError('release input must not use a symlink: ' + name)
    if not stat.S_ISREG(path.stat().st_mode):
        raise ValueError('release input must be a regular file: ' + name)
    return path


def source(root):
    def git(*args):
        return subprocess.check_output(('git', *args), cwd=root)
    if git('status', '--porcelain', '--untracked-files=all').strip():
        raise ValueError('release requires clean committed source; commit or isolate the changes first')
    commit = git('rev-parse', '--verify', 'HEAD^{commit}').decode().strip()
    tree = git('rev-parse', 'HEAD^{tree}').decode().strip()
    algorithm = git('rev-parse', '--show-object-format').decode().strip()
    records = []
    for row in git('ls-tree', '-r', '-z', '--full-tree', 'HEAD').split(b'\0'):
        if not row:
            continue
        header, encoded = row.split(b'\t', 1)
        mode, kind, expected = header.decode().split()
        name = os.fsdecode(encoded)
        if kind != 'blob' or mode not in ('100644', '100755'):
            raise ValueError('release source needs an audited regular-file closure: ' + name)
        path = regular(root, name)
        data = path.read_bytes()
        actual = hashlib.new(algorithm, b'blob ' + str(len(data)).encode() + b'\0' + data).hexdigest()
        executable = bool(path.stat().st_mode & stat.S_IXUSR)
        if actual != expected or executable != (mode == '100755'):
            raise ValueError('release source differs from HEAD (including hidden index flags): ' + name)
        records.append([name, mode, hashlib.sha256(data).hexdigest()])
    return {'commit': commit, 'tree': tree, 'files': len(records), 'sha256': review.digest(records)}
