"""Run the compliance cases in narrow, through the adapter the gate will run them with.

Batch 8037cbf1 (2026-09-27) passed narrow at 00:35 and met two `cannot_pay` conformance
failures in the full gate at 01:22: an equip cost-reduction change had broken two cases
the batch never touched. Narrow's conformance stage had never run on Ralph. It ran only
when `target/fast/` held an adapter, which the card lane builds in its `native` selection
alone; every batch of the week ran the `full` selection, whose gate builds the release
adapter and runs `run-conformance.sh fast-prebuilt`.

`lane` names the adapter the gate would run for this tree (`card_agent_validation_scope`):
the `fast` profile for a `native` selection, `release` otherwise. `build_adapter` builds
it in the round's shared Cargo target, so the gate's `compliance-release-adapter` (or
`compliance-fast-adapter`) stage compiles nothing later. `check_changed` then runs the
cases the batch changed and the cases its frozen jobs declare, the set the packet union
runs per group, and `check_all` runs the whole corpus, each through `compliance/run.py
test all --transport batch` on the corpus `prepare-compliance-corpus.py` derives, as
`run-conformance.sh` does. Both read the runner's per-case measurements from the same
file the gate reads them from and apply `verify.local_budget_failures`, so a case over
its process-CPU budget is a narrow finding too. The gate runs every case through both
boundaries, native and `--player-view` (`verify.py`'s conformance stage); batch c5a3cbb0
(2026-10-05) passed narrow's native-only corpus and failed ten cases an hour later in the
gate's PlayerView pass (`Graph(IncompleteKnowledge)`), so both stages run both boundaries
and a PlayerView finding says which boundary it came from. The runner stamps that budget by profile
(`mtg_compliance.cli._case_limit_seconds`): two seconds on the reference runner, three
times that on a shared host such as Ralph, where load inflates process CPU (2026-09-27),
with the two-second target reported as an optimization follow-up.

On 2026-10-18 other jobs on alpha held the load average above 85 and every case's process
CPU rose about threefold: cases-only batch 16c32c0137 failed narrow on
`set.PLC.heroes-remembered` at 8.295 s against its 6 s limit, a case that measures 2.1 to
2.3 s, and went to a model round that cannot fix load. Before the budget is read, each pass
re-measures the cases it measured over their limit through the same command at one job, at
most twice and after waiting out a load spike for up to five minutes, and keeps each one's
lowest measurement (`compliance_budget_remeasure`), so a case is a finding only when every
measurement is over. The whole-corpus pass gets this from `run-conformance.sh`, as the gate
does. The limits stay the runner's.
"""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

import supported_pack

CHECK = 'conformance'
CASES = 'compliance/cases'
ADAPTER = 'vizier-compliance-adapter'
LANES = {'release': ('target/release', 'fast-prebuilt', ('--release',)),
         'fast': ('target/fast', 'fast-optimized-prebuilt', ('--profile', 'fast'))}
PLAYER_VIEW = '--player-view'
CASE_ID = re.compile(r'^id\s*=\s*"([^"]+)"\s*;', re.MULTILINE)
MAX_NAMED = 60
MESSAGE_SHOWN = 2000
OUTPUT_SHOWN = 3000
# The case runner's own parallelism; the packet union runs its groups' cases on four adapters.
CASE_JOBS = 4


def git(root, *arguments):
    return subprocess.run(('git', *arguments), cwd=root, check=True, text=True, stdout=subprocess.PIPE).stdout


def lane(root, base):
    """`release` or `fast`: the adapter profile the gate runs this tree's conformance with."""
    import card_agent_validation_scope as scope
    try:
        if scope.supported(root) and scope.describe(root, base)['mode'] == 'native':
            return 'fast'
    except (ValueError, OSError, subprocess.SubprocessError, KeyError):
        pass
    return 'release'


