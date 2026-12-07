#!/usr/bin/env python3
"""Re-measure the compliance cases a run measured over their process-CPU budget.

On 2026-10-18 at 17:02 UTC other jobs on alpha held its load average above 85 on 88 cores, and every case's
process CPU rose about threefold (a median ratio of 3.02 over 186 cases measured in two runs). Cases-only batch
16c32c0137 changed two unrelated cases and failed narrow on `set.PLC.heroes-remembered` at 8.295 s against its
6 s limit, a case that measures 2.1 to 2.3 s, and the refusal sent it to a model round that cannot fix load. The
owner expects the load to stay spiky, and the budget (`mtg_compliance.cli._case_limit_seconds`) stays as it is.

So the gate's conformance stage (`run-conformance.sh`) and narrow's case runs
(`card_agent_integrator_conformance`) both pass this run's measurements through `remeasure` before the budget is
read. The cases with a record over its limit run again through the same runner command (adapter, boundary flag,
prepared base, corpus and environment) at one job, at most twice. Before each re-measure, a one-minute load
average above three quarters of the CPUs is waited out, polling every 15 s, for at most five minutes; the
re-measure then runs regardless. Only a passing case is re-measured, and only a passing measurement on the
same clock counts. Each such record is replaced in place by its lowest measurement, with every measurement and
the load average it was taken at (the first one's read as the run ends) kept under `remeasure.measurements`, so
every later reader sees one record per case and boundary, and the gate refuses a case only when every
measurement exceeded its limit (`verify.budget_failures` lists them). A case that passed only on re-measure
stays an optimization follow-up (`verify.test_budget_advisories`). The limits are the runner's and nothing here
changes them. More than 40 cases over budget in one run is a regression, not load noise: none is re-measured,
and each record's `remeasure.skipped` says so in the refusal.
"""

from __future__ import annotations

import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

KIND = 'compliance-case'
PREFIX = 'compliance-case:'
MAX_CASES = 40
ATTEMPTS = 2
LOAD_FRACTION = 0.75
LOAD_POLL_SECONDS = 15.0
LOAD_WAIT_SECONDS = 300.0
SHOWN_LINE = '  re-measure | '


def load_average():
    """The one-minute load average, or None on a platform without one."""
    try:
        return os.getloadavg()[0]
    except (AttributeError, OSError):
        return None


def _number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _limit(record):
    return float(record.get('limit_seconds', 300.0))   # verify.budget_failures' default


def over_limit(record):
    """Whether a measurement is a compliance case over its process-CPU limit, as the gate reads it."""
    return (isinstance(record, dict) and record.get('kind') == KIND and isinstance(record.get('name'), str)
            and record['name'].startswith(PREFIX) and _number(record.get('elapsed_seconds'))
            and float(record['elapsed_seconds']) > _limit(record))


def keys(records):
    """`(name, boundary, occurrence)` per compliance-case record, None for any other line.

    The runner writes one record per case and boundary and names the boundary; a runner from before
    2026-10-18 names none, and writes the native boundary before the PlayerView one in every run, so the
    occurrence matches the same boundary in a re-measure of the same command.
    """
    seen, found = Counter(), []
    for record in records:
        if not (isinstance(record, dict) and record.get('kind') == KIND and isinstance(record.get('name'), str)):
            found.append(None)
            continue
        key = (record['name'], record.get('boundary'))
        found.append((*key, seen[key]))
        seen[key] += 1
    return found


def _parse(line):
    try:
        return json.loads(line)
    except json.JSONDecodeError:
        return None


def _load_text(value):
    return 'load unknown' if value is None else f'load {value:.1f}'


