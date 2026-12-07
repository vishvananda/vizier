"""Content inventories for resolved Rust dependencies and installed tools.

Keep these separate from source timestamps and Cargo fingerprints: an external
dependency replaced with an old timestamp still changes the build generation.
"""

import json
import os
from pathlib import Path
import shutil
import subprocess

from card_agent_build_freshness import digest
import rust_cargo_configuration
import rust_configured_tools


def command_output(command, root, label, *, environment=None):
    try:
        return subprocess.check_output(command, cwd=root, env=environment, stderr=subprocess.PIPE)
    except subprocess.CalledProcessError as error:
        details = error.stderr.decode(errors='replace').strip()
        raise ValueError(label + f' failed (exit {error.returncode}):\n' + details) from error


def tree(path, identify, ancestors=frozenset()):
    requested = Path(path).absolute()
    root = requested.resolve()
    if not root.exists():
        return {'path': str(requested), 'resolved': str(root), 'kind': 'absent'}
    if not root.is_dir():
        raise ValueError('Rust build input root must be a directory: ' + str(requested))
    if root in ancestors:
        # The enclosing inventory already includes this directory's content.
        return {'path': str(requested), 'resolved': str(root), 'kind': 'directory-reference'}
    ancestors = ancestors | {root}
    entries = {}
    def unreadable(error):
        raise error
    for parent, directories, files in os.walk(root, followlinks=False, onerror=unreadable):
        directory = Path(parent)
        entries[directory.relative_to(root).as_posix() + '/'] = {'kind':'directory',
            'members': sorted(directories + files)}
        for name in directories:
            child = directory / name
            if child.is_symlink():
                entries[child.relative_to(root).as_posix()] = {
                    'kind': 'symlink', 'target': os.readlink(child),
                    'content': tree(child, identify, ancestors)}
        for name in files:
            child = directory / name
            value = identify(child.resolve()) if child.is_symlink() else identify(child)
            if child.is_symlink():
                value = {'kind':'symlink', 'target':os.readlink(child), 'resolved':str(child.resolve()),
                         'content':value}
            entries[child.relative_to(root).as_posix()] = value
    return {'path': str(requested), 'resolved': str(root), 'kind':'directory',
            'sha256': digest(entries), 'entries': entries}


def dependencies(root, identify, *, environment=None, command=()):
    overrides = tuple(part for value in rust_cargo_configuration.overrides(command) for part in ('--config', value))
    command = ('cargo', *overrides, 'metadata', '--locked', '--format-version', '1', '--all-features',
               '--manifest-path', str(root / 'Cargo.toml'))
    value = json.loads(command_output(command, root, 'Rust dependency resolution', environment=environment))
    workspace = set(value['workspace_members'])
    external = {}
    for package in value['packages']:
        directory = Path(package['manifest_path']).parent
        if package['id'] in workspace and directory.is_relative_to(root):
            continue  # The workspace byte inventory already owns these inputs.
        external[package['id']] = {'source': package['source'], 'content':tree(directory, identify)}
    return {'resolved_graph_sha256': digest(value['resolve']), 'packages':external}


def program(name, root, environment, identify):
    # Cargo resolves relative commands and PATH entries from its checkout cwd.
    search = os.pathsep.join(str(root / part) if not Path(part).is_absolute() else part
                             for part in environment.get('PATH', os.defpath).split(os.pathsep))
    command = str(root / name) if os.sep in name and not Path(name).is_absolute() else name
    path = shutil.which(command, path=search)
    if path is None:
        return {'requested_sha256': digest(name), 'kind':'absent'}
    resolved = Path(path).resolve()
    return {'requested_sha256':digest(name), 'path':path, 'resolved':str(resolved), 'content':identify(resolved)}


def toolchain(root, environment, identify, command=()):
    configured, compiler, child_environment = rust_configured_tools.capture(
        root, environment, identify, program, command)
    sysroot = Path(command_output((compiler, '--print', 'sysroot'), root,
                                 'Rust compiler sysroot inspection', environment=child_environment).decode().strip())
    programs = {name:program(name, root, child_environment, identify) for name in ('cargo', 'rustc', 'cc', 'c++', 'ar', 'ld')}
    for key in ('RUSTC', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'RUSTDOC', 'CC', 'CXX', 'AR', 'LD'):
        if environment.get(key):
            programs[key] = program(environment[key], root, child_environment, identify)
    return {'sysroot':str(sysroot), 'binaries':tree(sysroot / 'bin', identify),
            'libraries':tree(sysroot / 'lib', identify), 'programs':programs, 'configured':configured}


def capture(root, environment, identify, command=()):
    return {'dependencies':dependencies(root, identify, environment=environment, command=command),
            'toolchain':toolchain(root, environment, identify, command)}


def target_directory(root):
    target = Path(os.environ.get('CARGO_TARGET_DIR', str(root / 'target')))
    target = target if target.is_absolute() else root / target
    if target == root or not target.is_relative_to(root) or target.resolve() != target:
        raise ValueError('Rust executable generations need a private target inside the checkout: ' + str(target))
    return target


def generated(root, directories, identify):
    target = target_directory(root)
    roots = {root / 'target/generated', *map(Path, directories)}
    for path in roots:
        if (not path.is_absolute() or path.resolve() != path
                or not (path.is_relative_to(target) or path == root / 'target/generated')):
            raise ValueError('Rust generated inputs must belong to the checkout target: ' + str(path))
    return {str(path):tree(path, identify) for path in sorted(roots)}
