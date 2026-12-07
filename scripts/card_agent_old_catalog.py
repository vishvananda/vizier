"""Offline old-catalog execution leg; no staging or publication authority."""
from contextlib import contextmanager
import json
from pathlib import Path
import re
import subprocess
import tempfile

import card_agent_characterization as legacy
from card_agent_process import bounded_run
from card_agent_resources import verification_environment

HOOKS = {'crates/vizier-content-magic/src/artifact.rs': 'card-agent-old-catalog-codec.rs',
         legacy.CHARACTERIZATION: 'card-agent-old-catalog-probe.rs'}


def artifacts(directory):
    result = {}
    for path in directory.iterdir():
        if path.suffix not in {'.bin', '.json'}:
            continue
        if path.is_symlink() or not path.is_file():
            raise ValueError('old-catalog evidence must be regular files')
        result[path.name] = legacy.digest(path.read_bytes())
    return result


def compare(base, source, expected_base):
    if artifacts(base) != expected_base:
        raise ValueError('old catalog evidence changed')
    old = json.loads((base / 'old-catalog-results.json').read_bytes())
    new = json.loads((source / 'old-catalog-results.json').read_bytes())
    if (old != new or old.get('acceptance') is not False
            or old.get('kind') != 'offline-old-catalog-only' or len(old.get('cases', [])) != 24):
        raise ValueError('old-catalog results changed')
    for number in range(24):
        for suffix in ('replay', 'state'):
            name = f'case-{number:02}-{suffix}.bin'
            if (base / name).read_bytes() != (source / name).read_bytes():
                raise ValueError('old-catalog complete payload changed: ' + name)


@contextmanager
def tree(root, commit, directory):
    parent = Path(tempfile.mkdtemp(prefix='tree-', dir=directory))
    worktree = parent / 'source'
    legacy.git(root, 'worktree', 'add', '--detach', str(worktree), commit)
    originals = {}
    try:
        for name, template in HOOKS.items():
            path = worktree / name
            original = path.read_bytes()
            instrumented = original + b'\n' + Path(__file__).with_name(template).read_bytes()
            originals[path] = (original, instrumented)
            path.write_bytes(instrumented)
        yield worktree
    finally:
        for path, (original, instrumented) in originals.items():
            if path.is_symlink() or path.read_bytes() != instrumented:
                raise ValueError('offline codec hook changed; retained: ' + str(worktree))
            path.write_bytes(original)
        if legacy.git(worktree, 'status', '--porcelain'):
            raise ValueError('offline worktree changed; retained: ' + str(worktree))
        legacy.git(root, 'worktree', 'remove', str(worktree))
        parent.rmdir()


def run(root, output, *, base_commit, source_commit):
    root, output = Path(root).resolve(), Path(output).resolve()
    for commit in (base_commit, source_commit):
        if not re.fullmatch('[0-9a-f]{40}', commit) or legacy.git(root, 'rev-parse', commit + '^{commit}') != commit:
            raise ValueError('old-catalog leg requires exact commits')
    for name in (*HOOKS, legacy.BASELINE):
        if legacy.blob(root, base_commit, name) != legacy.blob(root, source_commit, name):
            raise ValueError('old-catalog hook or retained baseline changed: ' + name)
    output.mkdir(parents=True, exist_ok=False)
    provenance = {name: legacy.digest(Path(__file__).with_name(name).read_bytes())
                  for name in (*HOOKS.values(), Path(__file__).name)}
    binding = {'base_commit': base_commit, 'source_commit': source_commit, 'tooling': provenance,
               'acceptance': False, 'kind': 'offline-old-catalog-only'}
    (output / 'binding.json').write_bytes(legacy.encoded(binding))
    original = None
    for label, commit in (('base', base_commit), ('source', source_commit)):
        directory = output / label
        directory.mkdir()
        env = verification_environment()
        env.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
        env.pop('VIZIER_OLD_CATALOG_INPUT', None)
        env['VIZIER_OLD_CATALOG_OUTPUT'] = str(directory)
        env['CARGO_TARGET_DIR'] = str(output / 'target')
        if label == 'source':
            env['VIZIER_OLD_CATALOG_INPUT'] = str(output / 'base')
        with tree(root, commit, directory) as worktree:
            with (directory / 'execution.log').open('xb') as log:
                bounded_run(('cargo', 'test', '--locked', '-p', 'vizier-compliance', '--all-features',
                    '--lib', 'characterization_tests::card_agent_old_catalog_probe', '--', '--exact'),
                    cwd=worktree, env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=10800)
        if label == 'base':
            original = artifacts(directory)
    compare(output / 'base', output / 'source', original)
    if provenance != {name: legacy.digest(Path(__file__).with_name(name).read_bytes()) for name in provenance}:
        raise ValueError('old-catalog tooling changed')
    receipt = {**binding, 'base_artifacts': original, 'source_artifacts': artifacts(output / 'source'),
               'limitations': ['source catalog embedding and independent compatibility authority still required']}
    (output / 'receipt.json').write_bytes(legacy.encoded(receipt))
    return receipt
