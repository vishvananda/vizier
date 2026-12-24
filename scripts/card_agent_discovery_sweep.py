"""One deterministic PlayerView discovery sweep at the live staging base (design/discovery-fix-lane.md).

The sweep worker runs on alpha from a systemd timer with no model: it reads the
staging base from ralph, checks that commit out in its own worktree, builds the
source-bound runner once per commit (a shared cargo target keeps the rebuild
incremental), runs a bounded sweep whose seeds advance per base, ships the run
directory to ralph and ingests it into the intake there, where the driver's
campaign can read it. Every input is pinned (`card_agent_discovery_run`), so a
sweep that fails is retried by the next timer tick, not repaired.
"""

from contextlib import closing
import json
import os
from pathlib import Path
import shlex
import subprocess
import time

import card_agent_discovery_intake as intake
import card_agent_discovery_run as run
import supported_pack

CONTRACT = 'card-discovery-sweep-v1'
SEEDS = 'seeds.json'
LEDGER = 'sweeps.jsonl'
# The wrapper's own bounds; a timer tick stays well inside them.
MAX_GAMES = 256


def shell(argv, *, timeout, input=None, cwd=None):
    """Run one bounded command and return its stdout, raising on failure with stderr attached."""
    result = subprocess.run(argv, capture_output=True, text=True, timeout=timeout, input=input, cwd=cwd)
    if result.returncode != 0:
        raise RuntimeError(f'{shlex.join(argv)} failed ({result.returncode}): {result.stderr.strip()[-2000:]}')
    return result.stdout


def staging_base(ssh, ralph_runtime, ralph_state, execute=shell):
    """The staging base commit on ralph, read through the pinned runtime's status command."""
    command = (f'python3 {shlex.quote(ralph_runtime + "/scripts/card-agent-optimistic.py")} --database '
               f'{shlex.quote(ralph_state + "/staging.sqlite")} status')
    value = json.loads(execute(['ssh', '-o', 'BatchMode=yes', ssh, command], timeout=120))
    base = value['config']['base']
    if not intake.SHA.fullmatch(base):
        raise ValueError('staging status lacks an exact base commit')
    return base


def checkout(repo, worktree, base, execute=shell, remote='origin'):
    """The sweep's worktree at `base`: a detached checkout after fetching `remote`'s main.

    Alpha's systemd units carry no GitHub key; they fetch the `staging-host` remote (ralph's repository), where
    every published base is. A fetch that fails is tolerated when the base is already present locally.
    """
    repo, worktree = Path(repo), Path(worktree)
    try:
        execute(['git', '-C', str(repo), 'fetch', '--quiet', remote, 'main'], timeout=600)
    except RuntimeError as error:
        try:
            execute(['git', '-C', str(repo), 'cat-file', '-e', base + '^{commit}'], timeout=60)
        except RuntimeError:
            raise ValueError(f'cannot fetch {remote} and the base is not present locally: {error}') from error
    if not worktree.exists():
        execute(['git', '-C', str(repo), 'worktree', 'add', '--quiet', '--detach', str(worktree), base], timeout=600)
    else:
        if execute(['git', '-C', str(worktree), 'status', '--porcelain'], timeout=60).strip():
            raise ValueError(f'sweep worktree {worktree} is dirty; the sweep never edits it, inspect it')
        execute(['git', '-C', str(worktree), 'checkout', '--quiet', '--detach', base], timeout=600)
    head = execute(['git', '-C', str(worktree), 'rev-parse', 'HEAD'], timeout=60).strip()
    if head != base:
        raise ValueError(f'sweep worktree is at {head}, not the base {base}')
    return worktree


def runner_for(worktree, target, base):
    """The source-bound runner for `base`, built only when the cached binary does not already name it."""
    os.environ['CARGO_TARGET_DIR'] = str(Path(target).resolve())
    binary = Path(target).resolve() / 'debug' / 'examples' / 'player_view_discovery'
    if binary.is_file():
        try:
            if run.identity(binary)['source_commit'] == base:
                return str(binary)
        except (ValueError, subprocess.SubprocessError, json.JSONDecodeError):
            pass
    built = run.build(worktree)
    if built['source_commit'] != base:
        raise ValueError('built runner names another source commit')
    return built['runner']


def next_seed(state, base):
    """The first seed of the next sweep on `base`: seeds advance per base so sweeps never repeat games."""
    path = Path(state) / SEEDS
    seeds = json.loads(path.read_text()) if path.exists() else {}
    return int(seeds.get(base, 1))


def advance_seed(state, base, seed, games):
    path = Path(state) / SEEDS
    seeds = json.loads(path.read_text()) if path.exists() else {}
    seeds[base] = seed + games
    path.write_text(json.dumps(seeds, sort_keys=True, indent=2) + '\n')


