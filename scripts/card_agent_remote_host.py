"""What a worker host running jobs for the staging host keeps in step with it over SSH.

A packet reviewer or editor host (alpha, the Mac) runs a job whose record lives on the staging host
(`card_agent_optimistic_remote_editor`, `card_agent_optimistic_remote_packet_review`). Two things would
otherwise stay on the worker host until the job was delivered:

- `sync_capacity_holds`: a usage limit its job met. The hosts share credentials, so the staging host's start
  gate must hold as soon as any host's job met the limit, and a worker host must see the staging host's holds.
- `StateMirror`: the job's `state.json`, the one file the staging host's dashboard reads for a running job's
  stage, model and usage. It is copied to the job's staging-host path while the job runs.
"""

import json
from pathlib import Path
import shlex
import subprocess
import threading

import card_agent_backend as backend
import card_agent_profiles as profiles

PROGRAM = ("import json,sys;sys.path.insert(0,sys.argv[1]);import card_agent_backend as b;"
           "v=json.load(sys.stdin);print(json.dumps({c:b.adopt_capacity_hold(v.get(c),c) for c in sys.argv[2:]}))")


# How much of a failed remote program's stderr its error keeps: the end of a traceback names the cause.
STDERR_TAIL = 2000


class RemoteCommandFailed(subprocess.CalledProcessError):
    """A failed SSH command whose message ends with the remote program's stderr.

    A wrapper's service journal shows only this message. On 2026-10-17 a packet review delivery's fleet release
    raised on the staging host and the journal kept just the exit status, so what raised was never seen.
    """

    def __str__(self):
        stderr = self.stderr.decode(errors="replace") if isinstance(self.stderr, bytes) else self.stderr or ""
        stderr = stderr.strip()
        if not stderr:
            return super().__str__()
        return f"{super().__str__()} Remote stderr tail:\n{stderr[-STDERR_TAIL:]}"


def ssh(host, argv, *, input=None, text=True, timeout=120, check=True):
    result = subprocess.run(["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", host, shlex.join(argv)],
                            input=input, text=text, capture_output=True, timeout=timeout)
    if check and result.returncode != 0:
        raise RemoteCommandFailed(result.returncode, result.args, result.stdout, result.stderr)
    return result


def sync_capacity_holds(host, executor, channels=None):
    """Push this host's active holds to the staging host and adopt its holds here; the holds now in force here."""
    channels = sorted(channels or profiles.CHANNELS)
    local = {channel: backend.capacity_hold(channel) for channel in channels}
    result = ssh(host, ["python3", "-c", PROGRAM, str(Path(executor) / "scripts"), *channels],
                 input=json.dumps(local))
    remote = json.loads(result.stdout)
    return {channel: backend.adopt_capacity_hold(remote.get(channel), channel) for channel in channels}


def translate(value, local, remote):
    """`value` with every string under `local` moved under `remote` (JSON values, recursively)."""
    if isinstance(value, str):
        return remote + value[len(local):] if value == local or value.startswith(local + "/") else value
    if isinstance(value, list):
        return [translate(item, local, remote) for item in value]
    if isinstance(value, dict):
        return {key: translate(item, local, remote) for key, item in value.items()}
    return value


class StateMirror:
    """While a job runs here, copy its `state.json` to the staging host's path for it whenever it changes.

    `translate` = (local attempt, staging attempt) rewrites the paths the file records, as delivery does for an
    editor. A failed copy is retried at the next change; the mirror never fails the job.
    """

    def __init__(self, host, local, remote, *, translate=None, interval=30.0):
        self.host, self.local, self.remote, self.translation = host, Path(local), str(remote), translate
        self.interval, self.stopped, self.copied = interval, threading.Event(), None
        self.thread = threading.Thread(target=self.run, daemon=True, name="state-mirror")

    def copy(self):
        try:
            stat = self.local.stat()
        except OSError:
            return
        fingerprint = (stat.st_mtime_ns, stat.st_size)
        if fingerprint == self.copied:
            return
        try:
            value = json.loads(self.local.read_text())
            if self.translation:
                value = translate(value, *self.translation)
            ssh(self.host, ["sh", "-c", 'mkdir -p "$(dirname "$1")" && cat > "$1.mirror" && mv "$1.mirror" "$1"',
                            "state-mirror", self.remote], input=json.dumps(value, indent=2), timeout=60)
            self.copied = fingerprint
        except (OSError, ValueError, subprocess.SubprocessError):
            pass

    def run(self):
        while not self.stopped.wait(self.interval):
            self.copy()

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.stopped.set()
        self.thread.join(timeout=90)
        return False
