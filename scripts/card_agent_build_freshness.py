"""Make content changes visible to Cargo without discarding unchanged packages.

This does not certify an executable or skip Cargo. A fixed checkout still runs
each requested build; changed tracked inputs are newer than retained fingerprints.
Unknown build inputs and changed build configuration invalidate fingerprints.
"""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

import release_binding
from card_agent_process import git
import card_agent_review as review
from card_agent_review import digest


CONTRACT = 'card-build-freshness-v1'
BUILD_ROOTS = ('crates', 'proto', 'fixtures', 'compliance', '.cargo')
ENVIRONMENT = ('CC', 'CXX', 'AR', 'LD', 'CFLAGS', 'CXXFLAGS', 'LDFLAGS', 'PATH',
               'HOME', 'PKG_CONFIG_PATH', 'SDKROOT', 'MACOSX_DEPLOYMENT_TARGET')


def configuration_files(root, environment):
    inputs = {}
    for directory in (root, *root.parents):
        for name in ('config', 'config.toml'):
            path = directory / '.cargo' / name
            inputs[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None
    cargo_home = Path(environment.get('CARGO_HOME', str(Path(environment.get('HOME', str(Path.home()))) / '.cargo')))
    for name in ('config', 'config.toml'):
        path = cargo_home / name
        inputs[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None
    return inputs


def compatible_configuration(source, target, environment):
    def present(root):
        return sorted((path.replace(str(root) + '/', '<checkout>/'), value)
                      for path, value in configuration_files(root, environment).items() if value is not None)
    return present(source) == present(target)


def configuration(root, environment):
    """Hash values, including credentials in Cargo configuration, without logging them."""
    env = {key: hashlib.sha256(value.encode()).hexdigest() for key, value in environment.items()
           if key in ENVIRONMENT or key.startswith(('CARGO_', 'RUST', 'DEP_', 'TARGET_', 'HOST_'))}
    versions = [subprocess.check_output(command, cwd=root, env=environment, stderr=subprocess.PIPE).decode()
                for command in (('rustc', '-vV'), ('cargo', '-V'))]
    return {'configuration_files': configuration_files(root, environment), 'environment': env, 'tool_versions': versions}


def snapshot(root):
    identity = release_binding.source(root)
    files = {}
    for row in git(root, 'ls-tree', '-r', '-z', '--full-tree', 'HEAD', text=False, strip=False).split(b'\0'):
        if row:
            header, name = row.split(b'\t', 1)
            mode, _, blob = header.decode().split()
            files[os.fsdecode(name)] = [mode, blob]
    return {'source': identity, 'files': files}


def fingerprints(target):
    """Include custom profiles, WASM and nested lint/minimal target directories."""
    if not target.exists():
        return []
    if target.resolve() != target:
        raise ValueError('stable build target cannot use a symlink')
    result = []
    for parent, directories, _ in os.walk(target, followlinks=False):
        path = Path(parent)
        if path == target / 'verify' and 'rust-executables' in directories:
            # Private executable evidence is not a Cargo profile. A damaged
            # object index must not obstruct the runner's private-copy fallback.
            directories.remove('rust-executables')
        if any((path / name).is_symlink() for name in directories):
            raise ValueError('stable Cargo profiles cannot contain directory symlinks')
        if '.fingerprint' in directories:
            result.append(path / '.fingerprint')
            directories.remove('.fingerprint')
    return result


def prepare(root, previous, environment, *, extra_configuration=None):
    old_files = previous.get('files', {}) if previous else {}
    if (not isinstance(old_files, dict) or any(not isinstance(name, str) or not name
            or Path(name).is_absolute() or '..' in Path(name).parts or '\0' in name
            for name in old_files)):
        raise ValueError('prior build input inventory contains an invalid repository path')
    current = snapshot(root)
    current['configuration'] = configuration(root, environment)
    if extra_configuration is not None:
        current['configuration']['external_inputs'] = extra_configuration
    paths = fingerprints(root / 'target')
    ignored = [name for name in git(root, 'ls-files', '--others', '--ignored', '--exclude-standard', '-z', '--', *BUILD_ROOTS, text=False, strip=False).decode().split('\0') if name
               and not (name.endswith('.pyc') and '__pycache__' in Path(name).parts)]
    same_context = (previous and previous.get('contract') == CONTRACT
                    and previous.get('configuration') == current['configuration'])
    now = time.time_ns()
    newest = max((path.stat().st_mtime_ns for directory in paths for path in directory.rglob('*')
                  if path.is_file()), default=0)
    invalidate = not same_context or bool(ignored) or newest > now
    if invalidate:
        for path in paths:
            shutil.rmtree(path)
    changed = sorted(name for name in set(old_files) | set(current['files'])
                     if old_files.get(name) != current['files'].get(name))
    # Cargo discovers the actual dependency closure. We only correct freshness
    # for changed content, including old-mtime replacements and directory scans.
    stamp = max(now, newest if not invalidate else 0) + 1_000_000
    timestamp_changes(root, changed, stamp)
    current['contract'] = CONTRACT
    return current, {'changed_paths': changed, 'invalidated_fingerprint_directories': len(paths) if invalidate else 0,
                     'reason': 'new build context, undeclared ignored input, or future fingerprint' if invalidate
                               else 'same build context; retain unchanged Cargo package fingerprints',
                     'undeclared_ignored_inputs': ignored, 'computation_reuse': False}


def timestamp_changes(root, changed, stamp):
    """Share old-mtime protection between fixed checkouts and local test rebuilds."""
    directories = set()
    for name in changed:
        if not name or Path(name).is_absolute() or '..' in Path(name).parts or '\0' in name:
            raise ValueError('changed build input must be a repository path')
        path = root / name
        if path.resolve() != path:
            raise ValueError('changed build input must not traverse a symlink: ' + name)
        if path.suffix == '.py':
            bytecode = path.parent / '__pycache__'
            if bytecode.exists() or bytecode.is_symlink():
                if bytecode.resolve() != bytecode:
                    raise ValueError('cached Python helper directory must not use a symlink')
                shutil.rmtree(bytecode)
        if path.is_file():
            os.utime(path, ns=(path.stat().st_atime_ns, stamp))
        directories.update(parent for parent in path.parents if parent == root or parent.is_relative_to(root))
    for path in directories:
        if path.is_dir():
            os.utime(path, ns=(path.stat().st_atime_ns, stamp))