def adapter_path(root, profile, environment):
    target = environment.get('CARGO_TARGET_DIR')
    directory = Path(root, target) if target else Path(root) / 'target'
    return directory / Path(LANES[profile][0]).name / ADAPTER


def build_adapter(root, profile, environment, log, timeout):
    """Build the lane's adapter where the gate will find it; one failure names the build."""
    command = ('cargo', 'build', '--locked', '--manifest-path', str(Path(root) / 'Cargo.toml'),
               *LANES[profile][2], '-p', 'vizier-compliance', '--features', 'oracle-grammar', '--bin', ADAPTER)
    log.write('$ ' + ' '.join(command) + '\n')
    log.flush()
    completed = subprocess.run(command, cwd=root, env=environment, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, timeout=timeout)
    log.write(completed.stdout)
    if completed.returncode:
        return [{'check': CHECK, 'message': f'the {profile} compliance adapter did not build, so no case ran: '
                                            + completed.stdout[-MESSAGE_SHOWN:]}]
    return []


def changed_case_ids(root, base):
    """The ids of the cases whose `.mtg` or `.check` HEAD changes or adds since `base`."""
    paths = git(root, 'diff', '--name-only', '--no-renames', '--diff-filter=d', base, 'HEAD', '--', CASES).splitlines()
    ids = set()
    for path in sorted({str(Path(path).with_suffix('.mtg')) for path in paths if Path(path).suffix in ('.mtg', '.check')}):
        source = Path(root, path)
        if source.is_file() and (found := CASE_ID.search(source.read_text(encoding='utf-8', errors='replace'))):
            ids.add(found.group(1))
    return ids


def declared_case_ids(request):
    """Every case the frozen jobs declare: each card's own case and the evidence's set and foundation cases."""
    ids = set()
    for packet in ((request or {}).get('manifest') or {}).get('packets') or []:
        job = packet.get('job') or {}
        ids.update(card['case_id'] for card in job.get('cards', []) if isinstance(card, dict) and card.get('case_id'))
        evidence = job.get('evidence') or {}
        for key in ('set_cases', 'foundation_cases'):
            ids.update(case for case in evidence.get(key, []) if isinstance(case, str))
    return ids


def runner(root, corpus):
    return (sys.executable, str(Path(root) / 'compliance/run.py'), '--root', str(corpus / 'compliance'))


def prepare_corpus(root, environment, log, timeout):
    """The derived corpus view the runner reads, under the tree's target as `run-conformance.sh` keeps it."""
    parent = Path(root) / 'target/conformance-corpus'
    parent.mkdir(parents=True, exist_ok=True)
    corpus = Path(tempfile.mkdtemp(prefix='narrow.', dir=parent))
    command = (sys.executable, str(Path(root) / 'scripts/prepare-compliance-corpus.py'), '--output-root', str(corpus))
    log.write('$ ' + ' '.join(command) + '\n')
    log.flush()
    completed = subprocess.run(command, cwd=root, env=environment, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, timeout=timeout)
    log.write(completed.stdout)
    if completed.returncode:
        shutil.rmtree(corpus, ignore_errors=True)
        raise ValueError('the compliance corpus could not be prepared: ' + completed.stdout[-MESSAGE_SHOWN:])
    return corpus


def suite_cases(root, corpus, adapter, environment):
    """The ids the `all` suite runs; an unknown `--case` would refuse the whole run."""
    completed = subprocess.run((*runner(root, corpus), 'test', 'all', '--adapter', str(adapter), '--list'),
                               cwd=root, env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                               text=True, timeout=600)
    if completed.returncode:
        raise ValueError('the compliance runner could not list its cases: ' + (completed.stdout + completed.stderr)[-MESSAGE_SHOWN:])
    return set(completed.stdout.split())