def ship_and_ingest(ssh, ralph_runtime, ralph_root, output, execute=shell):
    """Copy the run directory to ralph and ingest it into the intake there; the ingest result is returned.

    The intake retains the exact runner and pack by content hash, copying them from the paths `run.json`
    names, which are alpha's. The runner (about 100 MB) and the pack travel with the run only when the intake
    does not already hold that hash; `run.json` then names their copies on ralph.
    """
    output = Path(output)
    root = ralph_root.rstrip('/')
    runs, destination = root + '/runs', f'{root}/runs/{output.name}'
    run = json.loads((output / 'run.json').read_text())
    packed = (intake.RELEASE_SUFFIX, 'pack') if Path(run['pack']).is_dir() else ('.vzc', 'pack.vzc')
    for key, suffix, name in (('runner', '.runner', 'player_view_discovery'), ('pack', *packed)):
        retained = f'{root}/intake/objects/{run[key + "_sha256"]}{suffix}'
        present = execute(['ssh', '-o', 'BatchMode=yes', ssh, f'test -e {shlex.quote(retained)} && echo yes || echo no'],
                          timeout=60).strip() == 'yes'
        if present:
            run[key] = retained
        else:
            supported_pack.copy(run[key], output / name)
            run[key] = f'{destination}/{name}'
    (output / 'run.json').write_text(json.dumps(run, indent=2) + '\n')
    execute(['ssh', '-o', 'BatchMode=yes', ssh, f'mkdir -p {shlex.quote(runs)}'], timeout=60)
    execute(['rsync', '-a', '--quiet', str(output) + '/', f'{ssh}:{destination}/'], timeout=900)
    command = (f'python3 {shlex.quote(ralph_runtime + "/scripts/player-view-discovery.py")} ingest --intake '
               f'{shlex.quote(ralph_root.rstrip("/") + "/intake")} --run {shlex.quote(destination)}')
    return json.loads(execute(['ssh', '-o', 'BatchMode=yes', ssh, command], timeout=600))


def contains(worktree, commit, base, execute=shell):
    """Whether `base` contains `commit`; an unknown commit (not fetched yet) is not contained."""
    try:
        execute(['git', '-C', str(worktree), 'merge-base', '--is-ancestor', commit, base], timeout=60)
        return True
    except RuntimeError:
        return False


def replay_cases(runner, cases, output, base):
    """Replay frozen occurrences with the runner built at `base`; None when a case is not on this host."""
    results = []
    for case in cases:
        if not Path(case['case']).is_file() or not Path(case['pack']).exists():
            return None
        passed, result = run.replay_one(runner, Path(case['pack']), case, Path(output) / case['case_id'], base)
        verdict = result.get('verdict') or {}
        results.append({'case_id': case['case_id'], 'passed': passed,
                        'status': verdict.get('status') or result.get('status'),
                        'error': verdict.get('error') or result.get('error')})
    return results


def resolve(state, worktree, runner, base, *, ssh, ralph_runtime, ralph_state, ralph_root, execute=shell):
    """Replay every published fix whose commit this base contains, and settle it in the intake (stage 3).

    A fix whose frozen occurrences all pass resolves its families; otherwise they return to the queue with the
    replay kept, and the planner may queue the class again at this base. Sampled occurrences of the class's other
    pending families that now pass are resolved without a packet. A fix not yet in this base waits.
    """
    root = ralph_root.rstrip('/')
    helper = shlex.quote(ralph_runtime + '/scripts/player-view-discovery.py')
    intake_path = shlex.quote(root + '/intake')
    command = (f'python3 {helper} resolution-plan --intake {intake_path} '
               f'--staging {shlex.quote(ralph_state + "/staging.sqlite")}')
    plan = json.loads(execute(['ssh', '-o', 'BatchMode=yes', ssh, command], timeout=300))['plan']
    outcomes = []
    for item in plan:
        if not contains(worktree, item['published'], base, execute):
            outcomes.append({'batch_id': item['batch_id'], 'status': 'waiting for a base with the fix'})
            continue
        output = Path(state) / 'replays' / f"{item['batch_id']}-{base[:9]}-{int(time.time())}"
        frozen = [case for issue in item['manifest']['issues'] for case in issue['cases']]
        results = replay_cases(runner, frozen, output / 'frozen', base)
        samples = replay_cases(runner, item['samples'], output / 'samples', base)
        if results is None:
            outcomes.append({'batch_id': item['batch_id'], 'status': 'skipped: frozen cases are not on this host'})
            continue
        request = {'batch_id': item['batch_id'], 'source_commit': base, 'results': results, 'samples': samples or []}
        reply = json.loads(execute(['ssh', '-o', 'BatchMode=yes', ssh,
                                    f'python3 {helper} settle --intake {intake_path}'],
                                   timeout=300, input=json.dumps(request)))
        outcomes.append({key: reply.get(key) for key in ('batch_id', 'status', 'passed', 'cases')}
                        | {'samples_resolved': len(reply.get('samples_resolved') or [])})
    return outcomes


