"""Recover local integration ownership from retained same-host stop evidence."""

import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

import card_agent_integrator_lease as lease
from card_agent_process import inspect_group
from workflow_test_lane import binding
from card_agent_paths import ROOT

PIN_REASON = 'run recovery on the owning host using its exact clean executor pin'


def boot_identity():
    if sys.platform == 'linux':
        value = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
        if re.fullmatch('[0-9a-f-]{36}', value):
            return 'linux:' + value
    elif sys.platform == 'darwin':
        value = subprocess.check_output(('sysctl', '-n', 'kern.boottime'), text=True, timeout=2)
        match = re.search(r'sec\s*=\s*(\d+),\s*usec\s*=\s*(\d+)', value)
        if match:
            return 'darwin:' + ':'.join(match.groups())
    raise ValueError('cannot establish this host boot identity; retain process ownership')


def process_identity():
    return {'host': platform.node(), 'pid': os.getpid(), 'boot': boot_identity()}


def owner_alive(pid):
    if type(pid) is not int or pid <= 0:
        raise ValueError('retained wrapper lacks an exact positive process identity')
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def descendant_executor(executor, commit):
    """The running checkout descends from the record's pin: the same state lineage."""
    if not re.fullmatch('[0-9a-f]{40}', executor) or not re.fullmatch('[0-9a-f]{40}', commit):
        return False
    return subprocess.run(('git', 'merge-base', '--is-ancestor', executor, commit), cwd=ROOT,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60).returncode == 0


def live_processes():
    """Every live process on this host: pid, parent, command line and cwd (None where unreadable)."""
    rows = []
    if sys.platform == 'linux':
        for entry in Path('/proc').iterdir():
            if not entry.name.isdigit():
                continue
            try:
                stat = (entry / 'stat').read_text()
                command = (entry / 'cmdline').read_bytes().replace(b'\0', b' ').decode(errors='replace').strip()
            except OSError:
                continue  # exited while the census ran
            state, parent = stat.rsplit(')', 1)[1].split()[:2]
            if state == 'Z':
                continue
            try:
                cwd = os.readlink(entry / 'cwd')
            except OSError:
                cwd = None
            rows.append({'pid': int(entry.name), 'ppid': int(parent), 'command': command, 'cwd': cwd})
        return rows
    if sys.platform == 'darwin':
        listing = subprocess.run(('ps', '-axo', 'pid=,ppid=,stat=,command='), text=True, check=True,
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10).stdout
        cwds, pid = {}, None
        files = subprocess.run(('lsof', '-nP', '-a', '-d', 'cwd', '-F', 'pn', '-u', str(os.getuid())),
                               text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30).stdout
        for line in files.splitlines():
            if line.startswith('p'):
                pid = int(line[1:])
            elif line.startswith('n') and pid is not None:
                cwds[pid] = line[1:]
        for line in listing.splitlines():
            fields = line.split(None, 3)
            if len(fields) < 3 or not fields[0].isdigit() or not fields[1].isdigit():
                raise ValueError('malformed host process census')
            if fields[2].startswith('Z'):
                continue
            number = int(fields[0])
            rows.append({'pid': number, 'ppid': int(fields[1]), 'command': fields[3] if len(fields) > 3 else '',
                         'cwd': cwds.get(number)})
        return rows
    raise ValueError('host-wide process census is unsupported on this platform')


def host_census(needles):
    """Which live processes name any needle in their command line or cwd.

    This process and its ancestors are excluded: the operator's shell names the
    record it is recovering. Nothing else may name the turn.
    """
    rows = live_processes()
    if not rows or not any(row['pid'] == os.getpid() for row in rows):
        raise ValueError('host process census is incomplete; it does not list this process')
    parents = {row['pid']: row['ppid'] for row in rows}
    excluded, pid = [], os.getpid()
    while pid and pid not in excluded:
        excluded.append(pid)
        pid = parents.get(pid)
    matches = [row for row in rows if row['pid'] not in excluded and any(
        needle in row['command'] or (row['cwd'] is not None and needle in row['cwd']) for needle in needles)]
    return {'method': f'{sys.platform} host-wide command-line and cwd census', 'needles': list(needles),
            'processes': len(rows), 'unreadable_cwd': sum(row['cwd'] is None for row in rows),
            'excluded': excluded, 'matches': matches}