def prepare_oracle_pack(root, corpus, adapter, environment, log, timeout):
    """Pin the gate's published pack for the selected cases and their re-measurements."""
    source = root / supported_pack.pack_path(root)
    path = corpus / ('oracle-base' if source.is_dir() else 'oracle-base.vzc')
    supported_pack.copy(source, path)
    command = (str(adapter), '--oracle-pack', str(path), 'check-published-pack')
    log.write('$ ' + ' '.join(command) + '\n')
    log.flush()
    completed = subprocess.run(command, cwd=root, env=environment, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, timeout=timeout)
    log.write(completed.stdout)
    if completed.returncode:
        raise ValueError('the published compliance pack was refused: ' + completed.stdout[-MESSAGE_SHOWN:])
    return ('--adapter-arg=--oracle-pack', f'--adapter-arg={path}')


def case_findings(output):
    """One finding per `FAIL` block of the runner's report, with the lines that explain it."""
    found = []
    for match in re.finditer(r'^FAIL (\S+)\n((?:     .*\n?)*)', output, re.MULTILINE):
        path, detail = match.group(1), match.group(2).strip()
        case = path[path.find('compliance/cases/'):] if 'compliance/cases/' in path else path
        found.append({'check': CHECK, 'path': case, 'message': f'{case}: ' + detail[-MESSAGE_SHOWN:]})
    return found


def budget_findings(measurements_path):
    """The gate's own reading of the runner's per-case measurements (`verify.local_budget_failures`)."""
    import verify
    measurements, unreadable = verify.load_measurements(Path(measurements_path))
    over = verify.local_budget_failures(measurements, 0.0, verify.COLD_LIMIT_SECONDS)
    return [{'check': CHECK, 'message': f'{message}; the gate refuses a case over its CPU budget'}
            for message in [*unreadable, *over]]


def player_view_findings(found):
    """The PlayerView pass's findings, each saying so: the native pass of the same case passed or was named already."""
    return [{**item, 'boundary': 'player-view', 'message': 'PlayerView boundary (--player-view): ' + item['message']}
            for item in found]


def run(command, root, environment, log, timeout, measurements, remeasure=None):
    """Run one case command; the runner's report tail is the finding when it names no case.

    `remeasure` is the same runner command without `--jobs` and `--case`: the cases this run measured over their
    CPU budget run through it again before the budget is read (`compliance_budget_remeasure`).
    `run-conformance.sh` re-measures its own run, so the whole-corpus pass passes none.
    """
    environment = {**environment, 'VIZIER_TIMING_FILE': str(measurements)}
    Path(measurements).unlink(missing_ok=True)   # the runner appends; this run's budgets are its own
    log.write('$ ' + ' '.join(command) + '\n')
    log.flush()
    started = time.monotonic()
    completed = subprocess.run(command, cwd=root, env=environment, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, timeout=timeout)
    log.write(completed.stdout)
    log.write(f'exit {completed.returncode} after {time.monotonic() - started:.1f} s\n')
    found = []
    if completed.returncode:
        found = case_findings(completed.stdout)
        if not found:
            found = [{'check': CHECK, 'message': 'the conformance run failed without naming a case: '
                                                 + completed.stdout[-OUTPUT_SHOWN:]}]
    if remeasure is not None and completed.returncode in (0, 1):
        import compliance_budget_remeasure as budget
        budget.remeasure(measurements, 0, remeasure, environment, log, timeout=timeout, cwd=root)
    return found[:MAX_NAMED] + budget_findings(measurements)


