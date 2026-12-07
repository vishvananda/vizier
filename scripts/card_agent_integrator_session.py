"""Provider-bound integrator continuations and per-invocation accounting."""

import json
from pathlib import Path
import re

import card_agent_profiles as profiles

THREAD = re.compile(r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}')


def path(directory, backend):
    if backend not in profiles.BACKENDS:
        raise ValueError('unknown integrator session backend')
    return Path(directory) / 'threads' / f'{backend}.json'


def read(directory, backend):
    for candidate in (path(directory, backend), Path(directory) / 'thread.json'):
        if candidate.is_file():
            value = json.loads(candidate.read_text())
            if (isinstance(value, dict) and value.get('backend') == backend
                    and isinstance(value.get('thread_id'), str) and THREAD.fullmatch(value['thread_id'])):
                return value
    return None


def save(directory, backend, value):
    destination = path(directory, backend)
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_suffix('.tmp')
    temporary.write_text(json.dumps({**value, 'backend': backend}, indent=2) + '\n')
    temporary.replace(destination)


def inherit(directory, request, backend):
    """Carry a provider session through the executor's retained successor link."""
    directory = Path(directory)
    if read(directory, backend):
        return None
    # A manifest can carry an older transition's amendment beside the newest (a retarget of a batch re-scoped
    # after a drop keeps the drop's): follow the one naming the checked immediate predecessor.
    found = [key for key in ('target_reconciliation', 'packet_drop', 'scope_amendment') if request['manifest'].get(key)]
    chain = request.get('continuation_batches')
    if isinstance(chain, list) and chain:
        found = [key for key in found if request['manifest'][key].get('prior_batch') == chain[0]] or found
    for key in found[:1]:
        previous = request['manifest'][key]
        if previous:
            identity = previous['prior_batch']
            if not isinstance(identity, str) or not re.fullmatch('[0-9a-f]{24}', identity):
                raise ValueError('predecessor must be an exact batch identity')
            # Automatic forward merges have no local model directory. Follow
            # only the coordinator's checked predecessor chain to find the
            # most recent session on this provider; never scan unrelated jobs.
            from card_agent_optimistic_retarget import MAX_LINEAGE_BATCHES
            lineage = request.get('continuation_batches', [identity])
            if (not isinstance(lineage, list) or not lineage or len(lineage) >= MAX_LINEAGE_BATCHES
                    or lineage[0] != identity
                    or any(not isinstance(item, str) or not re.fullmatch('[0-9a-f]{24}', item)
                           for item in lineage)
                    or len(set(lineage)) != len(lineage) or directory.name in lineage):
                raise ValueError('continuation needs the checked ordered predecessor chain')
            selected, record = identity, None
            for candidate in lineage:
                record = read(directory.parent / candidate, backend)
                if record:
                    selected = candidate
                    break
            parent = directory.parent / selected
            handoff = {'prior_batch': identity, 'prior_commit': previous['prior_commit'],
                       'prior_directory': str(parent), 'reason': key,
                       'session_batch': selected if record else None,
                       'instructions': 'Continue the retained diagnosis. The current TASK replaces the '
                                       'previous target and obligations; rerun its exact preflight.'}
            if record:
                save(directory, backend, {**record, 'continued_from': handoff})
            return handoff
    legacy = directory / 'thread.json'
    others = [p for p in (directory / 'threads').glob('*.json') if p != path(directory, backend)]
    if legacy.is_file() or others:
        return {'reason': 'backend-change', 'prior_directory': str(directory),
                'instructions': 'Start on the existing worktree with the complete TASK. Read retained '
                                'round output and diagnostics here as needed. The previous provider '
                                'session is retained and must not be passed to this backend.'}
    return None


def codex_events(log, expected=None):
    thread = expected
    usage = {'input_tokens': 0, 'cached_input_tokens': 0, 'output_tokens': 0}
    turns = 0
    with Path(log).open() as stream:
        for line in stream:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if not isinstance(event, dict):
                continue
            if event.get('type') == 'thread.started':
                found = event.get('thread_id')
                if not isinstance(found, str) or not THREAD.fullmatch(found) or thread and found != thread:
                    raise ValueError('Codex emitted a different or invalid integrator thread')
                thread = found
            elif event.get('type') == 'turn.completed':
                value = event.get('usage')
                if (not isinstance(value, dict) or any(type(value.get(k, 0)) is not int
                                                     or value.get(k, 0) < 0 for k in usage)):
                    raise ValueError('invalid Codex turn usage')
                for key in usage:
                    usage[key] += value.get(key, 0)
                turns += 1
    return {'thread_id': thread, 'usage': usage if turns else None, 'completed_turns': turns}
