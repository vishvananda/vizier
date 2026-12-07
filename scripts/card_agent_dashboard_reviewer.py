"""Public status of local staging reviewers, backed by a fresh process census."""

import os
from pathlib import Path
import platform
import re
import subprocess

from card_agent_dashboard_integrator import document, iso, probe_failed


def census():
    return subprocess.check_output(('ps', '-axo', 'uid=,pid=,stat=,command='),
                                   text=True, timeout=2).splitlines()


def execution(line, root):
    fields = line.split(None, 3)
    if len(fields) != 4 or fields[0] != str(os.getuid()) or fields[2].startswith('Z'):
        return None
    args = fields[3].split()
    if (len(args) < 3 or Path(args[1]).name != 'card-agent-claude.py' or args[2] != 'exec'):
        return None
    output = Path(args[args.index('--output') + 1])
    relative = output.resolve().relative_to(root)
    parts = relative.parts
    if (len(parts) != 5 or parts[0] != 'batches' or not re.fullmatch('[0-9a-f]{24}', parts[1])
            or not re.fullmatch('review-[0-9a-f]{12}', parts[2])
            or parts[3:] != ('transport', 'result.json')):
        return None
    model, effort = (args[args.index(flag) + 1] for flag in ('--model', '--effort'))
    if (not re.fullmatch('[~A-Za-z0-9][A-Za-z0-9._:/-]{0,127}', model)
            or not re.fullmatch('[A-Za-z0-9._-]{1,40}', effort)):
        return None
    prepared = output.parent.parent / 'prepared.json'
    value = document(prepared, root)
    if not value.get('job', {}).get('job_id', '').startswith('optimistic-review-' + parts[1] + '-remote-'):
        return None
    log = output.parent / 'claude-events.jsonl'
    activity = log.stat().st_mtime if log.is_file() and not log.is_symlink() else None
    return {'id': parts[2], 'kind': 'staging-reviewer', 'route': 'staging', 'role': 'reviewer',
            'worker': platform.node(), 'model': model, 'effort': effort,
            'subject': 'Card integration review · ' + parts[1][:12], 'stage': 'Semantic review',
            'batch': parts[1], 'started_at': iso(prepared.stat().st_mtime),
            'activity_at': iso(activity) if activity is not None else None}


def read(state):
    if state is None:
        return {'status': 'not configured', 'executions': []}
    try:
        root = Path(state).resolve(strict=True)
        rows, unavailable = [], 0
        for line in census():
            try:
                row = execution(line, root)
                if row is not None:
                    rows.append(row)
            except (OSError, ValueError, IndexError, KeyError, TypeError):
                unavailable += 1
        return {'status': 'running' if rows else 'unavailable' if unavailable else 'idle',
                'executions': rows, 'unavailable_records': unavailable}
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        if isinstance(error, subprocess.SubprocessError):
            probe_failed('process census (ps)', error)
        return {'status': 'unavailable', 'executions': []}
