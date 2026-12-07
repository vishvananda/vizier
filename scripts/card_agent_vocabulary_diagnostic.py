"""Inspect paired catalog vocabulary; never refresh or accept characterization."""
from contextlib import contextmanager
import json
from pathlib import Path
import re
import subprocess
import tempfile

import card_agent_characterization as characterization
from card_agent_process import bounded_run
from card_agent_resources import verification_environment

CONTRACT = 'card-vocabulary-diagnostic-v1'
TEMPLATE = Path(__file__).with_name('card-agent-vocabulary-probe.rs')
MODULE = characterization.CHARACTERIZATION


def _index(items, keys):
    if not isinstance(items, list):
        raise ValueError('diagnostic entries must be a list')
    result = {}
    for item in items:
        if not isinstance(item, dict):
            raise ValueError('diagnostic entry must be an object')
        identity = tuple(item[key] for key in keys)
        if identity in result:
            raise ValueError('duplicate diagnostic identity')
        result[identity] = item
    return result


def _delta(before, after, keys):
    old, new = _index(before, keys), _index(after, keys)
    return {
        'added': [new[key] for key in sorted(new.keys() - old.keys())],
        'removed': [old[key] for key in sorted(old.keys() - new.keys())],
        'changed': [{'before': old[key], 'after': new[key]}
                    for key in sorted(old.keys() & new.keys()) if old[key] != new[key]],
    }


def compare(base, source):
    """Report differences, including incompatible ones; do not decide acceptance."""
    for export in (base, source):
        if (set(export) != {'contract', 'acceptance', 'enum_encoding', 'cases'}
                or export['contract'] != CONTRACT or export['acceptance'] is not False
                or export['enum_encoding'] != 'rust-debug-labels-diagnostic-only'
                or not isinstance(export['cases'], list) or len(export['cases']) != 24):
            raise ValueError('unexpected vocabulary diagnostic contract')
    old, new = (_index(item['cases'], ('case',)) for item in (base, source))
    if old.keys() != new.keys():
        raise ValueError('vocabulary diagnostic case identities changed')
    cases = []
    for key in sorted(old):
        before, after = old[key], new[key]
        if any(before[field] != after[field] for field in ('case', 'card', 'cluster')):
            raise ValueError('vocabulary diagnostic case identity changed')
        for item in (before, after):
            for field in ('ruleset_hash', 'cardpack_hash'):
                if not re.fullmatch('[0-9a-f]{64}', item[field]):
                    raise ValueError('noncanonical catalog diagnostic hash')
        cases.append({
            'case': key[0],
            'ruleset_hash': {'before': before['ruleset_hash'], 'after': after['ruleset_hash']},
            'cardpack_hash': {'before': before['cardpack_hash'], 'after': after['cardpack_hash']},
            'ruleset_version': {'before': before['ruleset_version'], 'after': after['ruleset_version']},
            'capabilities': {'before': before['capabilities'], 'after': after['capabilities']},
            'semantics': _delta(before['semantics'], after['semantics'], ('namespace', 'external_id')),
            'natives': _delta(before['natives'], after['natives'], ('operation_id',)),
        })
    return {'contract': CONTRACT, 'acceptance': False, 'cases': cases,
            'limitation': 'Catalog vocabulary inspection only; no event, state, content-embedding or compatibility proof.'}


@contextmanager
def diagnostic_tree(root, commit, output):
    parent = Path(tempfile.mkdtemp(prefix='vocabulary-', dir=output))
    tree = parent / 'worktree'
    characterization.git(root, 'worktree', 'add', '--detach', str(tree), commit)
    path = tree / MODULE
    original = path.read_bytes()
    instrumented = original + b'\n' + TEMPLATE.read_bytes()
    try:
        path.write_bytes(instrumented)
        yield tree
    finally:
        if path.is_symlink() or path.read_bytes() != instrumented:
            raise ValueError('diagnostic module changed unexpectedly; retained: ' + str(tree))
        path.write_bytes(original)
        if characterization.git(tree, 'status', '--porcelain'):
            raise ValueError('diagnostic wrote unexpected paths; retained: ' + str(tree))
        characterization.git(root, 'worktree', 'remove', str(tree))
        parent.rmdir()


