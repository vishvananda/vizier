"""Parse the compliance cases a batch changed before any gate stage runs the engine.

Batch 6a0d7b2f (2026-09-25) spent two full preflights on one foundation case
the integrator had edited in its turn: a draw trigger in a spelling the
compliance adapter does not accept. The narrow checks passed, since none of
them reads a case, and the full check found it in validation-0, seventeen
minutes in, after build admission and three normalization stages. The adapter
answers the same question in a few seconds a case without executing a game.

`check` finds every case pair under `compliance/cases/` whose `.mtg` or
`.check` the batch's tree changes or adds relative to the batch's base, parses
the pair with the tree's own compliance runner (the corpus rules the `check`
command applies), then hands each input to the tree's adapter `expand`
command: the adapter's parse, card-pack compilation and elaboration, with no
fixture built and no action executed. The adapter is the debug build card
validation runs the cases with (`check-card-increment.sh`, the editors'
`check`), so building it here warms the gate's own build. A batch that
changes no case builds nothing.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

CHECK = 'case-parse'
CASES = 'compliance/cases'
ADAPTER = 'vizier-compliance-adapter'
EXPAND_TIMEOUT_SECONDS = 120
MESSAGE_SHOWN = 2000
# The runner's own case parse, `Corpus` loading one pair, run by the tree's runner in its own process so the
# batch's grammar judges the batch's cases and this executor's copy of the runner stays out of it.
RUNNER_PARSE = '''
import json, sys
from pathlib import Path
root = Path(sys.argv[1])
sys.path.insert(0, str(root / "compliance" / "runner"))
from mtg_compliance.corpus import _parse_case
from mtg_compliance.syntax import Limits
found = {}
for relative in sys.argv[2:]:
    source, expected = root / relative, (root / relative).with_suffix(".check")
    try:
        if not source.is_file():
            raise ValueError(f"{expected.relative_to(root)} has no input {relative}")
        if not expected.is_file():
            raise ValueError(f"missing expected fixture {expected.relative_to(root)}")
        _parse_case(root / "compliance", source, expected, source.read_bytes(), expected.read_bytes(), Limits())
    except Exception as error:
        found[relative] = f"{type(error).__name__}: {error}" if not str(error) else str(error)
print(json.dumps(found))
'''


def git(root, *arguments):
    return subprocess.run(('git', *arguments), cwd=root, check=True, text=True, stdout=subprocess.PIPE).stdout


def changed_cases(root, base):
    """Each case input whose `.mtg` or `.check` differs from `base` in the committed tree; deletions of both are not cases."""
    paths = git(root, 'diff', '--name-only', '--no-renames', '--diff-filter=d', base, 'HEAD', '--', CASES).splitlines()
    return sorted({str(Path(path).with_suffix('.mtg')) for path in paths if Path(path).suffix in ('.mtg', '.check')})


def adapter_path(root, environment):
    target = environment.get('CARGO_TARGET_DIR')
    return Path(root, target) / 'debug' / ADAPTER if target else Path(root) / 'target' / 'debug' / ADAPTER


def finding(path, message):
    """The adapter names its input `<stdin>`; the finding names the case file at the adapter's line and column."""
    message = message[-MESSAGE_SHOWN:]
    located = path + message[len('<stdin>'):] if message.startswith('<stdin>:') else f'{path}: {message}'
    return {'check': CHECK, 'path': path, 'message': located}


def runner_findings(root, cases, log):
    completed = subprocess.run((sys.executable, '-c', RUNNER_PARSE, str(root), *cases), cwd=root,
                               text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=600)
    try:
        found = json.loads(completed.stdout.strip().splitlines()[-1]) if completed.returncode == 0 else None
    except (IndexError, ValueError):
        found = None
    if not isinstance(found, dict):
        detail = (completed.stdout + completed.stderr)[-MESSAGE_SHOWN:]
        log.write(f'runner parse could not run:\n{detail}\n')
        return [{'check': CHECK, 'message': f'the compliance runner could not parse the changed cases: {detail}'}]
    for path in cases:
        log.write(f'runner {"FAILED" if path in found else "ok"} {path}' + (f': {found[path]}' if path in found else '') + '\n')
    return [finding(path, found[path]) for path in cases if path in found]


def build_adapter(root, environment, log, timeout):
    command = ('cargo', 'build', '--locked', '--manifest-path', str(Path(root) / 'Cargo.toml'),
               '-p', 'vizier-compliance', '--bin', ADAPTER)
    log.write('$ ' + ' '.join(command) + '\n')
    log.flush()
    completed = subprocess.run(command, cwd=root, env=environment, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, timeout=timeout)
    log.write(completed.stdout)
    if completed.returncode:
        return [{'check': CHECK, 'message': 'the compliance adapter did not build, so no changed case was parsed: '
                                            + completed.stdout[-MESSAGE_SHOWN:]}]
    return []


def expand(adapter, root, path):
    try:
        completed = subprocess.run((str(adapter), 'expand'), cwd=root, input=(Path(root) / path).read_bytes(),
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=EXPAND_TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        return f'the adapter did not finish parsing within {EXPAND_TIMEOUT_SECONDS} s'
    if completed.returncode == 0:
        return None
    # A failed expand writes the adapter's error to standard output, as `run` does.
    text = (completed.stdout + completed.stderr).decode('utf-8', errors='replace').strip()
    return text or f'the adapter exited {completed.returncode}'


def adapter_findings(adapter, root, cases, log, jobs):
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        results = list(pool.map(lambda path: expand(adapter, root, path), cases))
    for path, message in zip(cases, results):
        log.write(f'adapter {"FAILED" if message else "ok"} {path}' + (f': {message}' if message else '') + '\n')
    return [finding(path, message) for path, message in zip(cases, results) if message]


def check(root, base, log_path, *, environment=None, timeout=3600):
    """Every changed case the runner or the adapter cannot parse, as findings; and what ran.

    Returns `(findings, summary)`. A case the runner refuses is not handed to
    the adapter, whose message would only repeat the runner's.
    """
    from card_agent_resources import build_environment
    started = time.monotonic()
    root = Path(root)
    summary = {'base': base, 'cases': 0, 'log': str(log_path)}
    with Path(log_path).open('w') as log:
        try:
            environment = build_environment(environment)
            cases = changed_cases(root, base)
            summary['cases'] = len(cases)
            log.write(f'{len(cases)} changed case(s) under {CASES} since {base}\n')
            found = runner_findings(root, cases, log) if cases else []
            refused = {item.get('path') for item in found}
            remaining = [path for path in cases if path not in refused]
            if remaining and not any('path' not in item for item in found):
                built = build_adapter(root, environment, log, timeout)
                found += built or adapter_findings(adapter_path(root, environment), root, remaining, log,
                                                   int(environment.get('CARGO_BUILD_JOBS', '4')))
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            log.write(f'case-parse could not run: {error}\n')
            found = [{'check': CHECK, 'message': f'the changed cases could not be parsed: {error}'}]
        summary['seconds'] = round(time.monotonic() - started, 3)
        log.write(json.dumps({**summary, 'findings': len(found)}) + '\n')
    return found, summary


def main(arguments=None):
    """Run the check by hand: `card_agent_integrator_case_parse.py ROOT BASE LOG`."""
    root, base, log = (arguments or sys.argv[1:])[:3]
    found, summary = check(Path(root).resolve(), base, Path(log).resolve(), environment=dict(os.environ))
    print(json.dumps({'summary': summary, 'findings': found}, indent=1))
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
