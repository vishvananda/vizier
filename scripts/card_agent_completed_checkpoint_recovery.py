"""Operator recovery of a completed checkpoint whose wrapper was interrupted.

This narrow path grants no acceptance credit. It requires a complete Codex turn,
no unfinished commands, a clean checkpoint, stopped journaled groups and an
independent census of open files in the batch before releasing its reservation.
The regular local recovery remains the path for retained final stop evidence.
"""

import hashlib
import json
import os
from pathlib import Path
import pwd
import subprocess
import card_agent_store as store
from card_agent_store import sha256_bytes as digest


def read(path, limit=16 * 1024 * 1024):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > limit:
        raise ValueError('recovery requires bounded regular evidence: ' + str(path))
    return path.read_bytes()


def completed_turn(log, output, expected_thread):
    events = [json.loads(line) for line in log.splitlines() if line.strip()]
    pending, messages, threads = set(), [], []
    for event in events:
        kind, item = event.get('type'), event.get('item', {})
        if kind in ('error', 'turn.failed'):
            raise ValueError('turn contains failure evidence')
        if kind == 'thread.started':
            threads.append(event.get('thread_id'))
        if kind == 'item.started' and item.get('type') == 'command_execution':
            pending.add(item['id'])
        if kind == 'item.completed' and item.get('type') == 'command_execution':
            pending.discard(item['id'])
        if kind == 'item.completed' and item.get('type') == 'agent_message':
            messages.append(item['text'])
    if (not events or events[-1].get('type') != 'turn.completed' or pending
            or threads != [expected_thread] or not messages
            or json.loads(messages[-1]) != json.loads(output)):
        raise ValueError('need the exact terminal reply, thread and completed commands')
    return json.loads(output)


def journal_model(raw, token, attempt):
    started, finished = {}, set()
    for line in raw.splitlines():
        row = json.loads(line)
        if row.get('token') != token:
            continue
        group = row.get('pgid')
        if type(group) is not int or group <= 0:
            raise ValueError('invalid process journal group')
        if row.get('kind') == 'started' and group not in started:
            started[group] = row
        elif row.get('kind') == 'finished' and group in started and group not in finished and row.get('stopped') is True:
            finished.add(group)
        else:
            raise ValueError('ambiguous or unfinished process journal')
    pending = set(started) - finished
    if len(pending) != 1:
        raise ValueError('only one completed model may lack its wrapper finish record')
    argv = started[pending.pop()].get('command', [])
    expected = str(attempt / 'output.json')
    if (argv[:2] != ['codex', 'exec'] or argv.count('--output-last-message') != 1
            or argv[argv.index('--output-last-message') + 1] != expected):
        raise ValueError('pending group is not this exact model invocation')
    return sorted(started)


def open_files(root):
    result = subprocess.run(['lsof', '-nP', '-u', pwd.getpwuid(os.getuid()).pw_name, '-Fpcn'],
                            capture_output=True, text=True, timeout=30, check=True)
    if result.stderr.strip() or not result.stdout.startswith('p'):
        raise ValueError('open-file census is unavailable or incomplete')
    matches = [line[1:] for line in result.stdout.splitlines() if line.startswith('n')
               and (line[1:] == str(root) or line[1:].startswith(str(root) + '/'))]
    if matches:
        raise ValueError('batch still has open files; retain ownership')
    return {'method': 'current-user lsof complete census', 'batch': str(root), 'open_files': 0}


def inspect(config, record, attempt, pinned):
    lease, recovery, worker, sessions, checkpoint, binding = pinned
    record, attempt = Path(record), Path(attempt)
    state_root = Path(config['state_dir']).resolve()
    if (not record.is_absolute() or record.resolve() != record
            or not record.is_relative_to(state_root) or attempt.parent != record.parent
            or attempt.resolve() != attempt or not attempt.name.startswith('attempt-')):
        raise ValueError('use an exact attempt and resource inside the worker state')
    original = read(record)
    state = json.loads(original)
    intent = state['intent']
    tools = binding(recovery.ROOT)
    owner = state.get('owner_process', {})
    if (state['phase'] != 'running' or intent['backend'] != 'codex'
            or intent['host'] != recovery.platform.node() or owner.get('host') != intent['host']
            or owner.get('boot') != recovery.boot_identity() or recovery.owner_alive(owner.get('pid'))
            or intent['executor'] != tools['commit'] or not tools['clean_inputs']
            or intent['tooling_input_digest'] != tools['input_digest']
            or state.get('resource', {}).get('intent') != intent):
        raise ValueError('requires an interrupted wrapper on its exact clean owner executor and boot')
    if any((record.parent / name).exists() for name in ('proposed.json', 'ready.json', 'submitted.json')):
        raise ValueError('use existing completed transport recovery instead')
    batch = record.parent.parent
    thread = sessions.read(batch, 'codex')
    if not thread:
        raise ValueError('missing retained provider thread')
    log, output = read(attempt / 'agent.log'), read(attempt / 'output.json')
    report = completed_turn(log, output, thread['thread_id'])
    request = json.loads(read(record.parent / 'request.json'))
    if any(request.get(key) != value for key, value in intent['request'].items()):
        raise ValueError('request differs from reserved turn')
    checked = checkpoint.check(batch / 'worktree', request, report)
    journal = read(record.with_suffix('.groups.jsonl'))
    groups = journal_model(journal, intent['token'], attempt)
    census = [recovery.inspect_group(group) for group in groups]
    if any(item.get('stopped') is not True for item in census):
        raise ValueError('journaled groups are live or census is unavailable')
    files = open_files(batch)
    evidence = {'contract': 'completed-checkpoint-recovery-v1', 'host': intent['host'],
                'owner_process': owner, 'groups': census, 'open_files': files,
                'record_sha256': store.sha256_bytes(original), 'journal_sha256': store.sha256_bytes(journal),
                'agent_log_sha256': store.sha256_bytes(log), 'output_sha256': store.sha256_bytes(output),
                'attempt': str(attempt), 'checkpoint': checked, 'thread': thread['thread_id']}
    if read(record) != original or read(record.with_suffix('.groups.jsonl')) != journal:
        raise ValueError('ownership changed during inspection')
    return state, report, checked, evidence


def recover(config, record, attempt, pinned, reason, apply=False):
    lease, _, worker, _, _, _ = pinned
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('record an operator reason of 1 to 2000 characters')
    with worker.worker_lock(config):
        state, report, checked, evidence = inspect(config, record, attempt, pinned)
        result = {'status': 'recoverable', 'token': state['intent']['token'], 'evidence': evidence}
        if not apply:
            return result
        record = Path(record)
        proof = {'stopped': True, 'evidence': json.dumps({**evidence, 'operator_reason': reason}, sort_keys=True)}
        # Keep the original crashed record. Replay uses the existing identical
        # release proof if the remote response is lost. "finished" describes
        # process ownership, never model success or validation acceptance.
        lease.save(record.with_name('completed-checkpoint-recovery.json'), {**result, 'reason': reason})
        lease.save(record.with_name('completed-checkpoint-original.json'), state)
        state.update(phase='finished', quiescence=proof)
        lease.save(record, state)
        lease.recover_finished(config, record)
        # Only a checked unverified checkpoint is transported. The coordinator
        # retains it and retargets through its normal lineage/acceptance checks.
        response = worker.publish_and_submit(config, record.parent, state['intent']['request']['batch'],
                    state['intent']['request']['round'], checked['commit'], report, Path(config['state_dir']) / 'repo')
        return {**result, 'status': 'checkpoint-submitted', 'response': response}
