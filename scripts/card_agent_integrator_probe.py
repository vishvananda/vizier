"""Keep accepted-base and candidate instrumentation out of ordinary build caches.

The trusted probe template is committed only into a detached diagnostic tree.
Its deterministic identity preserves stable Cargo paths across attempts. Every
probe still executes; neither this tree nor the build slot grants result credit.
"""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import tempfile

import card_agent_characterization as legacy
import card_agent_validation_slot as slots
import rust_build_inputs
import rust_test_manifest as manifests
from card_agent_process import bounded_run
from card_agent_resources import verification_environment


OUTPUT_VARIABLE = 'VIZIER_CARD_CHARACTERIZATION_PROBE_OUTPUT'


def output_sink(environment):
    target = Path(environment['CARGO_TARGET_DIR'])
    if target.resolve() != target:
        raise ValueError('characterization target must not traverse a symlink')
    target.mkdir(parents=True, exist_ok=True)
    path = target / 'integrator-characterization-probe.json'
    # This is a disposable intermediate under the owned target. Every executed
    # probe must create a new file; a prior output cannot supply its result.
    if path.exists() or path.is_symlink():
        path.unlink()
    environment[OUTPUT_VARIABLE] = str(path)
    return path


def diagnostic_commit(root, commit, directory):
    commit = legacy.git(root, 'rev-parse', commit + '^{commit}')
    entry = legacy.git(root, 'ls-tree', commit, '--', legacy.CHARACTERIZATION)
    if not entry.startswith('100644 blob ') or entry.partition('\t')[2] != legacy.CHARACTERIZATION:
        raise ValueError('characterization instrumentation needs its committed regular source file')
    original = legacy.blob(root, commit, legacy.CHARACTERIZATION)
    template = legacy.TEMPLATE.read_bytes()
    with tempfile.TemporaryDirectory(prefix='probe-index-', dir=directory) as temporary:
        environment = {**os.environ, 'GIT_INDEX_FILE': str(Path(temporary) / 'index'),
            'GIT_AUTHOR_NAME': 'Vizier characterization', 'GIT_AUTHOR_EMAIL': 'probe@vizier.invalid',
            'GIT_COMMITTER_NAME': 'Vizier characterization', 'GIT_COMMITTER_EMAIL': 'probe@vizier.invalid',
            'GIT_AUTHOR_DATE': '2000-01-01T00:00:00+0000', 'GIT_COMMITTER_DATE': '2000-01-01T00:00:00+0000'}
        def git(*arguments, data=None):
            with tempfile.TemporaryFile() as stream:
                stream.write(data or b'')
                stream.seek(0)
                return bounded_run(('git', *arguments), cwd=root, env=environment, stdin=stream,
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True).stdout.decode().strip()
        git('read-tree', commit)
        blob = git('hash-object', '-w', '--stdin', data=original + b'\n' + template)
        git('update-index', '--add', '--cacheinfo', '100644', blob, legacy.CHARACTERIZATION)
        tree = git('write-tree')
        diagnostic = git('-c', 'commit.gpgsign=false', 'commit-tree', tree, '-p', commit,
                         data=b'Instrument immutable characterization diagnostic\n')
    return diagnostic


@contextmanager
def disposable_tree(root, commit, directory):
    parent = Path(tempfile.mkdtemp(prefix='diagnostic-', dir=directory))
    tree = parent / 'worktree'
    legacy.git(root, 'worktree', 'add', '--quiet', '--detach', str(tree), commit)
    try:
        yield tree
    finally:
        if legacy.git(tree, 'rev-parse', 'HEAD') != commit or legacy.git(tree, 'status', '--porcelain'):
            raise ValueError('diagnostic wrote unexpected source; retained: ' + str(tree))
        legacy.git(root, 'worktree', 'remove', str(tree))
        parent.rmdir()


def native_environment(tree, environment):
    values = manifests.native_environment_values(tree, Path(environment['CARGO_TARGET_DIR']))
    manifests.replace_environment(environment, values)


def probe(root, commit, output, label):
    role = {'base': 'base', 'target': 'base', 'source': 'source', 'repair': 'source'}.get(label)
    if role is None:
        raise ValueError('integrator probe label must name an accepted base or candidate source')
    root, output = Path(root).resolve(), Path(output).resolve()
    destination = output / f'{label}-probe.json'
    environment = verification_environment()
    environment.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
    environment.pop(OUTPUT_VARIABLE, None)
    target = Path(environment.get('CARGO_TARGET_DIR', root / 'target'))
    if not target.is_absolute():
        target = root / target
    # A busy slot falls back to a disposable source tree and private diagnostic
    # target, never to the caller's ordinary test, lint or release fingerprints.
    fallback_target = target.resolve() / 'characterization' / role
    details = output / f'{label}-build'
    details.mkdir(exist_ok=False)
    diagnostic = diagnostic_commit(root, commit, details)
    (details / 'diagnostic-source.json').write_text(json.dumps({
        'contract': 'card-integrator-diagnostic-source-v1',
        'source_commit': legacy.git(root, 'rev-parse', diagnostic + '^'),
        'diagnostic_commit': diagnostic, 'instrumentation_path': legacy.CHARACTERIZATION,
        'result_credit': False}, indent=2) + '\n')
    command = ('cargo', 'test', '--locked', '-p', 'vizier-compliance', '--all-features',
               '--lib', 'characterization_tests::card_agent_publication_probe', '--', '--exact')
    captured = {}
    def capture(tree, effective):
        value = rust_build_inputs.capture(tree, effective, manifests.file_identity, command)
        captured[str(tree)] = value
        return value
    def prepare(tree, effective):
        native_environment(tree, effective)
        output_sink(effective)
        return capture(tree, effective)
    with disposable_tree(root, diagnostic, details) as fallback:
        with slots.checkout(fallback, diagnostic, details, environment,
                            purpose='characterization-' + role, capture_inputs=prepare) as (tree, info):
            selected_target = tree / 'target' if info['status'] == 'leased' else fallback_target
            if selected_target.resolve() != selected_target:
                raise ValueError('characterization target must not traverse a symlink')
            environment['CARGO_TARGET_DIR'] = str(selected_target)
            native_environment(tree, environment)
            sink = selected_target / 'integrator-characterization-probe.json'
            environment[OUTPUT_VARIABLE] = str(sink)
            before = captured.get(str(tree)) or prepare(tree, environment)
            with (output / f'{label}-probe.log').open('xb') as log:
                bounded_run(command, cwd=tree, env=environment, check=True, stdout=log, stderr=subprocess.STDOUT)
            manifests.unchanged(before, capture(tree, environment))
            identity = manifests.file_identity(sink)
            if identity['kind'] != 'file':
                raise ValueError('diagnostic did not create its current probe output')
            data = sink.read_bytes()
            if legacy.digest(data) != identity['sha256'] or manifests.file_identity(sink) != identity:
                raise ValueError('diagnostic output changed while retaining evidence')
            with destination.open('xb') as retained:
                retained.write(data)
            sink.unlink()
    if destination.is_symlink() or not destination.is_file():
        raise ValueError('diagnostic output must be a regular file')
    return json.loads(destination.read_bytes())