def _probe(root, commit, output, label):
    destination = output / (label + '-vocabulary.json')
    environment = verification_environment()
    environment.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
    environment['VIZIER_CARD_VOCABULARY_PROBE_OUTPUT'] = str(destination)
    # A separate retained target avoids borrowing any useful executor's binaries.
    environment['CARGO_TARGET_DIR'] = str(output / 'target')
    with diagnostic_tree(root, commit, output) as tree:
        with (output / (label + '-vocabulary.log')).open('xb') as log:
            bounded_run(('cargo', 'test', '--locked', '-p', 'vizier-compliance', '--all-features',
                         '--lib', 'characterization_tests::card_agent_vocabulary_probe', '--', '--exact'),
                        cwd=tree, env=environment, check=True, stdout=log, stderr=subprocess.STDOUT, timeout=10800)
    if destination.is_symlink() or not destination.is_file() or destination.stat().st_size > 32 * 1024 * 1024:
        raise ValueError('invalid or oversized vocabulary artifact')
    return json.loads(destination.read_bytes())


def inspect(root: Path, output: Path, *, base_commit: str, source_commit: str):
    root, output = root.resolve(), output.resolve()
    for commit in (base_commit, source_commit):
        if (not re.fullmatch('[0-9a-f]{40}', commit)
                or characterization.git(root, 'rev-parse', commit + '^{commit}') != commit):
            raise ValueError('diagnostic requires exact immutable commits')
    if (characterization.git(root, 'rev-parse', 'HEAD') != source_commit
            or characterization.git(root, 'status', '--porcelain')):
        raise ValueError('diagnostic source must be clean and exactly pinned')
    # The trusted suffix depends on this module's unchanged fixture/compiler hook.
    if characterization.blob(root, base_commit, MODULE) != characterization.blob(root, source_commit, MODULE):
        raise ValueError('diagnostic characterization hook changed')
    output.mkdir(parents=True, exist_ok=False)
    binding = {'contract': CONTRACT, 'acceptance': False, 'base_commit': base_commit,
               'source_commit': source_commit,
               'base_tree': characterization.git(root, 'rev-parse', base_commit + '^{tree}'),
               'source_tree': characterization.git(root, 'rev-parse', source_commit + '^{tree}'),
               'template_sha256': characterization.digest(TEMPLATE.read_bytes()),
               'helper_sha256': characterization.digest(Path(__file__).read_bytes())}
    with (output / 'binding.json').open('xb') as file:
        file.write(characterization.encoded(binding))
    base = _probe(root, base_commit, output, 'base')
    source = _probe(root, source_commit, output, 'source')
    report = {**compare(base, source), 'binding': binding,
              'exports': {name: characterization.digest((output / (name + '-vocabulary.json')).read_bytes())
                          for name in ('base', 'source')}}
    if (characterization.git(root, 'rev-parse', 'HEAD') != source_commit
            or characterization.git(root, 'status', '--porcelain')
            or characterization.digest(TEMPLATE.read_bytes()) != binding['template_sha256']
            or characterization.digest(Path(__file__).read_bytes()) != binding['helper_sha256']):
        raise ValueError('diagnostic source or tooling changed during inspection')
    with (output / 'vocabulary-diagnostic.json').open('xb') as file:
        file.write(characterization.encoded(report))
    return {'contract': CONTRACT, 'kind': 'diagnostic-only', 'binding': binding,
            'report': {'path': str(output / 'vocabulary-diagnostic.json'),
                       'sha256': characterization.digest((output / 'vocabulary-diagnostic.json').read_bytes())},
            'exports': {name: {'path': str(output / (name + '-vocabulary.json')), 'sha256': checksum}
                        for name, checksum in report['exports'].items()},
            'summary': {'case_count': len(report['cases']),
                        **{field: sum(bool(case[group][field]) for case in report['cases'])
                           for group, field in (('semantics', 'added'), ('semantics', 'removed'),
                                                ('semantics', 'changed'))},
                        'native_changes': sum(any(case['natives'].values()) for case in report['cases']),
                        'capability_changes': sum(case['capabilities']['before'] != case['capabilities']['after']
                                                  for case in report['cases'])}}