def wait_for_load(log, *, load=None, cpus=None, sleep=time.sleep, clock=time.monotonic):
    """Wait for the load average to drop to LOAD_FRACTION of the CPUs, polling every LOAD_POLL_SECONDS for at most
    LOAD_WAIT_SECONDS; return the load average the re-measure starts at, whatever it is then."""
    load = load or load_average
    cpus = cpus or os.cpu_count() or 1
    threshold = LOAD_FRACTION * cpus
    first = current = load()
    if current is None or current <= threshold:
        return current
    started = clock()
    while current is not None and current > threshold:
        waited = clock() - started
        if waited >= LOAD_WAIT_SECONDS:
            break
        sleep(min(LOAD_POLL_SECONDS, LOAD_WAIT_SECONDS - waited))
        current = load()
    outcome = ('still above it; re-measuring regardless' if current is not None and current > threshold
               else 'below it')
    _write(log, f'{_load_text(first)} was above {threshold:.1f} ({LOAD_FRACTION:g} x {cpus} CPUs); waited '
                f'{clock() - started:.0f} s, {_load_text(current)} is {outcome}')
    return current


def _write(log, line):
    log.write(line + '\n')
    log.flush()


def _run(command, case_ids, environment, timeout, cwd, log):
    """One re-measure: the run's own command at one job over these cases; `(records, exit status)`."""
    argv = (*command, '--jobs', '1', *(item for case in case_ids for item in ('--case', case)))
    with tempfile.TemporaryDirectory(prefix='compliance-remeasure-') as directory:
        timing = Path(directory) / 'measurements.jsonl'
        _write(log, '$ ' + ' '.join(map(str, argv)))
        completed = subprocess.run(argv, cwd=cwd, env={**environment, 'VIZIER_TIMING_FILE': str(timing)},
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=timeout)
        # Indented, so a reader of the stage's output never takes a re-measure's report for the run's own.
        for line in completed.stdout.splitlines():
            _write(log, SHOWN_LINE + line)
        lines = timing.read_text(encoding='utf-8').splitlines() if timing.is_file() else []
    return [_parse(line) for line in lines], completed.returncode


def _measurement(record, load):
    row = {'elapsed_seconds': float(record['elapsed_seconds']), 'load_average': load}
    if _number(record.get('wall_seconds')):
        row['wall_seconds'] = float(record['wall_seconds'])
    return row


def _replace(path, head, tail, records, changed):
    """Rewrite the measurement file with the changed records in their own places, every other line as it was."""
    lines = [*head, *(json.dumps(records[index], sort_keys=True) + '\n' if index in changed else line
                      for index, line in enumerate(tail))]
    temporary = path.with_name(path.name + '.remeasure.tmp')
    temporary.write_text(''.join(lines), encoding='utf-8')
    temporary.replace(path)


def _lines(path, start):
    """The measurement file's lines before `start` and from it. Lines end at newlines only, as `wc -l` counts the
    lines `run-conformance.sh` passes as `start`."""
    parts = path.read_text(encoding='utf-8').split('\n')
    lines = [part + '\n' for part in parts[:-1]] + ([parts[-1]] if parts[-1] else [])
    return lines[:start], lines[start:]


def _case_ids(records, indices):
    return sorted({records[index]['name'][len(PREFIX):] for index in indices})


def _skip(records, over, log):
    """A broad regression: mark every record over its limit, re-measure none."""
    reason = (f'{len(_case_ids(records, over))} cases were over their CPU budget in this run, more than the '
              f'{MAX_CASES} a re-measure retries, and a broad regression is not load noise')
    _write(log, f'{reason}: none is re-measured')
    for index in over:
        records[index] = {**records[index], 'remeasure': {'skipped': reason}}
    return set(over)


def _measure_again(records, eligible, run, log, wait):
    """Up to ATTEMPTS re-measures of the cases still over their limit; every passing measurement on the record's
    own clock per record, and a note for each record a re-measure could not measure."""
    identities = keys(records)
    first = wait.load()   # read as the run ends: the load its last cases ran under
    measured = {index: [_measurement(records[index], first)] for index in eligible}
    notes = {}
    for attempt in range(1, ATTEMPTS + 1):
        pending = [index for index in eligible
                   if min(row['elapsed_seconds'] for row in measured[index]) > _limit(records[index])]
        if not pending:
            break
        selected = _case_ids(records, pending)
        _write(log, f're-measure {attempt} of {ATTEMPTS}: {len(selected)} case(s) over their CPU budget, at one job')
        current = wait_for_load(log, load=wait.load, cpus=wait.cpus, sleep=wait.sleep, clock=wait.clock)
        try:
            fresh, status = run(selected)
        except (OSError, subprocess.SubprocessError) as error:
            note = f're-measure {attempt} of {ATTEMPTS} could not run: {error}'
            _write(log, note + '; the measurements so far stand')
            notes.update(dict.fromkeys(pending, note))
            break
        found = {key: record for key, record in zip(keys(fresh), fresh) if key is not None}
        for index in pending:
            record = found.get(identities[index])
            if (record is None or record.get('passed', status == 0) is not True
                    or record.get('clock') != records[index].get('clock') or not _number(record.get('elapsed_seconds'))):
                notes[index] = f're-measure {attempt} of {ATTEMPTS} gave no passing measurement on the same clock'
                _write(log, f"{records[index]['name']}: {notes[index]}")
                continue
            measured[index].append(_measurement(record, current))
            notes.pop(index, None)
    return measured, notes


