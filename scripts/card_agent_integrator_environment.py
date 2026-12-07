"""Prepare a trusted integration worktree and expose setup failures to its model."""

import json
from pathlib import Path
import subprocess
import tempfile

import card_agent_snapshots as snapshots
from card_agent_process import bounded_run
from card_agent_paths import ROOT

CONTRACT = 'card-integrator-preparation-v1'


def environment(directory, inherited):
    result = dict(inherited)
    temporary = Path(directory) / 'runtime' / 'tmp'
    temporary.mkdir(parents=True, exist_ok=True)
    result['TMPDIR'] = str(temporary)
    jobs = result.get('VIZIER_CARD_BUILD_JOBS', result.get('CARGO_BUILD_JOBS', '4'))
    for key, value in {'CARGO_BUILD_JOBS': jobs, 'VIZIER_CARD_BUILD_JOBS': jobs,
                       'VIZIER_RUST_TEST_JOBS': jobs, 'CARGO_INCREMENTAL': '0'}.items():
        result.setdefault(key, value)
    return result


def prepare(root, directory, effective):
    """No repository commit or queue mutation; a failed setup check is readable in TASK."""
    directory = Path(directory)
    runtime = directory / 'runtime'
    runtime.mkdir(parents=True, exist_ok=True)
    failures, checks = [], []

    def attempt(name, action, remedy):
        try:
            result = action()
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            failures.append({'check': name, 'message': str(error), 'next_action': remedy})
        else:
            checks.append({'check': name, 'status': 'passed', 'result': result})

    def command(name, argv):
        log = runtime / (name + '.log')
        with log.open('w') as stream:
            bounded_run(argv, cwd=root, env=effective, stdout=stream,
                        stderr=subprocess.STDOUT, check=True, timeout=60)
        return {'command': list(argv), 'log': str(log)}

    def git_writes():
        paths = [root, *[Path(subprocess.check_output(
            ('git', 'rev-parse', '--path-format=absolute', option), cwd=root, text=True).strip())
            for option in ('--git-dir', '--git-common-dir')]]
        for path in paths:
            with tempfile.TemporaryFile(prefix='integrator-write-probe-', dir=path) as stream:
                stream.write(b'prepared')
        return {'writable': [str(path) for path in paths]}

    from card_agent_integrator_build_cache import handoff
    # Preparation runs under the local worker lock and the new integration
    # lease, before any model or check can write this batch's Cargo profiles.
    checks.append({'check': 'build-cache', 'status': 'passed', 'result': handoff(root, directory)})
    attempt('snapshots', lambda: snapshots.materialize(ROOT, root, 'trusted integrator preparation'),
            'Restore the pinned research inputs, then rerun the exact preflight; do not bypass their digests.')
    attempt('git-worktree', git_writes, 'Repair write access to this private clone and its Git administration.')
    attempt('toolchain', lambda: command('toolchain', ('bash', str(ROOT / 'scripts/check-tools.sh'), 'all')),
            'Read runtime/toolchain.log and repair the named tool or explicit PATH before preflight.')
    value = {'contract': CONTRACT, 'status': 'needs-repair' if failures else 'prepared',
             'worktree': str(root), 'environment': effective, 'checks': checks, 'failures': failures,
             'instructions': 'Repair these setup diagnostics within this turn before the full preflight. '
                             'All temporary files belong to this batch. '
                             'Dependency installation and source digests remain enforced by the production gate.'}
    (directory / 'preparation.json').write_text(json.dumps(value, indent=2) + '\n')
    return value