def check_changed(root, base, request, log_path, *, environment=None, timeout=3600):
    """Build the lane's adapter and run the changed and declared cases; `(findings, summary)`."""
    from card_agent_resources import build_environment
    started = time.monotonic()
    root = Path(root)
    profile = lane(root, base)
    summary = {'lane': profile, 'cases': 0, 'log': str(log_path)}
    log_path = Path(log_path)
    with log_path.open('w') as log:
        try:
            environment = build_environment(environment)
            adapter = adapter_path(root, profile, environment)
            found = build_adapter(root, profile, environment, log, timeout)
            summary['adapter'] = str(adapter)
            summary['adapter_seconds'] = round(time.monotonic() - started, 1)
            wanted = changed_case_ids(root, base) | declared_case_ids(request)
            summary['cases'] = len(wanted)
            if not found and wanted:
                corpus = prepare_corpus(root, environment, log, timeout)
                try:
                    pack_args = prepare_oracle_pack(root, corpus, adapter, environment, log, timeout)
                    known = suite_cases(root, corpus, adapter, environment)
                    missing = sorted(wanted - known)
                    found += [{'check': CHECK, 'message': f'{case} is not in the compliance corpus the gate runs '
                                                          '(a declared or changed case the runner does not index)'}
                              for case in missing[:MAX_NAMED]]
                    selected = sorted(wanted & known)
                    if selected:
                        cases = ('--jobs', str(CASE_JOBS), *(item for case in selected for item in ('--case', case)))
                        log.write(f'{len(selected)} changed or declared case(s) through {adapter}\n')
                        native = (*runner(root, corpus), 'test', 'all', '--adapter', str(adapter), *pack_args,
                                  '--transport', 'batch')
                        found += run((*native, *cases), root, environment, log, timeout,
                                     log_path.with_suffix('.measurements.jsonl'), remeasure=native)
                        # The same cases through the PlayerView boundary, as the gate's second pass runs them.
                        log.write(f'{len(selected)} case(s) through the PlayerView boundary\n')
                        player_view = (*runner(root, corpus), 'test', 'all', '--adapter', str(adapter),
                                       *pack_args, f'--adapter-arg={PLAYER_VIEW}', '--transport', 'batch')
                        found += player_view_findings(run((*player_view, *cases), root, environment, log, timeout,
                                                          log_path.with_suffix('.player-view.measurements.jsonl'),
                                                          remeasure=player_view))
                finally:
                    shutil.rmtree(corpus, ignore_errors=True)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            log.write(f'conformance could not run: {error}\n')
            found = [{'check': CHECK, 'message': f'the changed cases could not be run: {error}'}]
        summary['seconds'] = round(time.monotonic() - started, 1)
        log.write(json.dumps({**summary, 'findings': len(found)}) + '\n')
    return found, summary


def check_all(root, base, log_path, *, environment=None, timeout=3600):
    """The whole corpus through the lane's adapter, as the gate's `conformance` stage runs it."""
    from card_agent_resources import build_environment
    started = time.monotonic()
    root = Path(root)
    profile = lane(root, base)
    summary = {'lane': profile, 'log': str(log_path)}
    log_path = Path(log_path)
    with log_path.open('w') as log:
        try:
            environment = build_environment(environment)
            found = build_adapter(root, profile, environment, log, timeout)
            if not found:
                # Both boundaries, as the gate's conformance stage runs them (`verify.py`).
                command = ('bash', 'scripts/run-conformance.sh', LANES[profile][1], PLAYER_VIEW,
                           '--oracle-pack', str(root / supported_pack.pack_path(root)))
                found = run(command, root, environment, log, timeout, log_path.with_suffix('.measurements.jsonl'))
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            log.write(f'conformance could not run: {error}\n')
            found = [{'check': CHECK, 'message': f'the conformance corpus could not be run: {error}'}]
        summary['seconds'] = round(time.monotonic() - started, 1)
        log.write(json.dumps({**summary, 'findings': len(found)}) + '\n')
    return found, summary


def main(arguments=None):
    """By hand: `card_agent_integrator_conformance.py ROOT BASE LOG [all]`."""
    root, base, log, *rest = (arguments or sys.argv[1:])
    check = check_all if rest == ['all'] else check_changed
    args = (Path(root).resolve(), base) + (() if rest == ['all'] else (None,)) + (Path(log).resolve(),)
    found, summary = check(*args, environment=dict(os.environ))
    print(json.dumps({'summary': summary, 'findings': found}, indent=1))
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
