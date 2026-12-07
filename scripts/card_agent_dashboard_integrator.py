"""Public, read-only projection of locally owned integration turns."""

from datetime import datetime, timezone
import json
from pathlib import Path
import platform
import re
import shlex
import subprocess
import sys
import threading
import time

from card_agent_integrator_recovery import boot_identity, owner_alive


def iso(seconds):
    return datetime.fromtimestamp(seconds, timezone.utc).isoformat()


def probe_failed(probe, error):
    """Record a local host probe that timed out or failed; the snapshot goes on without its field.

    A stalled Mac once let `sysctl -n kern.boottime` hit its 2 s limit, and the TimeoutExpired
    took the whole refresh down with it. One line in the errors log names the probe instead.
    """
    print(f'dashboard probe {probe} failed: {type(error).__name__}: {error}', file=sys.stderr, flush=True)


def host_boot():
    """This host's boot identity, or None when the probe fails."""
    try:
        return boot_identity()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        probe_failed('boot identity (sysctl -n kern.boottime)', error)
        return None


def document(path, root):
    if path.is_symlink() or not path.resolve().is_relative_to(root) or path.stat().st_size > 4 * 1024 * 1024:
        raise ValueError('integration status requires a bounded local regular file')
    value = json.loads(path.read_text())
    if not isinstance(value, dict):
        raise ValueError('integration status requires an object')
    return value


def execution(path, root, boot):
    value = document(path, root)
    if value.get('phase') != 'running':
        return None
    intent, owner = value['intent'], value['owner_process']
    if (owner['host'] != platform.node() or intent['host'] != owner['host']
            or owner['boot'] != boot or not owner_alive(owner['pid'])
            or value.get('resource', {}).get('intent') != intent):
        return None
    request = intent['request']
    batch, number, model = request['batch'], request['round'], intent['model']
    if (not re.fullmatch('[0-9a-f]{24}', batch) or type(number) is not int or number < 1
            or not re.fullmatch('[~A-Za-z0-9][A-Za-z0-9._:/-]{0,127}', model)):
        raise ValueError('invalid integration identity')
    # The worker writes worker-config.json when the model turn starts; before that the round runs its
    # pre-turn checks (narrow gate, preflight) and the record is live without it (2026-10-11).
    configured = path.with_name('worker-config.json').exists()
    config = document(path.with_name('worker-config.json'), root) if configured else {}
    effort = config.get('effort') if config.get('model') == model else None
    if effort is not None and not re.fullmatch('[A-Za-z0-9._-]{1,40}', effort):
        raise ValueError('invalid integration effort')
    logs = [p for p in path.parent.glob('attempt-*/agent.log')
            if not p.is_symlink() and p.resolve().is_relative_to(root)]
    activity = max((p.stat().st_mtime for p in logs), default=None)
    packets = request.get('manifest', {}).get('packets', [])
    cards = sum(len(packet.get('job', {}).get('cards', [])) for packet in packets)
    return {'id': f'integrator-{batch}-{number}', 'kind': 'staging-integrator', 'route': 'staging',
            'role': 'integrator', 'worker': owner['host'], 'model': model, 'effort': effort,
            'subject': f'Card integration · {cards} cards',
            'stage': f'Integrating · round {number}' if configured else f'Pre-turn checks · round {number}',
            'batch': batch, 'started_at': iso(path.stat().st_mtime),
            'activity_at': iso(activity) if activity is not None else None}


def read_integrator(state):
    if state is None:
        return {'status': 'not configured', 'executions': []}
    try:
        root = Path(state).resolve(strict=True)
        paths = sorted(root.glob('batches/*/round-*/turn-resource.json'),
                       key=lambda p: p.stat().st_mtime, reverse=True)[:128]
        boot = host_boot()
        if boot is None:
            # Without this boot's identity no record can be tied to a live owner.
            return {'status': 'unavailable', 'executions': [], 'unavailable_records': len(paths)}
        rows, unavailable = [], 0
        for path in paths:
            try:
                row = execution(path, root, boot)
                if row is not None:
                    rows.append(row)
            except (OSError, ValueError, KeyError, TypeError):
                unavailable += 1
        return {'status': 'running' if rows else 'unavailable' if unavailable else 'idle',
                'executions': rows, 'unavailable_records': unavailable}
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        return {'status': 'unavailable', 'executions': []}


ROW_KEYS = ('id', 'kind', 'route', 'role', 'worker', 'model', 'effort', 'subject', 'stage', 'batch',
            'started_at', 'activity_at')
REMOTE_PROGRAM = ('import json,sys;sys.path.insert(0,sys.argv[1]);import card_agent_dashboard_integrator as d;'
                  'print(json.dumps(d.read_integrator(sys.argv[2])))')


class RemoteIntegrator:
    """Live turns of an integrator worker placed on the staging host.

    Ownership is a PID and a boot identity, which only the worker's own host
    can judge, so the same reader runs there from the pinned executor and only
    its bounded projection comes back. A worker moves between hosts by
    configuration; without this its turns vanish from the dashboard whenever
    it is not on the machine that serves the page."""

    def __init__(self, ssh, executor, state, interval):
        self.ssh, self.executor, self.state, self.interval = ssh, str(executor), str(state), interval
        self.lock, self.checked, self.value = threading.Lock(), 0.0, {'status': 'idle', 'executions': []}

    def read(self):
        command = shlex.join(['python3', '-c', REMOTE_PROGRAM, self.executor + '/scripts', self.state])
        result = subprocess.run(['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', self.ssh, command],
                                text=True, capture_output=True, timeout=15, check=True)
        value = json.loads(result.stdout)
        rows = []
        for row in value['executions'][:8]:
            if any(row.get(key) is not None and (not isinstance(row[key], str) or len(row[key]) > 300)
                   for key in ROW_KEYS):
                raise ValueError('invalid remote integration row')
            # Name the placement host as every other staging worker is named, not its kernel hostname.
            rows.append({**{key: row.get(key) for key in ROW_KEYS}, 'worker': self.ssh})
        if value['status'] not in ('running', 'idle', 'unavailable'):
            raise ValueError('invalid remote integration status')
        return {'status': value['status'], 'executions': rows,
                'unavailable_records': int(value.get('unavailable_records', 0))}

    def get(self):
        with self.lock:
            if time.monotonic() - self.checked >= self.interval:
                try:
                    self.value = self.read()
                except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
                    self.value = {'status': 'unavailable', 'executions': []}
                self.checked = time.monotonic()
            return self.value


def with_remote(result, remote):
    """One integrator view across the hosts a worker may be placed on."""
    rows = [*result['executions'], *remote['executions']]
    status = ('running' if rows else
              'unavailable' if 'unavailable' in (result['status'], remote['status']) else 'idle')
    return {**result, 'status': status, 'executions': rows,
            'unavailable_records': result.get('unavailable_records', 0) + remote.get('unavailable_records', 0)}


def with_reviewers(result, review):
    result = {**result, 'executions': [*result['executions'], *review['executions']],
              'reviewer_status': review['status']}
    if result['executions']:
        result['status'] = 'running'
    elif review['status'] == 'unavailable':
        result['status'] = 'unavailable'
    return result


def read(state):
    return read_integrator(state)