def settle_awaiting(worktree, base, games, seen, *, ssh, ralph_runtime, ralph_root, execute=shell):
    """Settle the fixes that wait for a sweep, from this sweep's games (card_agent_discovery_intake.settle_sweep).

    A fix waits when its replay proved nothing (every frozen occurrence stale or over budget). Only a fix this
    base contains is settled: the base its replay ran at already held it, so a base that contains that one does.
    """
    root = ralph_root.rstrip('/')
    helper = shlex.quote(ralph_runtime + '/scripts/player-view-discovery.py')
    intake_path = shlex.quote(root + '/intake')
    waiting = json.loads(execute(['ssh', '-o', 'BatchMode=yes', ssh,
                                  f'python3 {helper} awaiting --intake {intake_path}'], timeout=300))['awaiting']
    eligible = [item['batch_id'] for item in waiting if contains(worktree, item['replayed_at'], base, execute)]
    if not eligible:
        return []
    request = {'source_commit': base, 'games': games, 'seen': list(seen), 'batches': eligible}
    reply = json.loads(execute(['ssh', '-o', 'BatchMode=yes', ssh,
                                f'python3 {helper} settle-sweep --intake {intake_path}'],
                               timeout=300, input=json.dumps(request)))
    return reply['settled']


def sweep(state, repo, *, ssh, ralph_runtime, ralph_state, ralph_root, games=32, game_ms=2000, steps=200,
          profile='rich', remote='origin', execute=shell):
    """One sweep: base, checkout, runner, bounded run, ship, ingest, ledger. Returns the ledger row."""
    if type(games) is not int or not 1 <= games <= MAX_GAMES:
        raise ValueError(f'games must be in [1, {MAX_GAMES}]')
    state = Path(state)
    state.mkdir(parents=True, exist_ok=True)
    started = time.time()
    base = staging_base(ssh, ralph_runtime, ralph_state, execute)
    worktree = checkout(repo, state / 'worktree', base, execute, remote)
    runner = runner_for(worktree, state / 'target', base)
    # Resolution first: a published fix's families leave the queue before this base's games add to it.
    try:
        resolutions = resolve(state, worktree, runner, base, ssh=ssh, ralph_runtime=ralph_runtime,
                              ralph_state=ralph_state, ralph_root=ralph_root, execute=execute)
    except (RuntimeError, ValueError, KeyError, json.JSONDecodeError) as error:
        resolutions = [{'status': 'resolution failed', 'error': str(error)[:500]}]
    seed = next_seed(state, base)
    output = state / 'runs' / f'{base[:9]}-{seed}'
    result = run.run(worktree, runner, worktree / supported_pack.pack_path(worktree), output, seed=seed, games=games, steps=steps,
                     game_ms=game_ms, profile=profile)
    # The seed advances once the run exists on disk, whatever it found: a retry must not repeat these games.
    advance_seed(state, base, seed, games)
    ingested = ship_and_ingest(ssh, ralph_runtime, ralph_root, output, execute)
    # A fix whose replay proved nothing is settled by these games: only a run that played, and whose findings
    # reached the intake, is evidence.
    if result['exit_code'] in (0, 1) and ingested.get('status') != 'failure':
        try:
            resolutions = resolutions + [
                {**item, 'by': 'sweep'} for item in settle_awaiting(
                    worktree, base, games, ingested.get('issues') or [], ssh=ssh, ralph_runtime=ralph_runtime,
                    ralph_root=ralph_root, execute=execute)]
        except (RuntimeError, ValueError, KeyError, json.JSONDecodeError) as error:
            resolutions = resolutions + [{'status': 'sweep settlement failed', 'error': str(error)[:500]}]
    row = {'contract': CONTRACT, 'at': started, 'seconds': round(time.time() - started, 1), 'base': base,
           'seed': seed, 'games': games, 'game_ms': game_ms, 'profile': profile, 'run': result['status'],
           'exit_code': result['exit_code'], 'failures': len(result['failures']),
           'stages': sorted({f.get('stage') for f in result['failures'] if f.get('stage')}),
           'ingested_cases': ingested.get('cases'), 'issues': ingested.get('issues'),
           'ingest': ingested.get('status'), 'output': str(output), 'resolutions': resolutions}
    with (state / LEDGER).open('a') as stream:
        stream.write(json.dumps(row, sort_keys=True) + '\n')
    return row