def _keep_lowest(records, measured, notes, log):
    """Replace each re-measured record by its lowest measurement, keeping all of them, and log the verdict."""
    for index, rows in measured.items():
        record = records[index]
        lowest = min(rows, key=lambda row: row['elapsed_seconds'])
        detail = {'measurements': rows, **({'note': notes[index]} if index in notes else {})}
        records[index] = {**record, 'elapsed_seconds': lowest['elapsed_seconds'], 'remeasure': detail,
                          **({'wall_seconds': lowest['wall_seconds']} if 'wall_seconds' in lowest else {})}
        verdict = ('passes on re-measure' if lowest['elapsed_seconds'] <= _limit(record)
                   else 'over its limit in every measurement')
        boundary = f" ({record['boundary']})" if isinstance(record.get('boundary'), str) else ''
        _write(log, f"re-measured {record['name']}{boundary}: "
                    + ', '.join(f"{row['elapsed_seconds']:.3f} s CPU at {_load_text(row['load_average'])}" for row in rows)
                    + f'; limit {_limit(record):.3f} s; {verdict}')
    return set(measured)


class _Wait:
    def __init__(self, load, cpus, sleep, clock):
        self.load, self.cpus, self.sleep, self.clock = load, cpus, sleep, clock


def remeasure(path, start, command, environment, log, *, timeout=3600.0, cwd=None, load=None, cpus=None,
              sleep=time.sleep, clock=time.monotonic):
    """Re-measure this run's cases over their CPU budget and keep each record's lowest passing measurement.

    `path` is the measurement file the run appended to and `start` the number of lines earlier runs left in it;
    `command` is the run's runner command without `--jobs` or `--case`. Returns the records it changed.
    """
    path = Path(path)
    if not path.is_file():
        return []
    head, tail = _lines(path, start)
    records = [_parse(line) for line in tail]
    over = [index for index, record in enumerate(records) if over_limit(record)]
    if not over:
        return []
    if len(_case_ids(records, over)) > MAX_CASES:
        changed = _skip(records, over, log)
    else:
        failed = [index for index in over if records[index].get('passed') is False]
        for index in failed:
            _write(log, f"{records[index]['name']} failed in this run; its CPU measurement is not re-measured")
        eligible = [index for index in over if index not in failed]
        measured, notes = _measure_again(
            records, eligible, lambda cases: _run(command, cases, environment, timeout, cwd, log), log,
            _Wait(load or load_average, cpus, sleep, clock))
        changed = _keep_lowest(records, measured, notes, log)
    if changed:
        _replace(path, head, tail, records, changed)
    return [records[index] for index in sorted(changed)]


def main(arguments=None):
    """`compliance_budget_remeasure.py --measurements FILE --from-line N -- RUNNER COMMAND...` (run-conformance.sh)."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--measurements', type=Path, required=True)
    parser.add_argument('--from-line', type=int, default=0)
    parser.add_argument('--timeout', type=float, default=3600.0)
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args(sys.argv[1:] if arguments is None else arguments)
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    if not command or args.from_line < 0:
        parser.error('a runner command after -- and a non-negative --from-line are required')
    remeasure(args.measurements, args.from_line, command, dict(os.environ), sys.stdout, timeout=args.timeout)
    return 0


if __name__ == '__main__':
    sys.exit(main())