def read(path, limit):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > limit:
        raise ValueError('recovery requires bounded regular local evidence: ' + str(path))
    return path.read_bytes()


def journal_lifecycle(rows, token):
    """Owned groups this token journaled: those still pending a finish and those finished."""
    pending, finished = set(), set()
    for row in rows:
        if row.get('token') != token:
            continue  # Older released attempts may share this append-only journal.
        group = row.get('pgid')
        if type(group) is not int or group <= 0:
            raise ValueError('invalid owned process group in the retained journal')
        if row.get('kind') == 'started':
            pending.add(group)
            finished.discard(group)
        elif row.get('kind') == 'finished' and group in pending and type(row.get('stopped')) is bool:
            # Journaled as finished, stopped or not: either way it is an exact group the census can check.
            pending.remove(group)
            finished.add(group)
        else:
            raise ValueError('incomplete or ambiguous local process lifecycle journal')
    return pending, finished


def retained_evidence(result, state, path, intent, journal):
    """A wrapper that wrote its final census: the journal and that census must agree."""
    final = json.loads(state.get('quiescence', {}).get('evidence', '{}'))
    groups = final.get('groups', [])
    # The final inventory must be complete, not already quiet: a group that was still live when the
    # wrapper looked (a browser's helpers, a moment after it exited) is named there, and the fresh
    # census below is what decides whether it has stopped since.
    if not groups or any(type(item.get('pgid')) is not int for item in groups):
        return {**result, 'reason': 'retained final child observations do not establish a complete inventory'}
    rows = [json.loads(line) for line in read(journal, 8 * 1024 * 1024).splitlines() if line.strip()]
    pending, finished = journal_lifecycle(rows, intent['token'])
    if pending or finished != {item['pgid'] for item in groups}:
        return {**result, 'reason': 'journal and final child inventory differ; retain ownership'}
    fresh = [inspect_group(group) for group in sorted(finished)]
    if any(item['stopped'] is not True for item in fresh):
        return {**result, 'reason': 'owned groups remain live or their census is unavailable', 'groups': fresh}
    return {'groups': fresh, 'journal_sha256': hashlib.sha256(read(journal, 8 * 1024 * 1024)).hexdigest()}


def killed_evidence(result, path, intent, journal, lineage, reason):
    """A wrapper killed before its final census: fresh censuses of its groups and of the whole host.

    The journal need not be complete. A group journaled `started` without a
    `finished` is exactly what a SIGKILL between the two leaves, and a child
    spawned but not yet journaled is what the host-wide census is for: no live
    process may name the token, the round directory or the batch.
    """
    raw = read(journal, 8 * 1024 * 1024) if journal.exists() else b''
    rows = [json.loads(line) for line in raw.splitlines() if line.strip()]
    pending, finished = journal_lifecycle(rows, intent['token'])
    fresh = [inspect_group(group) for group in sorted(pending | finished)]
    if any(item['stopped'] is not True for item in fresh):
        return {**result, 'reason': 'owned groups remain live or their census is unavailable', 'groups': fresh}
    batch = intent['request']['batch']
    try:
        census = host_census((intent['token'], str(path.parent), batch))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        return {**result, 'reason': 'host-wide process census unavailable; retain ownership: ' + str(error)[:500]}
    if census['matches']:
        return {**result, 'reason': 'live processes still name this turn; retain ownership', 'host_census': census}
    return {'recovery': 'killed-running', 'groups': fresh,
            'journal': {'started': len(pending | finished), 'unfinished': sorted(pending),
                        'sha256': hashlib.sha256(raw).hexdigest() if journal.exists() else None},
            'host_census': census, 'executor': lineage,
            'basis': 'the owning wrapper is dead on the same boot, every journaled group is stopped and '
                     'no live process names the token, round directory or batch',
            'operator_reason': reason}


