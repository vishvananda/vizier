"""Load Cargo tool settings with their defining paths and complete include bytes.

Cargo remains the authority for building. This inventory conservatively binds
configured target tools even when a target selector is inactive.
"""

from dataclasses import dataclass
import hashlib
import os
from pathlib import Path
import stat
import tomllib


@dataclass(frozen=True)
class Value:
    value: object
    base: Path


def located(value, base):
    if isinstance(value, dict):
        return {key: located(item, base) for key, item in value.items()}
    if isinstance(value, list):
        return [located(item, base) for item in value]
    return Value(value, base)


def merge(old, new):
    if isinstance(old, dict) and isinstance(new, dict):
        result = dict(old)
        for key, value in new.items():
            result[key] = merge(result[key], value) if key in result else value
        return result
    if isinstance(old, list) and isinstance(new, list):
        return old + new
    if (not isinstance(old, Value) or not isinstance(new, Value)
            or type(old.value) is not type(new.value)):
        raise ValueError('Cargo configuration changes a setting type; repair the named config files')
    return new


def overrides(command):
    result = []
    arguments = iter(command)
    for argument in arguments:
        if argument == '--':
            break
        if argument == '--config':
            try:
                result.append(next(arguments))
            except StopIteration:
                raise ValueError('Cargo --config needs a value or file') from None
        elif argument.startswith('--config='):
            result.append(argument.partition('=')[2])
    return result


def read_file(path, identify):
    resolved = path.resolve()
    before = identify(resolved)
    if before['kind'] == 'absent':
        return None, {'resolved': str(resolved), 'content': before}
    descriptor = os.open(resolved, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(descriptor, 'rb') as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise ValueError('Cargo configuration must be a regular file: ' + str(path))
        data = stream.read()
    if (hashlib.sha256(data).hexdigest() != before.get('sha256')
            or path.resolve() != resolved or identify(resolved) != before):
        raise ValueError('Cargo configuration changed during inspection: ' + str(path))
    return data, {'resolved': str(resolved), 'content': before}


class Configuration:
    def __init__(self, root, environment, identify, command=()):
        self.root, self.identify = Path(root).resolve(), identify
        self.files = {}
        cargo_home = Path(environment.get('CARGO_HOME',
            str(Path(environment.get('HOME', str(Path.home()))) / '.cargo')))
        if not cargo_home.is_absolute():
            cargo_home = self.root / cargo_home
        directories = [cargo_home, *(directory / '.cargo'
                         for directory in reversed((self.root, *self.root.parents)))]
        self.values = {}
        # A Cargo home which is also an ancestor occurs at that ancestor's
        # priority; it must not be merged twice or retained at lowest priority.
        for directory in reversed(dict.fromkeys(reversed(directories))):
            old, modern = directory / 'config', directory / 'config.toml'
            for path in (old, modern):
                self.observe(path)
            selected = old if self.files[str(old)]['content']['kind'] != 'absent' else modern
            self.values = merge(self.values, self.load(selected, optional=True))
        # Cargo's CARGO_* settings override files, while --config wins over them.
        for key in ('rustc', 'rustc-wrapper', 'rustc-workspace-wrapper', 'rustdoc'):
            variable = 'CARGO_BUILD_' + key.upper().replace('-', '_')
            if variable in environment:
                self.values = merge(self.values, {'build': {key: Value(environment[variable], self.root)}})
        for setting in overrides(command):
            if '=' in setting:
                try:
                    value = tomllib.loads(setting)
                except ValueError:
                    raise ValueError('Cannot parse Cargo --config override') from None
                self.values = merge(self.values, self.expand(value, self.root, self.root, frozenset()))
            else:
                self.values = merge(self.values, self.load(self.root / setting))

    def observe(self, path):
        path = path.absolute()
        value, identity = read_file(path, self.identify)
        previous = self.files.get(str(path))
        if previous is not None and previous != identity:
            raise ValueError('Cargo configuration changed during inspection: ' + str(path))
        self.files[str(path)] = identity
        return value

    def load(self, path, *, optional=False, ancestors=frozenset()):
        path = path.absolute()
        if path.resolve() in ancestors:
            raise ValueError('Cargo configuration include cycle: ' + str(path))
        data = self.observe(path)
        if data is None:
            if optional:
                return {}
            raise ValueError('Required Cargo configuration include is missing: ' + str(path))
        try:
            value = tomllib.loads(data.decode())
        except (ValueError, UnicodeError):
            # TOML diagnostics can contain credentials; give the file, not its text.
            raise ValueError('Cannot parse Cargo configuration: ' + str(path)) from None
        return self.expand(value, path.parent.parent, path.parent, ancestors | {path.resolve()})

    def expand(self, value, base, include_base, ancestors):
        includes = value.pop('include', [])
        if not isinstance(includes, list):
            raise ValueError('Cargo configuration include needs an array in ' + str(include_base))
        result = {}
        for include in includes:
            entry = {'path': include} if isinstance(include, str) else include
            if (not isinstance(entry, dict) or set(entry) - {'path', 'optional'}
                    or not isinstance(entry.get('path'), str) or not entry['path'].endswith('.toml')
                    or type(entry.get('optional', False)) is not bool):
                raise ValueError('Invalid Cargo configuration include in ' + str(include_base))
            result = merge(result, self.load(include_base / entry['path'],
                optional=entry.get('optional', False), ancestors=ancestors))
        return merge(result, located(value, base))

    def compiler(self, environment):
        # RUSTC is Cargo's special direct override, including over --config.
        if 'RUSTC' in environment:
            return Value(environment['RUSTC'], self.root)
        return self.table('build').get('rustc', Value('rustc', self.root))

    def table(self, name):
        value = self.values.get(name, {})
        if not isinstance(value, dict):
            raise ValueError('Cargo configuration ' + name + ' needs a table')
        return value

    def child_environment(self, environment):
        result = dict(environment)
        for name, entry in self.table('env').items():
            if isinstance(entry, Value):
                value, force, relative = entry, False, False
            elif isinstance(entry, dict):
                value = entry.get('value')
                force = entry.get('force', Value(False, self.root))
                relative = entry.get('relative', Value(False, self.root))
                if any(not isinstance(flag, Value) or type(flag.value) is not bool for flag in (force, relative)):
                    raise ValueError('Cargo env force/relative settings need booleans')
                force, relative = force.value, relative.value
            else:
                raise ValueError('Cargo env settings need strings or tables')
            if not isinstance(value, Value) or not isinstance(value.value, str):
                raise ValueError('Cargo env value needs a string')
            if force or name not in result:
                result[name] = str(value.base / value.value) if relative else value.value
        return result


def executable(value):
    if not isinstance(value, Value) or not isinstance(value.value, str):
        raise ValueError('Cargo tool setting needs a program path')
    path = value.value
    return str(value.base / path) if os.sep in path and not Path(path).is_absolute() else path
