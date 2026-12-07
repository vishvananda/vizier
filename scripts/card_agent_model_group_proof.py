"""Optional trusted-runner journal for every separately owned model group.

The journal lives outside editor worktrees and is never passed to the model.
It reports a census, not a cleanup action or an elapsed-time release policy.
"""

import json
import os
from pathlib import Path
import uuid

import card_agent_draft as draft
from card_agent_process import inspect_group

ENV = 'VIZIER_CARD_MODEL_GROUP_PROOF'
CONTRACT = 'card-agent-model-group-proof-v1'


def binding(job, attempt):
    return {**draft.job_binding(job), 'attempt_id': draft.identifier(attempt)}


def initialize(path, job, attempt):
    with Path(path).open('x') as stream:
        stream.write(json.dumps({'contract': CONTRACT, 'binding': binding(job, attempt)}) + '\n')


def prepare(paths, job):
    raw = os.environ.get(ENV)
    if raw is None:
        return None
    path = Path(raw)
    if not path.is_absolute() or path.is_symlink() or path.resolve() != path:
        raise ValueError('model group proof needs a private absolute runner path')
    for name in ('worktree', 'analysis'):
        if name in paths and path.is_relative_to(Path(paths[name]).resolve()):
            raise ValueError('model group proof cannot be editor-writable')
    expected = binding(job, job.get('attempt_id', job['job_id']))
    rows = draft.read_bounded(path).decode().splitlines()
    if not rows or json.loads(rows[0]) != {'contract': CONTRACT, 'binding': expected}:
        raise ValueError('model group proof assignment/attempt changed')
    return path


def append(path, value):
    with path.open('a') as stream:
        stream.write(json.dumps(value, sort_keys=True) + '\n')
        stream.flush()
        os.fsync(stream.fileno())


def started(path, group):
    if path is None:
        return None
    value = {'invocation': uuid.uuid4().hex, 'pgid': group}
    append(path, {'kind': 'started', **value})
    return value


def no_model(path):
    """The attempt ended without starting a model, so there is no group to prove stopped."""
    if path is not None:
        append(path, {'kind': 'no-model'})


def finished(path, invocation):
    if path is not None and invocation is not None:
        append(path, {'kind': 'finished', **invocation, **inspect_group(invocation['pgid'])})


def header_only(path, job, attempt):
    """Whether the journal is complete and exactly its binding header: nothing was ever started or recorded."""
    try:
        raw = draft.read_bounded(Path(path)).decode()
        return raw.endswith('\n') and [json.loads(line) for line in raw.splitlines()] == [
            {'contract': CONTRACT, 'binding': binding(job, attempt)}]
    except (OSError, ValueError, KeyError, TypeError):
        return False


def observations(path, job, attempt, *, require_finished=True):
    """Default requires completion; recovery may reinspect exact recorded starts.

    Missing, partial or mismatched journals never supply a stop proof.
    """
    try:
        raw = draft.read_bounded(Path(path)).decode()
        if not raw.endswith('\n'):
            raise ValueError('partial model group proof')
        rows = [json.loads(line) for line in raw.splitlines()]
        if not rows or rows[0] != {'contract': CONTRACT, 'binding': binding(job, attempt)}:
            raise ValueError('model group proof assignment/attempt changed')
        if rows[1:] == [{'kind': 'no-model'}]:
            return []
        starts, ends = {}, {}
        for row in rows[1:]:
            invocation = row['invocation']
            if row['kind'] == 'started':
                if invocation in starts or type(row['pgid']) is not int or row['pgid'] <= 0:
                    raise ValueError('duplicate or invalid model invocation')
                starts[invocation] = row['pgid']
            elif row['kind'] == 'finished':
                if (invocation in ends or starts.get(invocation) != row['pgid'] or
                        type(row.get('stopped')) is not bool or not isinstance(row.get('evidence'), str)):
                    raise ValueError('model group completion changed')
                ends[invocation] = row
            else:
                raise ValueError('unknown model group event')
        if not starts or require_finished and set(starts) != set(ends):
            raise ValueError('model invocation missing or not finished')
        return [{**ends.get(invocation, {'invocation': invocation, 'pgid': pgid, 'stopped': False,
                  'evidence': 'model completion not retained'}), 'artifact': str(path)}
                for invocation, pgid in starts.items()]
    except (OSError, ValueError, KeyError, TypeError) as error:
        return [{'stopped': False, 'artifact': str(path), 'evidence': str(error)[:1500]}]
