"""Bind Cargo-selected program bytes without executing inactive target tools."""

import errno
import re

from card_agent_build_freshness import digest
from rust_cargo_configuration import Configuration, Value, executable


def command_entry(values, root, environment, identify, program):
    if (not isinstance(values, list) or not values
            or any(not isinstance(item, Value) or not isinstance(item.value, str) for item in values)):
        raise ValueError('Cargo target runner needs a nonempty string command')
    entry = program(executable(values[0]), root, environment, identify)
    entry['arguments_sha256'] = digest([item.value for item in values[1:]])
    arguments = {}
    argument_programs = {}
    for index, item in enumerate(values[1:]):
        candidate = root / item.value
        try:
            is_file = candidate.is_file()
        except OSError as error:
            if error.errno not in (errno.ENAMETOOLONG, errno.ENOTDIR):
                raise
            is_file = False  # A long option value is not a filesystem input.
        if is_file:
            resolved = candidate.resolve()
            arguments[str(index)] = {'resolved': str(resolved), 'content': identify(resolved)}
        resolved_program = program(item.value, root, environment, identify)
        if resolved_program.get('kind') != 'absent':
            argument_programs[str(index)] = resolved_program
    # Script arguments are explicit inputs. This is not a closure for imports,
    # response files, arbitrary wrapper behavior or argument directories.
    entry['argument_files'] = arguments
    entry['argument_programs'] = argument_programs
    return entry


def capture(root, environment, identify, program, command=()):
    configuration = Configuration(root, environment, identify, command)
    child_environment = configuration.child_environment(environment)
    selected = configuration.compiler(environment)
    compiler = program(executable(selected), root, child_environment, identify)
    programs = {'selected-rustc': compiler}
    build = configuration.table('build')
    for name in ('rustc', 'rustc-wrapper', 'rustc-workspace-wrapper', 'rustdoc'):
        if name in build:
            value = build[name]
            programs['build.' + name] = (program(executable(value), root, child_environment, identify)
                if isinstance(value, Value) and isinstance(value.value, str)
                else {'kind': 'not-a-program-path'})
    for target, values in configuration.table('target').items():
        if not isinstance(values, dict):
            programs['target.' + target] = {'kind': 'not-a-tool-table'}
            continue
        for name in ('linker', 'runner'):
            if name not in values:
                continue
            value = values[name]
            if name == 'runner':
                if isinstance(value, Value) and isinstance(value.value, str):
                    value = [Value(part, value.base) for part in value.value.split()]
                entry = (command_entry(value, root, child_environment, identify, program)
                    if isinstance(value, list) and value and all(isinstance(item, Value)
                        and isinstance(item.value, str) for item in value)
                    else {'kind': 'not-a-runner-command'})
            else:
                entry = (program(executable(value), root, child_environment, identify)
                    if isinstance(value, Value) and isinstance(value.value, str)
                    else {'kind': 'not-a-program-path'})
            programs[f'target.{target}.{name}'] = entry
    # Include cc-rs target/host spellings and Cargo's target-specific overrides.
    for name, value in child_environment.items():
        native = re.fullmatch(r'(?:(?:HOST|TARGET)_)?(?:CC|CXX|AR|LD)(?:_.+)?', name)
        target = re.fullmatch(r'CARGO_TARGET_.+_(?:LINKER|RUNNER)', name)
        if native or target or name in ('RUSTC', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'RUSTDOC'):
            entry = program(value, root, child_environment, identify)
            if value and ((target and name.endswith('_RUNNER')) or (native and entry.get('kind') == 'absent')):
                entry = command_entry([Value(part, root) for part in value.split()],
                                      root, child_environment, identify, program)
            programs['environment.' + name] = entry
    return {'files': configuration.files, 'child_environment_sha256': digest(child_environment),
            'programs': programs}, compiler.get('path', executable(selected)), child_environment
