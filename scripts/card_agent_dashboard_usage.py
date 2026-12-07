"""Read assigned integrator usage without changing worker state.

Provider rollouts are cumulative across retries and successor batches. Read
each assigned thread once, using the shared per-request pricing parser.
Only sanitized totals leave this module; prompts and rollout paths stay local.
"""

import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import threading
import time

from card_agent_dashboard_codex import assigned_threads, summary
from card_agent_usage import parse_rollout, THREAD, TOKENS

SCRIPTS = Path(__file__).resolve().parent
# Sent to the staging host with the remote program; neither needs anything installed there.
REMOTE_MODULES = ('card_agent_usage', 'card_agent_dashboard_codex')
REMOTE_PROGRAM = '''import json, sys, types
for name, source in {modules!r}:
    module = types.ModuleType(name)
    sys.modules[name] = module
    exec(compile(source, name + '.py', 'exec'), module.__dict__)
import card_agent_dashboard_codex as codex
print(json.dumps(codex.scan(sys.argv[1], json.loads({known!r}), {budget})))
'''
FINGERPRINT = re.compile(r'\[\d{1,20}, \d{1,20}, \d{1,25}\]')


class LocalIntegrationUsage:
    def __init__(self, state, interval=15, sessions=None):
        self.state, self.interval = state, interval
        self.sessions = sessions or Path(os.environ.get('CODEX_HOME', str(Path.home() / '.codex'))) / 'sessions'
        self.lock = threading.Lock()
        self.checked, self.value, self.files = None, None, {}

    def get(self):
        if self.state is None:
            return None
        with self.lock:
            if self.checked is None or time.monotonic() - self.checked >= self.interval:
                self.value = self.read()
                self.checked = time.monotonic()
            return self.value

    def assigned_threads(self, root):
        return assigned_threads(root)

    def receipt(self, thread):
        matches = list(self.sessions.glob(f'*/*/*/*-{thread}.jsonl'))
        if len(matches) != 1:
            raise ValueError('assigned rollout is missing or ambiguous')
        path = matches[0]
        if path.is_symlink() or not path.resolve().is_relative_to(self.sessions.resolve()):
            raise ValueError('assigned rollout leaves sessions')
        stat = path.stat()
        fingerprint = (stat.st_ino, stat.st_size, stat.st_mtime_ns)
        old = self.files.get(thread)
        if old is None or old[0] != fingerprint:
            old = fingerprint, parse_rollout(path, thread)
            self.files[thread] = old
        return old[1]

    def read(self):
        receipts, unknown = [], 0
        try:
            root = Path(self.state).resolve(strict=True)
            threads, unknown = self.assigned_threads(root)
            for thread in sorted(threads):
                try:
                    receipts.append(self.receipt(thread))
                except (OSError, ValueError, TypeError):
                    unknown += 1
        except (OSError, ValueError):
            unknown += 1
        return summary(receipts, unknown)


class RemoteIntegrationUsage:
    """Codex integrator turns on the staging host, priced here with the same parser.

    The integrator worker on ralph runs Codex (GPT-6 Sol since 2026-09-22,
    GPT-5.6 Sol from 2026-09-19), and its rollouts stay on that host. The
    staging reader counted only Claude integrator streams, so none of those
    turns reached the board. The parser and the thread discovery go over SSH
    with the program, as the staging reader does, so the pinned executor's
    copy never decides a price. Receipts are kept by rollout fingerprint and
    only changed rollouts are parsed again, a bounded number of bytes per call.
    """

    def __init__(self, ssh, state, interval=60, budget=128 * 1024 * 1024, run=subprocess.run):
        self.ssh, self.state, self.interval, self.budget, self.run = ssh, str(state), interval, budget, run
        self.lock = threading.Lock()
        self.checked, self.value, self.files = None, None, {}

    def program(self):
        modules = [(name, (SCRIPTS / f'{name}.py').read_text()) for name in REMOTE_MODULES]
        known = json.dumps({thread: fingerprint for thread, (fingerprint, _) in self.files.items()})
        return REMOTE_PROGRAM.format(modules=modules, known=known, budget=int(self.budget))

    def get(self):
        with self.lock:
            if self.checked is None or time.monotonic() - self.checked >= self.interval:
                try:
                    self.value, pending = self.read()
                except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
                    # Keep the last totals, but never present them as complete.
                    self.value, pending = ({**self.value, 'partial': True} if self.value else None), False
                # Rollouts left for a later call are read on the next refresh, not a minute later.
                self.checked = None if pending else time.monotonic()
            return self.value

    def read(self):
        command = shlex.join(['python3', '-', self.state])
        result = self.run(['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', self.ssh, command],
                          input=self.program(), text=True, capture_output=True, timeout=60, check=True)
        value = json.loads(result.stdout)
        entries, unavailable = value['threads'], value['unavailable']
        if not isinstance(entries, dict) or type(unavailable) is not int or unavailable < 0:
            raise ValueError('invalid remote integration usage')
        files, receipts, unknown, pending = {}, [], unavailable, False
        for thread, entry in entries.items():
            if not THREAD.fullmatch(thread) or not isinstance(entry, dict):
                raise ValueError('invalid remote integration thread')
            fingerprint = entry.get('fingerprint')
            if fingerprint is not None and not FINGERPRINT.fullmatch(json.dumps(fingerprint)):
                raise ValueError('invalid remote rollout fingerprint')
            if 'receipt' in entry:
                receipt = entry['receipt']
                if receipt is not None and not isinstance(receipt, dict):
                    raise ValueError('invalid remote receipt')
                if receipt is not None and fingerprint is not None:
                    files[thread] = (fingerprint, receipt)
            elif thread in self.files and (entry.get('pending') or self.files[thread][0] == fingerprint):
                # Unchanged, or changed and not yet reparsed: the older receipt stands until it is.
                files[thread] = self.files[thread] if not entry.get('pending') else (
                    self.files[thread][0], {**self.files[thread][1], 'status': 'partial'})
            pending = pending or bool(entry.get('pending'))
            if thread in files:
                receipts.append(files[thread][1])
            else:
                unknown += 1
        self.files = files
        return summary(receipts, unknown), pending


def combined_usage(values):
    """One summary across the Codex integrator workers of several hosts (`RemoteIntegrationUsage.get`).

    The worker moves between hosts by configuration (alpha joined ralph on 2026-09-30), and each host keeps
    its own rollouts, so the board sums what every host's reader reports. None when no host has reported.
    """
    values = [value for value in values if value is not None]
    if not values:
        return None
    if len(values) == 1:
        return values[0]
    models = {}
    for value in values:
        for model in value.get('models', []):
            group = models.setdefault(model['model'], {'model': model['model'], 'estimated_usd': 0.0,
                                                       'input_tokens': 0, 'output_tokens': 0})
            for key in ('estimated_usd', 'input_tokens', 'output_tokens'):
                group[key] += model.get(key, 0)
    total = {key: sum(value.get(key) or 0 for value in values)
             for key in ('estimated_usd', 'sessions', 'recorded_sessions', 'unknown_sessions', *TOKENS)}
    return {**total, 'partial': any(value.get('partial') for value in values),
            'models': sorted(models.values(), key=lambda model: model['model'])}
