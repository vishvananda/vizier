"""Durable validation spans; measurements never grant validation credit.

Append the start before work and the end after it. An interrupted process leaves
an open span, rather than a misleading zero-cost or successful attempt. Callers
own their output directory/lock; concurrent runs use different journals.
"""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import time
import uuid


CONTRACT = 'validation-timing-v1'


def append(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.is_symlink():
        raise ValueError('timing journal must not be a symlink')
    # O_NOFOLLOW also rejects substitution between the check and open.
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_APPEND | getattr(os, 'O_NOFOLLOW', 0), 0o600)
    with os.fdopen(descriptor, 'a') as stream:
        stream.write(json.dumps(value, sort_keys=True) + '\n')
        stream.flush()
        os.fsync(stream.fileno())


@contextmanager
def span(path, name, *, binding=None, parent=None):
    identity = uuid.uuid4().hex
    started = time.monotonic()
    common = {'contract': CONTRACT, 'id': identity, 'name': name,
              'parent': parent, 'binding': binding or {}}
    result = {'status': 'passed'}
    append(path, {**common, 'event': 'started', 'at': time.time()})
    try:
        yield result
    except BaseException as error:
        result.update(status='interrupted' if isinstance(error, (KeyboardInterrupt, SystemExit)) else 'failed',
                      error=str(error), error_type=type(error).__name__)
        raise
    finally:
        append(path, {**common, 'event': 'finished', 'at': time.time(),
                      'wall_seconds': time.monotonic() - started, **result})


def read(path):
    """Pair events without discarding failed, incomplete, or duplicate attempts."""
    spans = {}
    for line in Path(path).read_text().splitlines():
        value = json.loads(line)
        if value.get('contract') != CONTRACT or value.get('event') not in ('started', 'finished'):
            raise ValueError('unknown validation timing event')
        identity, event = value['id'], value['event']
        item = spans.setdefault(identity, {})
        if event in item:
            raise ValueError('duplicate validation timing event')
        item[event] = value
    results = []
    for item in spans.values():
        if 'started' not in item:
            raise ValueError('validation timing finish has no start')
        start, end = item['started'], item.get('finished')
        if end and any(start[key] != end[key] for key in ('name', 'parent', 'binding')):
            raise ValueError('validation timing span binding changed')
        results.append({'id': start['id'], 'name': start['name'], 'parent': start['parent'],
                        'binding': start['binding'], 'started_at': start['at'],
                        'finished_at': end['at'] if end else None,
                        'wall_seconds': end['wall_seconds'] if end else None,
                        'status': end['status'] if end else 'unfinished'})
    return results
