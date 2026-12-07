"""Codex integrator usage, read on the host where the worker ran.

Which threads an integrator worker's state assigns, and what each one's
rollout cost. Apart from `card_agent_usage` this module uses only the standard
library, so the dashboard can send both to the staging host over SSH and parse
rollouts there, beside the worker that wrote them. Rollouts are cumulative
across retries and successor batches, so each assigned thread counts once.
"""

import json
import os
from pathlib import Path

from card_agent_usage import parse_rollout, THREAD, TOKENS, totals

STATUS_BYTES = 4 * 1024 * 1024


def document(path, root):
    """One bounded status file inside the worker's state."""
    if path.is_symlink() or not path.resolve().is_relative_to(root) or path.stat().st_size > STATUS_BYTES:
        raise ValueError('integration status requires a bounded local regular file')
    value = json.loads(path.read_text())
    if not isinstance(value, dict):
        raise ValueError('integration status requires an object')
    return value


def assigned_threads(root):
    """Codex threads the worker's batches name, and how many records could not be read."""
    threads, unavailable = set(), 0
    paths = list(root.glob('batches/*/threads/codex.json'))
    paths += list(root.glob('batches/*/thread.json'))
    paths += list(root.glob('batches/*/round-*/attempt-*/execution.json'))
    for path in paths:
        try:
            value = document(path, root)
            if value.get('backend') != 'codex':
                continue
            thread = value.get('thread_id')
            if not isinstance(thread, str) or not THREAD.fullmatch(thread):
                raise ValueError('invalid assigned thread')
            threads.add(thread)
        except (OSError, ValueError, TypeError):
            unavailable += 1
    # A first invocation has no completion receipt yet. Its opening event
    # identifies the assigned session before any prompt/tool text follows.
    for path in root.glob('batches/*/round-*/attempt-*/agent.log'):
        try:
            if path.is_symlink() or not path.resolve().is_relative_to(root):
                raise ValueError('assigned log leaves local state')
            with path.open() as stream:
                event = json.loads(stream.readline(4096))
            if isinstance(event, dict) and event.get('type') == 'thread.started':
                thread = event.get('thread_id')
                if isinstance(thread, str) and THREAD.fullmatch(thread):
                    threads.add(thread)
        except (OSError, ValueError, UnicodeError):
            continue  # Partial/non-Codex opening output carries no identity.
    return threads, unavailable


def sessions_home():
    return Path(os.environ.get('CODEX_HOME', str(Path.home() / '.codex'))) / 'sessions'


def rollout(sessions, thread):
    matches = list(sessions.glob(f'*/*/*/*-{thread}.jsonl'))
    if len(matches) != 1:
        raise ValueError('assigned rollout is missing or ambiguous')
    path = matches[0]
    if path.is_symlink() or not path.resolve().is_relative_to(sessions.resolve()):
        raise ValueError('assigned rollout leaves sessions')
    return path


def fingerprint(path):
    stat = path.stat()
    return [stat.st_ino, stat.st_size, stat.st_mtime_ns]


def scan(state, known, budget, sessions=None):
    """Receipts for the assigned threads whose rollout changed since `known`.

    `known` maps a thread to the fingerprint its caller already holds a receipt
    for; that thread comes back with its fingerprint only. A thread past the
    byte budget comes back `pending`, to be parsed on a later call, so one
    call never parses every retained rollout at once. The first changed
    rollout is always parsed, however large.
    """
    sessions = sessions or sessions_home()
    root = Path(state).resolve(strict=True)
    threads, unavailable = assigned_threads(root)
    result = {}
    for thread in sorted(threads):
        try:
            path = rollout(sessions, thread)
            current = fingerprint(path)
            if known.get(thread) == current:
                result[thread] = {'fingerprint': current}
            elif budget <= 0:
                result[thread] = {'fingerprint': current, 'pending': True}
            else:
                budget -= current[1]
                result[thread] = {'fingerprint': current, 'receipt': parse_rollout(path, thread)}
        except (OSError, ValueError, TypeError):
            result[thread] = {'receipt': None}
    return {'threads': result, 'unavailable': unavailable}


def summary(receipts, unknown):
    """Sanitized totals and per-model spend of the assigned threads' receipts."""
    models = {}
    total = totals(receipts)
    for receipt in receipts:
        for model in receipt.get('models', []):
            name = model.get('model') or 'Unrecorded model'
            group = models.setdefault(name, {'model': name, 'estimated_usd': 0.0,
                                            'input_tokens': 0, 'output_tokens': 0})
            for key in ('estimated_usd', 'input_tokens', 'output_tokens'):
                group[key] += model.get(key, 0)
    sessions = len(receipts) + unknown
    unknown += total['unknown_attempts']
    return {'estimated_usd': total['estimated_usd'], 'sessions': sessions,
            'recorded_sessions': total['recorded_attempts'], 'unknown_sessions': unknown,
            'partial': bool(unknown or total['partial_attempts']),
            **{key: total[key] for key in TOKENS},
            'models': sorted(models.values(), key=lambda model: model['model'])}
