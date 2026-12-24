"""Bounded discovery/replay commands with explicit build and artifact pins."""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess

import card_agent_discovery_intake as intake
import supported_pack


def identity(runner):
    runner = intake.regular(Path(runner).resolve(), 512 * 1024 * 1024)
    result = subprocess.run([str(runner), '--identity'], capture_output=True, text=True,
                            check=True, timeout=10)
    value = json.loads(result.stdout)
    if value.get('contract') != intake.CONTRACT or not intake.SHA.fullmatch(value.get('source_commit', '')):
        raise ValueError('build the runner with VIZIER_DISCOVERY_SOURCE set to its exact clean source SHA')
    return value


def source(root, runner):
    root = Path(root).resolve()
    head = subprocess.check_output(['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True).strip()
    dirty = subprocess.check_output(['git', '-C', str(root), 'status', '--porcelain'], text=True)
    if dirty or identity(runner)['source_commit'] != head:
        raise ValueError('runner identity must match the clean checkout; commit and rebuild first')
    return head


def build(root):
    root = Path(root).resolve()
    head = subprocess.check_output(['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True).strip()
    if subprocess.check_output(['git', '-C', str(root), 'status', '--porcelain'], text=True):
        raise ValueError('commit the source before building its pinned discovery runner')
    environment = {**os.environ, 'VIZIER_DISCOVERY_SOURCE': head}
    subprocess.run(['cargo', 'build', '--locked', '-p', 'vizier-magic', '--features',
                    'compiler,performance-harness', '--example', 'player_view_discovery'],
                   cwd=root, env=environment, check=True, timeout=600)
    metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--no-deps', '--format-version', '1'],
                                                  cwd=root, env=environment, text=True))
    runner = Path(metadata['target_directory']) / 'debug/examples/player_view_discovery'
    source(root, runner)
    return {'source_commit': head, 'runner': str(runner), 'runner_sha256': intake.file_hash(runner)}


def execute(argv, output, timeout):
    output = Path(output)
    output.parent.mkdir(parents=True, exist_ok=True)
    log = output.with_name(output.name + '.log')
    if log.exists() or output.exists():
        raise ValueError('discovery output/log already exists; retain it and choose a fresh path')
    with log.open('x') as stream:
        try:
            result = subprocess.run(argv, stdout=stream, stderr=subprocess.STDOUT, timeout=timeout)
            code = result.returncode
        except subprocess.TimeoutExpired:
            code = 124
    return code, str(log.resolve())


def events(path):
    """A killed writer may leave a final partial line; retain completed events."""
    values, malformed = [], False
    if Path(path).exists():
        for line in Path(path).read_text().splitlines():
            try:
                values.append(json.loads(line))
            except json.JSONDecodeError:
                malformed = True
    return values, malformed


def run(root, runner, pack, output, *, seed=1, games=8, steps=200, game_ms=2000,
        profile='rich', focus=()):
    runner, pack, output = Path(runner).resolve(), Path(pack).resolve(), Path(output).resolve()
    commit = source(root, runner)
    pins = {'contract': intake.CONTRACT, 'source_commit': commit, 'runner': str(runner), 'pack': str(pack),
            'runner_sha256': intake.file_hash(runner), 'pack_sha256': supported_pack.digest(pack)}
    if (type(games) is not int or not 1 <= games <= 256 or type(game_ms) is not int
            or not 1 <= game_ms <= 60_000):
        raise ValueError('wrapper bounds are 1–256 games and 1–60000 ms per game')
    argv = [str(runner), '--pack', str(pack), '--output', str(output), '--seed', str(seed),
            '--games', str(games), '--steps', str(steps), '--game-ms', str(game_ms), '--profile', profile]
    for name in focus:
        argv.extend(['--focus', name])
    # Per-game elapsed limits cannot interrupt a broken native loop. The outer
    # process deadline is independent, and a timeout never counts as a clean run.
    code, log = execute(argv, output, min(600, 30 + games * game_ms / 1000))
    output.mkdir(parents=True, exist_ok=True)
    headers, malformed = events(output / 'events.jsonl')
    if malformed and code == 0:
        code = 2
    header = next((value for value in headers if value.get('kind') == 'run'), None)
    if not header or header.get('source_commit') != commit or header.get('contract') != intake.CONTRACT:
        raise ValueError(f'runner did not emit a matching run header; inspect {log}')
    pins.update(cardpack_hash=header['cardpack_hash'], exit_code=code, log=log, argv=argv)
    (output / 'run.json').write_text(json.dumps(pins, indent=2) + '\n')
    return {'status': 'bounded' if code == 0 else 'failure', 'exit_code': code, 'log': log,
            'output': str(output), 'failures': [value for value in headers if value.get('kind') == 'failure']}


def verify_case(case):
    path = intake.regular(case['case'])
    if intake.file_hash(path) != case['case_sha256']:
        raise ValueError('case metadata changed')
    value = json.loads(path.read_text())
    for key, sha in case['artifacts'].items():
        if intake.file_hash(intake.artifact(path.parent, value[key])) != sha:
            raise ValueError('case artifact changed')
    return path


def replay_one(runner, pack, case, destination, commit):
    try:
        path = verify_case(case)
        code, log = execute([str(runner), '--pack', str(pack), '--replay', str(path),
                             '--output', str(destination)], destination, 30)
        event_path = destination / 'events.jsonl'
        values, malformed = events(event_path)
        verdict = next((item for item in values if item.get('kind') == 'replay'), None)
        passed = (code == 0 and not malformed and verdict and verdict.get('status') == 'passed'
                  and verdict.get('source_commit') == commit and case['replayable'] and not case['budget'])
        return bool(passed), {'case_id': case['case_id'], 'exit_code': code, 'verdict': verdict, 'log': log}
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        return False, {'case_id': case['case_id'], 'status': 'unresolved', 'error': str(error)}


def replay_batch(root, runner, pack, manifest, output, *, resolve_intake=None):
    runner, pack, output = Path(runner).resolve(), Path(pack).resolve(), Path(output).resolve()
    commit = source(root, runner)
    output.mkdir(parents=True, exist_ok=False)
    unsigned = {key: value for key, value in manifest.items() if key != 'digest'}
    if manifest.get('contract') != intake.CONTRACT or intake.digest(unsigned) != manifest.get('digest'):
        raise ValueError('invalid frozen discovery manifest')
    passed, results = set(), []
    for issue in manifest['issues']:
        for case in issue['cases']:
            destination = output / case['case_id']
            success, result = replay_one(runner, pack, case, destination, commit)
            if success:
                passed.add(case['case_id'])
            results.append(result)
            print(json.dumps(results[-1]), flush=True)
    result = {'source_commit': commit, 'runner_sha256': intake.file_hash(runner),
              'pack_sha256': supported_pack.digest(pack), 'manifest_digest': manifest['digest'],
              'status': 'passed' if len(passed) == len(results) and results else 'unresolved', 'results': results}
    (output / 'result.json').write_text(json.dumps(result, indent=2) + '\n')
    if resolve_intake is not None and result['status'] == 'passed':
        result['resolution'] = intake.finish(resolve_intake, manifest, commit, passed)
    return result