def inspect(config, path, *, reason=None):
    """No signals, database writes, TTLs, new reservations or model turns."""
    path = Path(path)
    state_root = Path(config['state_dir']).resolve()
    if not path.is_absolute() or path.is_symlink() or not path.resolve().is_relative_to(state_root):
        raise ValueError('recover only an exact resource record inside this worker state directory')
    raw = read(path, 4 * 1024 * 1024)
    state = json.loads(raw)
    tools = binding(ROOT)
    intent = state['intent']
    result = {'status': 'held', 'record': str(path), 'token': intent['token'],
              'record_sha256': hashlib.sha256(raw).hexdigest()}
    exact = intent['executor'] == tools['commit'] and intent['tooling_input_digest'] == tools['input_digest']
    if intent['host'] != platform.node() or not tools['clean_inputs']:
        return {**result, 'reason': PIN_REASON}
    if not exact:
        # The pin whose stop killed a running turn is by definition no longer the one running. A record
        # that wrote its own final census keeps its exact binding.
        if state['phase'] != 'running' or not descendant_executor(intent['executor'], tools['commit']):
            return {**result, 'reason': PIN_REASON + (', or for a killed running wrapper a descendant of that pin'
                                                     if state['phase'] == 'running' else '')}
    lineage = {'record': intent['executor'], 'recovering': tools['commit'], 'lineage': 'exact' if exact else 'descendant'}
    if state['phase'] == 'released':
        return {**result, 'status': 'released'}
    if state.get('resource', {}).get('intent') != intent:
        return {**result, 'reason': 'no exact acquired resource is retained; reconcile the acquisition response'}
    if state['phase'] == 'finished':
        if state.get('quiescence', {}).get('stopped') is not True:
            return {**result, 'reason': 'finished ownership lacks retained quiescence'}
        return {**result, 'status': 'recoverable', 'quiescence': state['quiescence']}
    owner = state.get('owner_process')
    if (not owner or owner.get('host') != intent['host'] or not isinstance(owner.get('boot'), str)
            or not re.fullmatch(r'linux:[0-9a-f-]{36}|darwin:\d+:\d+', owner['boot'])):
        return {**result, 'reason': 'legacy ownership lacks a durable wrapper identity; retain it for checked handoff'}
    boot = boot_identity()
    if boot != owner['boot']:
        evidence = {'host': platform.node(), 'previous_boot': owner['boot'], 'current_boot': boot,
                    'reason': 'owning host rebooted after the durable resource intent'}
    else:
        if owner_alive(owner['pid']):
            return {**result, 'reason': 'the owning wrapper PID is still present; do not reclaim its capacity'}
        journal = path.with_suffix('.groups.jsonl')
        if state['phase'] == 'retained':
            evidence = retained_evidence(result, state, path, intent, journal)
        else:
            evidence = killed_evidence(result, path, intent, journal, lineage, reason)
        if evidence.get('status') == 'held':
            return evidence
        evidence.update(host=platform.node(), boot=boot, owner_process=owner)
    proof = {'stopped': True, 'evidence': json.dumps({'contract': 'local-integrator-recovery-v1',
              'record_sha256': result['record_sha256'], **evidence}, sort_keys=True)}
    return {**result, 'status': 'recoverable', 'quiescence': proof,
            **({'recovery': evidence['recovery']} if 'recovery' in evidence else {})}


def recover(config, path, *, apply=False, remote_authority=True, reason=None):
    """Caller holds the same local worker lock as model starts and transport."""
    result = inspect(config, path, reason=reason)
    if not apply or result['status'] != 'recoverable':
        return result
    if result.get('recovery') == 'killed-running' and not (isinstance(reason, str) and 1 <= len(reason.strip()) <= 2000):
        raise ValueError('releasing a killed running wrapper needs --reason (1 to 2000 characters); '
                         'the release proof records it')
    path = Path(path)
    raw = read(path, 4 * 1024 * 1024)
    if hashlib.sha256(raw).hexdigest() != result['record_sha256']:
        raise ValueError('resource record changed during checked recovery')
    state = json.loads(raw)
    state.update(phase='finished', quiescence=result['quiescence'])
    lease.save(path, state)  # A lost RPC response replays these exact bytes.
    lease.recover_finished(config, path, remote_authority=remote_authority)
    return {**result, 'status': 'released'}
