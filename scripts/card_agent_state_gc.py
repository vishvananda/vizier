"""Reclaim finished worktrees, temp snapshots and old logs from the card pipeline's state volume.

Nothing pruned the staging state directory: every batch, retarget and dispatch
left a copy-on-write worktree with a full Cargo target behind, and on
2026-09-26 the volume ran out of metadata chunks with 8 GiB shown free. This
module plans and applies a conservative collection. Evidence stays: only
`worktree`, `base-cache` and `runtime/tmp/*` directories go, old dispatch logs
are compressed in place, and every path is checked against the layout it is
expected to have before anything is removed.
"""

from __future__ import annotations

from contextlib import closing
from dataclasses import asdict, dataclass, field
import gzip
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import sqlite3
import stat
import subprocess
import sys
import time

CONTRACT = 'card-state-gc-v1'
TERMINAL_BATCH_STATUSES = frozenset({'settled', 'target-superseded', 'scope-superseded', 'retired', 'dissolved',
                                     'drop-superseded'})
QUIET_PHASES = frozenset({'released', 'retained'})
CLOSED_PACKET_STATUSES = frozenset({'released', 'retired', 'published'})
# The worker keeps the newest settled batch trees for a retarget or adoption that reads them
# (card_agent_optimistic_integrator.RETAINED_SETTLED); the collector keeps the same ones.
RETAINED_SETTLED = 2
VOLUME_KEEP = frozenset({'base', 'repos', 'runtimes', 'snapshots', 'state', 'work', 'worktrees'})
NEVER_COMPACT = frozenset({'candidate.json', 'result.json', 'prompt.txt'})
COMPACT_MIN_BYTES = 1 << 20
COMPRESSED = ('.zst', '.gz')
SUBVOLUME_INODE = 256
BATCH = r'[0-9a-f]{24}'
HEX32 = r'[0-9a-f]{32}'
NAME = r'[A-Za-z0-9][A-Za-z0-9._+-]*'
LAYOUTS = {
    'batch-worktree': re.compile(rf'integrator-worker-{NAME}/batches/{BATCH}/worktree'),
    'batch-tmp': re.compile(rf'integrator-worker-{NAME}/batches/{BATCH}/runtime/tmp/{NAME}'),
    # A worktree an operator moved aside so the worker could re-add its own (2026-10-15).
    'batch-worktree-aside': re.compile(rf'integrator-worker-{NAME}/batches/{BATCH}/worktree\.broken-{NAME}'),
    'coordinator-worktree': re.compile(rf'integrator/worktrees/{HEX32}'),
    'diagnostic-worktree': re.compile(rf'integrator/cases-only/{BATCH}/round-\d+/preflight/check-{NAME}'
                                      rf'/characterization/{NAME}/diagnostic-{NAME}/worktree'),
    'dispatch-worktree': re.compile(rf'driver/workers/{HEX32}/attempt/jobs/{NAME}/worktree'),
    'dispatch-base-cache': re.compile(rf'driver/workers/{HEX32}/attempt/base-cache'),
    # A worker host's own attempts (card_agent_optimistic_remote_editor, the remote packet reviewers): only their
    # disposable trees go; the staging host keeps each attempt's delivered evidence.
    'editor-worktree': re.compile(rf'editors/{HEX32}/attempt/jobs/{NAME}/worktree'),
    'editor-base-cache': re.compile(rf'editors/{HEX32}/attempt/base-cache'),
    'review-worktree': re.compile(rf'packet-review-{NAME}/{NAME}/attempt/jobs/{NAME}/worktree'),
    'review-base-cache': re.compile(rf'packet-review-{NAME}/{NAME}/attempt/base-cache'),
    'runtime-checkout': re.compile(r'vizier-card-pipeline-runtime-[0-9a-f]{7,40}'),
    'volume-worktree': re.compile(NAME),
    'tmp-entry': re.compile(NAME),
}
BATCH_IN_TEXT = re.compile(rf'(?<![0-9a-f]){BATCH}(?![0-9a-f])')
HOURS = 60 * 60


@dataclass
class Removal:
    kind: str
    path: str
    root: str
    reason: str
    owner: str | None = None
    removed: bool = False
    error: str | None = None
    repo: str | None = None   # a runtime checkout is removed through this repository's `git worktree remove`


@dataclass
class Compaction:
    path: str
    root: str
    bytes_before: int
    bytes_after: int | None = None
    done: bool = False
    skipped: str | None = None
    error: str | None = None


@dataclass
class Plan:
    removals: list = field(default_factory=list)
    compactions: list = field(default_factory=list)
    kept: dict = field(default_factory=dict)

    def keep(self, kind, reason):
        self.kept.setdefault(kind, {}).setdefault(reason, 0)
        self.kept[kind][reason] += 1


@dataclass
class Policy:
    now: float
    min_age_hours: float = 6.0
    orphan_age_hours: float = 48.0
    volume_age_hours: float = 48.0
    tmp_age_hours: float = 24.0
    compact_age_days: float = 2.0
    keep: frozenset = frozenset()
    runtime_age_days: float = 3.0
    runtime_keep_newest: int = 12

    def older(self, timestamp, hours):
        return timestamp is not None and self.now - timestamp >= hours * HOURS


# --- staging database (read-only) -------------------------------------------------------------

def read_staging(database):
    """Batches, their finishing time, completed dispatch tokens and live packet paths."""
    uri = f'file:{Path(database).resolve()}?mode=ro'
    with closing(sqlite3.connect(uri, uri=True, timeout=60)) as db:
        db.row_factory = sqlite3.Row
        batches = {r['id']: {'status': r['status'], 'worktree': r['worktree']}
                   for r in db.execute('SELECT id,status,worktree FROM batches')}
        newest_settled = [r['id'] for r in db.execute(
            "SELECT id FROM batches WHERE status='settled' ORDER BY rowid DESC LIMIT ?", (RETAINED_SETTLED,))]
        finished, completed = {}, {}
        for at, kind, payload in db.execute('SELECT at,kind,payload FROM history ORDER BY id'):
            # A remote editor host's attempt (card_agent_optimistic_remote_editor) finishes the same way.
            if kind in ('editor-dispatch-completed', 'remote-editor-completed'):
                token = json.loads(payload).get('token')
                if isinstance(token, str):
                    completed[token] = at
            for identity in set(BATCH_IN_TEXT.findall(payload)):
                if identity in batches:
                    finished[identity] = max(at, finished.get(identity, 0.0))
        live = set()
        for row in db.execute('SELECT status,candidate FROM packets WHERE candidate IS NOT NULL'):
            if row['status'] not in CLOSED_PACKET_STATUSES:
                live.update(absolute_paths(json.loads(row['candidate'])))
        packets = {r['id']: r['status'] for r in db.execute('SELECT id,status FROM packets')}
        config = db.execute('SELECT repo FROM staging_config').fetchone()
    return {'batches': batches, 'retained_settled': set(newest_settled), 'finished': finished,
            'completed': completed, 'live_paths': live, 'packets': packets,
            'repo': config['repo'] if config else None}


# The staging database of a worker host other than the staging host (alpha, 2026-09-30) is read where it lives:
# this module's own source goes over SSH and only `read_staging`'s projection comes back, a few hundred KB of
# JSON from a read-only query, instead of a copy of the whole database each run.
REMOTE_PROGRAM = ('import json,sys,types\n'
                  'module=types.ModuleType("card_agent_state_gc");sys.modules[module.__name__]=module\n'
                  'exec(compile(sys.stdin.read(),"card_agent_state_gc.py","exec"),module.__dict__)\n'
                  'print(json.dumps(module.staging_json(module.read_staging(sys.argv[1]))))\n')


def staging_json(staging):
    """`read_staging`'s projection as JSON: its sets as sorted lists."""
    return {key: sorted(value) if isinstance(value, set) else value for key, value in staging.items()}


def staging_from_json(value):
    """The projection back from `staging_json`, refused unless it has exactly the expected shape."""
    if (not isinstance(value, dict) or set(value) != {'batches', 'retained_settled', 'finished', 'completed',
                                                      'live_paths', 'packets', 'repo'}
            or not isinstance(value['packets'], dict)
            or not all(isinstance(k, str) and isinstance(v, str) for k, v in value['packets'].items())
            or not isinstance(value['batches'], dict)
            or not all(isinstance(row, dict) and set(row) == {'status', 'worktree'} for row in value['batches'].values())
            or not all(isinstance(value[key], dict) and all(isinstance(at, (int, float)) for at in value[key].values())
                       for key in ('finished', 'completed'))
            or not all(isinstance(value[key], list) and all(isinstance(item, str) for item in value[key])
                       for key in ('retained_settled', 'live_paths'))
            or not (value['repo'] is None or isinstance(value['repo'], str))):
        raise ValueError('remote staging projection has an unexpected shape')
    return {**value, 'retained_settled': set(value['retained_settled']), 'live_paths': set(value['live_paths'])}


def read_remote_staging(host, database, run=subprocess.run):
    """`read_staging` of `database` on SSH host `host`, run from this module's source (no checkout needed there)."""
    command = shlex.join(('python3', '-c', REMOTE_PROGRAM, str(database)))
    result = run(['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=20', host, command],
                 input=Path(__file__).read_text(), text=True, capture_output=True, timeout=300, check=True)
    return staging_from_json(json.loads(result.stdout))


def absolute_paths(value):
    if isinstance(value, str):
        if value.startswith('/'):
            yield value
    elif isinstance(value, dict):
        for item in value.values():
            yield from absolute_paths(item)
    elif isinstance(value, list):
        for item in value:
            yield from absolute_paths(item)


def inside(path, roots):
    """True when `path` is one of `roots` or lies under one of them."""
    path = Path(path)
    return any(Path(root) == path or Path(root) in path.parents for root in roots)


# --- host observations (mocked in tests) -----------------------------------------------------

def process_commands():
    try:
        return subprocess.run(('ps', '-eo', 'args=', '-ww'), check=True, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout
    except (OSError, subprocess.CalledProcessError):
        return ''


def open_paths():
    """Targets of every readable /proc/<pid>/cwd and fd link; empty where /proc is absent."""
    found = set()
    proc = Path('/proc')
    if not proc.is_dir():
        return found
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        for link in (entry / 'cwd', entry / 'exe'):
            try:
                found.add(os.readlink(link))
            except OSError:
                pass
        try:
            descriptors = list((entry / 'fd').iterdir())
        except OSError:
            continue
        for descriptor in descriptors:
            try:
                found.add(os.readlink(descriptor))
            except OSError:
                pass
    return found


def held_open(path, opened):
    path = str(path)
    return any(item == path or item.startswith(path + '/') for item in opened)


def git(directory, *arguments):
    return subprocess.run(('git', '-C', str(directory), *arguments), check=True, text=True,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout.strip()


# --- btrfs -----------------------------------------------------------------------------------

class Btrfs:
    """Subvolume detection and deletion with one filesystem listing per run."""

    def __init__(self):
        self.binary = shutil.which('btrfs')
        self._filesystems = {}
        self._listing = {}
        self._shown = {}

    def on_btrfs(self, root):
        root = str(root)
        if root not in self._filesystems:
            self._filesystems[root] = bool(self.binary) and subprocess.run(
                (self.binary, 'filesystem', 'df', root), stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL).returncode == 0
        return self._filesystems[root]

    def is_subvolume(self, path):
        try:
            info = os.lstat(path)
        except OSError:
            return False
        return stat.S_ISDIR(info.st_mode) and info.st_ino == SUBVOLUME_INODE

    def sudo(self, *arguments):
        return subprocess.run(('sudo', '-n', self.binary, *arguments), check=True, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout

    def listing(self, root):
        root = str(root)
        if root not in self._listing:
            paths = []
            for line in self.sudo('subvolume', 'list', root).splitlines():
                match = re.search(r' path (.+)$', line)
                if match:
                    paths.append(match.group(1))
            self._listing[root] = paths
        return self._listing[root]

    def relative(self, path):
        """The path of a subvolume root relative to the filesystem top level."""
        path = str(path)
        if path not in self._shown:
            self._shown[path] = self.sudo('subvolume', 'show', path).splitlines()[0].strip()
        return self._shown[path]

    def nested(self, root, path):
        """Subvolumes under `path` (itself excluded), deepest first."""
        ancestor = Path(path)
        while not self.is_subvolume(ancestor):
            if ancestor.parent == ancestor:
                raise ValueError(f'no subvolume above {path}')
            ancestor = ancestor.parent
        prefix = self.relative(ancestor)
        if ancestor != Path(path):
            prefix += '/' + Path(path).relative_to(ancestor).as_posix()
        children = [item for item in self.listing(root) if item.startswith(prefix + '/')]
        children.sort(key=lambda item: item.count('/'), reverse=True)
        return [Path(path) / item[len(prefix) + 1:] for item in children]

    def delete(self, path):
        self.sudo('subvolume', 'delete', '-c', str(path))


# --- layout checks and deletion --------------------------------------------------------------

def check_layout(kind, root, path, keep=frozenset()):
    root, path = Path(root), Path(path)
    if not root.is_absolute() or root.resolve() != root or root == Path('/'):
        raise ValueError(f'gc root must be an absolute resolved path: {root}')
    if not path.is_absolute() or path == root or root not in path.parents:
        raise ValueError(f'{kind} outside its root {root}: {path}')
    if path.resolve() != path or path.is_symlink():
        raise ValueError(f'{kind} path is not its own resolved location: {path}')
    relative = path.relative_to(root).as_posix()
    if not LAYOUTS[kind].fullmatch(relative):
        raise ValueError(f'{kind} does not match its layout: {path}')
    if kind in ('volume-worktree', 'tmp-entry', 'runtime-checkout'):
        if path.name in keep or (kind == 'volume-worktree' and path.name in VOLUME_KEEP):
            raise ValueError(f'{kind} is in the keep list: {path}')
    return path


def remove_path(removal, btrfs, *, keep=frozenset()):
    """Delete one planned path: nested subvolumes first, then the subvolume or plain tree."""
    path = check_layout(removal.kind, removal.root, removal.path, keep)
    if removal.kind == 'runtime-checkout':
        # Never a recursive delete of a computed path: the repository removes only its own registered worktree.
        if not removal.repo or worktree_repository(path) != Path(removal.repo).resolve():
            raise ValueError(f'runtime checkout is not a worktree of {removal.repo}: {path}')
        git(removal.repo, 'worktree', 'remove', '--force', str(path))
        return
    info = os.lstat(path)
    if not stat.S_ISDIR(info.st_mode):
        os.unlink(path)
        return
    if btrfs.on_btrfs(removal.root):
        for child in btrfs.nested(removal.root, path):
            btrfs.delete(child)
        if btrfs.is_subvolume(path):
            btrfs.delete(path)
            return
    remove_tree(path)


def remove_tree(path):
    """Go module caches and similar trees are left read-only; directories we own are made writable once."""
    try:
        shutil.rmtree(path)
    except PermissionError:
        make_writable(path)
        shutil.rmtree(path)


def make_writable(path):
    for parent, directories, _ in os.walk(path):
        for directory in [Path(parent)] + [Path(parent) / name for name in directories]:
            try:
                info = directory.lstat()
                if info.st_uid == os.getuid() and stat.S_ISDIR(info.st_mode):
                    directory.chmod(info.st_mode | stat.S_IRWXU)
            except OSError:
                pass


# --- planning: state directory ---------------------------------------------------------------

def phases(*directories):
    found = []
    for directory in directories:
        for pattern in ('round-*/turn-resource.json', 'review-*/turn-resource.json'):
            for record in sorted(Path(directory).glob(pattern)):
                try:
                    found.append(json.loads(record.read_text()).get('phase'))
                except (OSError, ValueError):
                    found.append('unreadable')
    return found


def batch_block(batch, staging, policy, state, worker_text):
    """Why a batch's disposable trees must stay, or None when they may go."""
    row = staging['batches'].get(batch)
    if row is None:
        return 'batch is not in the staging database'
    if row['status'] not in TERMINAL_BATCH_STATUSES:
        return f"batch status {row['status']}"
    if batch in worker_text:
        return 'named by worker.json'
    if batch in staging['retained_settled']:
        return 'newest settled batches are retained'
    finished = staging['finished'].get(batch)
    if finished is None:
        return 'no finishing time in history'
    if not policy.older(finished, policy.min_age_hours):
        return 'finished less than the minimum age ago'
    directories = [w / 'batches' / batch for w in workers(state)] + [state / 'integrator' / 'cases-only' / batch]
    busy = [phase for phase in phases(*directories) if phase not in QUIET_PHASES]
    if busy:
        return f'turn resource phase {busy[0]}'
    return None


def workers(state):
    return sorted(path for path in state.glob('integrator-worker-*') if path.is_dir())


def real_directory(path):
    return path.is_dir() and not path.is_symlink()


def plan_batches(state, staging, policy, plan):
    for worker in workers(state):
        try:
            worker_text = (worker / 'worker.json').read_text()
        except OSError:
            worker_text = ''
        batches = worker / 'batches'
        for directory in sorted(batches.iterdir()) if batches.is_dir() else []:
            if not re.fullmatch(BATCH, directory.name) or not real_directory(directory):
                continue
            targets = [('batch-worktree', directory / 'worktree')]
            targets += [('batch-worktree-aside', item) for item in sorted(directory.glob('worktree.broken-*'))]
            tmp = directory / 'runtime' / 'tmp'
            if real_directory(tmp):
                targets += [('batch-tmp', item) for item in sorted(tmp.iterdir()) if not item.is_symlink()]
            targets = [(kind, path) for kind, path in targets if path.exists() and not path.is_symlink()]
            if not targets:
                continue
            block = batch_block(directory.name, staging, policy, state, worker_text)
            for kind, path in targets:
                # A moved-aside tree is no batch's tree: a retarget or adoption never reads it, so keeping the
                # newest settled batches does not keep it.
                if block and not (kind == 'batch-worktree-aside' and block == 'newest settled batches are retained'):
                    plan.keep(kind, block)
                else:
                    plan.removals.append(Removal(kind, str(path), str(state), 'batch finished', directory.name))


def plan_diagnostics(state, staging, policy, plan):
    root = state / 'integrator' / 'cases-only'
    if not root.is_dir():
        return
    for directory in sorted(root.iterdir()):
        if not re.fullmatch(BATCH, directory.name) or not real_directory(directory):
            continue
        trees = sorted(directory.glob('round-*/preflight/check-*/characterization/*/diagnostic-*/worktree'))
        trees = [tree for tree in trees if real_directory(tree)]
        if not trees:
            continue
        block = batch_block(directory.name, staging, policy, state, worker_texts(state))
        for tree in trees:
            if block:
                plan.keep('diagnostic-worktree', block)
            else:
                plan.removals.append(Removal('diagnostic-worktree', str(tree), str(state),
                                             'batch finished', directory.name))


def worker_texts(state):
    texts = []
    for worker in workers(state):
        try:
            texts.append((worker / 'worker.json').read_text())
        except OSError:
            pass
    return '\n'.join(texts)


def plan_coordinator(state, staging, policy, plan):
    root = state / 'integrator' / 'worktrees'
    if not root.is_dir():
        return
    by_name = {Path(row['worktree']).name: batch for batch, row in staging['batches'].items()}
    repo = Path(staging['repo']).resolve() if staging['repo'] else None
    for entry in sorted(root.iterdir()):
        if not re.fullmatch(HEX32, entry.name) or not real_directory(entry):
            continue
        if repo is not None and entry.resolve() == repo:
            plan.keep('coordinator-worktree', 'configured staging repository')
            continue
        mtime = entry.stat().st_mtime
        batch = by_name.get(entry.name)
        if batch is None:
            if policy.older(mtime, policy.orphan_age_hours):
                plan.removals.append(Removal('coordinator-worktree', str(entry), str(state), 'no batch', None))
            else:
                plan.keep('coordinator-worktree', 'unmapped worktree younger than the orphan age')
            continue
        status = staging['batches'][batch]['status']
        if status not in TERMINAL_BATCH_STATUSES:
            plan.keep('coordinator-worktree', f'batch status {status}')
            continue
        reference = max(mtime, staging['finished'].get(batch, 0.0))
        if not policy.older(reference, policy.min_age_hours):
            plan.keep('coordinator-worktree', 'finished less than the minimum age ago')
            continue
        plan.removals.append(Removal('coordinator-worktree', str(entry), str(state), f'batch {status}', batch))


def dispatch_finished(directory, staging):
    """When a dispatch completed: its history row, else a terminal attempt state (card_agent_store)."""
    completed = staging['completed'].get(directory.name)
    if completed is not None:
        return completed
    from card_agent_store import TERMINAL_ATTEMPT_STATES
    latest = None
    for record in (directory / 'attempt' / 'jobs').glob('*/state.json'):
        try:
            value = json.loads(record.read_text())
        except (OSError, ValueError):
            return None
        if not isinstance(value, dict) or value.get('stage') not in TERMINAL_ATTEMPT_STATES:
            return None
        latest = max(latest or 0.0, record.stat().st_mtime)
    return latest


def plan_dispatches(state, staging, policy, plan, commands):
    root = state / 'driver' / 'workers'
    if not root.is_dir():
        return
    for directory in sorted(root.iterdir()):
        if not re.fullmatch(HEX32, directory.name) or not real_directory(directory):
            continue
        attempt = directory / 'attempt'
        targets = [('dispatch-base-cache', attempt / 'base-cache')]
        targets += [('dispatch-worktree', tree) for tree in sorted(attempt.glob('jobs/*/worktree'))]
        targets = [(kind, path) for kind, path in targets if real_directory(path)]
        finished = dispatch_finished(directory, staging)
        if finished is None:
            for kind, _ in targets:
                plan.keep(kind, 'dispatch not finished')
            continue
        if str(directory) in commands:
            for kind, _ in targets:
                plan.keep(kind, 'a process names the dispatch')
            continue
        for kind, path in targets:
            if any(inside(live, [path]) for live in staging['live_paths']):
                plan.keep(kind, 'a live packet path is inside')
            elif not policy.older(finished, policy.min_age_hours):
                plan.keep(kind, 'finished less than the minimum age ago')
            else:
                plan.removals.append(Removal(kind, str(path), str(state), 'dispatch finished', directory.name))
        if policy.older(finished, policy.compact_age_days * 24):
            plan_compaction(attempt, state, staging, plan)


def compactable(path, staging):
    name = path.name
    if name in NEVER_COMPACT or name.endswith(COMPRESSED) or name.endswith('.bundle'):
        return False
    if str(path) in staging['live_paths']:
        return False
    try:
        info = path.lstat()
    except OSError:
        return False
    if not stat.S_ISREG(info.st_mode):
        return False
    if name == 'agent.log':
        return info.st_size > 0
    return name.endswith(('.log', '.jsonl')) and info.st_size > COMPACT_MIN_BYTES


def plan_compaction(attempt, state, staging, plan):
    if not real_directory(attempt):
        return
    for parent, directories, files in os.walk(attempt):
        directories[:] = sorted(name for name in directories if name not in ('worktree', 'base-cache'))
        for name in sorted(files):
            path = Path(parent) / name
            if compactable(path, staging):
                plan.compactions.append(Compaction(str(path), str(state), path.lstat().st_size))


# --- planning: a worker host's attempts ------------------------------------------------------

# Packet statuses in which an attempt of that stage may still be working: an editor while its packet runs, a reviewer
# while its packet is a candidate or under review. A retry starts a new attempt directory, so an older one stays done.
LIVE_EDITOR_STATUSES = frozenset({'running'})
LIVE_REVIEW_STATUSES = frozenset({'candidate', 'reviewing'})


def attempt_job(directory):
    """The job an attempt directory serves, from its prepared record; None when unreadable."""
    try:
        value = json.loads((directory / 'prepared.json').read_text())
    except (OSError, ValueError):
        return None
    job = value.get('job_id') if isinstance(value, dict) else None
    return job if isinstance(job, str) else None


def attempt_finished(directory, staging, policy, live_statuses):
    """When a worker host's attempt ended, and how we know; (None, reason kept) while it may still work."""
    delivered = directory / 'delivered.json'
    if delivered.is_file():
        return delivered.stat().st_mtime, 'attempt delivered'
    completed = staging['completed'].get(directory.name)
    if completed is not None:
        return completed, 'attempt completed'
    # An attempt that never delivered (a stop, a timeout) is done once its packet left that stage long enough ago.
    job = attempt_job(directory)
    status = staging.get('packets', {}).get(job) if job else None
    if status is None:
        return None, 'attempt not finished'
    if status in live_statuses:
        return None, f'packet status {status}'
    mtime = directory.stat().st_mtime
    if not policy.older(mtime, policy.orphan_age_hours):
        return None, 'undelivered attempt younger than the orphan age'
    return mtime, f'packet left the stage ({status})'


def plan_attempt_dirs(state, staging, policy, plan, commands, roots, kinds, live_statuses):
    worktree_kind, cache_kind = kinds
    for root in roots:
        for directory in sorted(root.iterdir()) if root.is_dir() else []:
            if not real_directory(directory) or not re.fullmatch(NAME, directory.name):
                continue
            attempt = directory / 'attempt'
            targets = [(cache_kind, attempt / 'base-cache')]
            targets += [(worktree_kind, tree) for tree in sorted(attempt.glob('jobs/*/worktree'))]
            targets = [(kind, path) for kind, path in targets if real_directory(path)]
            if not targets:
                continue
            finished, reason = attempt_finished(directory, staging, policy, live_statuses)
            for kind, path in targets:
                if finished is None:
                    plan.keep(kind, reason)
                elif str(directory) in commands:
                    plan.keep(kind, 'a process names the attempt')
                elif any(inside(live, [path]) for live in staging['live_paths']):
                    plan.keep(kind, 'a live packet path is inside')
                elif not policy.older(finished, policy.min_age_hours):
                    plan.keep(kind, 'finished less than the minimum age ago')
                else:
                    plan.removals.append(Removal(kind, str(path), str(state), reason, directory.name))


def plan_attempts(state, staging, policy, plan, commands):
    plan_attempt_dirs(state, staging, policy, plan, commands, [state / 'editors'],
                      ('editor-worktree', 'editor-base-cache'), LIVE_EDITOR_STATUSES)
    reviews = sorted(path for path in state.glob('packet-review-*') if real_directory(path))
    plan_attempt_dirs(state, staging, policy, plan, commands, reviews,
                      ('review-worktree', 'review-base-cache'), LIVE_REVIEW_STATUSES)


# --- planning: runtime checkouts -------------------------------------------------------------

RUNTIME_PREFIX = 'vizier-card-pipeline-runtime-'


def worktree_repository(path):
    """The repository a linked worktree belongs to (its gitdir's `.git` parent), or None."""
    try:
        text = (Path(path) / '.git').read_text()
    except (OSError, UnicodeDecodeError):
        return None
    match = re.fullmatch(r'gitdir: (/\S+)/worktrees/[^/\s]+\s*', text)
    return Path(match.group(1)).parent.resolve() if match else None


def reference_files(home):
    """Files that pin a runtime: user units and their drop-ins, the operator's configs, and the absolute
    configuration paths those units name (a driver or integrator config in the state directory)."""
    home = Path(home)
    units = home / '.config' / 'systemd' / 'user'
    files = sorted(units.glob('*.service')) + sorted(units.glob('*.timer')) + sorted(units.glob('*.d/*.conf'))
    files += sorted((home / '.vizier').glob('*.json'))
    named = set()
    for unit in files[:]:
        try:
            named.update(re.findall(r'/[^\s\'";]+\.json', unit.read_text()))
        except (OSError, UnicodeDecodeError):
            pass
    files += [Path(path) for path in sorted(named) if Path(path).is_file()]
    return files


def reference_text(files):
    texts = []
    for path in files:
        try:
            texts.append(Path(path).read_text())
        except (OSError, UnicodeDecodeError):
            pass
    return '\n'.join(texts)


def runtime_block(entry, repo, policy, commands, opened, references):
    if worktree_repository(entry) != repo:
        return 'not a worktree of the runtime repository'
    if str(entry) in commands or held_open(entry, opened):
        return 'in use by a process'
    if re.search(rf'{re.escape(entry.name)}(?![0-9a-f])', references):
        return 'named by a unit or configuration'
    admin = repo / '.git' / 'worktrees' / entry.name
    newest = max([entry.stat().st_mtime] + ([admin.stat().st_mtime] if admin.is_dir() else []))
    if not policy.older(newest, policy.runtime_age_days * 24):
        return 'younger than the runtime age'
    try:
        changes = [line for line in git(entry, 'status', '--porcelain', '--untracked-files=no').splitlines()]
    except (OSError, subprocess.CalledProcessError) as error:
        return f'git failed: {describe(error)[:80]}'
    if changes:
        return 'tracked changes'
    return None


def plan_runtimes(home, repo, policy, plan, commands, opened, references, roots=()):
    """Runtime checkouts in HOME and in `roots` (the btrfs volume's runtimes directory since 2026-10-26) are one
    population: the newest are kept across both."""
    repo = Path(repo).resolve()
    entries = [entry for root in [Path(home).resolve()] + [Path(root).resolve() for root in roots]
               for entry in root.glob(RUNTIME_PREFIX + '*')
               if real_directory(entry) and LAYOUTS['runtime-checkout'].fullmatch(entry.name)]
    entries.sort(key=lambda entry: entry.stat().st_mtime, reverse=True)
    for index, entry in enumerate(entries):
        if index < policy.runtime_keep_newest:
            plan.keep('runtime-checkout', 'newest runtimes are kept')
        elif entry.name in policy.keep:
            plan.keep('runtime-checkout', 'in the keep list')
        else:
            block = runtime_block(entry, repo, policy, commands, opened, references)
            if block:
                plan.keep('runtime-checkout', block)
            else:
                plan.removals.append(Removal('runtime-checkout', str(entry), str(entry.parent), 'unpinned and old',
                                             None, repo=str(repo)))


# --- the units' temporary roots --------------------------------------------------------------

def unit_tmpdirs(unit_directory, exclude=()):
    """TMPDIR roots the pipeline's user units set (`Environment=TMPDIR=...`), outside `exclude`, that exist."""
    found = set()
    for unit in sorted(Path(unit_directory).glob('vizier-*.service')):
        try:
            text = unit.read_text()
        except (OSError, UnicodeDecodeError):
            continue
        for line in text.splitlines():
            if line.strip().startswith('Environment='):
                found.update(re.findall(r'(?:^|[\s"=])TMPDIR=(/[^\s"]+)', line.strip()[len('Environment='):]))
    roots = []
    for value in sorted(found):
        path = Path(value)
        if (path.is_absolute() and real_directory(path) and path.resolve() == path and path != Path('/')
                and not any(inside(path, [Path(e)]) for e in exclude)):
            roots.append(path)
    return roots


# --- planning: outside the state directory ---------------------------------------------------

def worktree_block(entry, policy, commands, opened):
    if not (entry / '.git').exists():
        return 'not a git worktree'
    if str(entry) in commands or held_open(entry, opened):
        return 'in use by a process'
    # Read the times before `git status`, which may rewrite the index.
    newest = max([entry.stat().st_mtime, (entry / '.git').stat().st_mtime]
                 + [p.stat().st_mtime for p in (entry / '.git' / 'index', entry / 'index') if p.is_file()])
    try:
        changes = [line for line in git(entry, 'status', '--porcelain').splitlines() if not line.startswith('??')]
        if changes:
            return 'tracked changes'
        ancestor = subprocess.run(('git', '-C', str(entry), 'merge-base', '--is-ancestor', 'HEAD', 'origin/main'),
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0
        if not ancestor:
            return 'HEAD is not on origin/main'
        newest = max(newest, float(git(entry, 'log', '-1', '--format=%ct')))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        return f'git failed: {str(error)[:80]}'
    if not policy.older(newest, policy.volume_age_hours):
        return 'younger than the volume age'
    return None


def plan_volume(volume, policy, plan, commands, opened):
    for entry in sorted(Path(volume).iterdir()):
        if entry.name.startswith('.') or entry.name in VOLUME_KEEP or entry.name in policy.keep:
            continue
        if not real_directory(entry):
            continue
        if not re.fullmatch(NAME, entry.name):
            plan.keep('volume-worktree', 'name outside the layout')
            continue
        block = worktree_block(entry, policy, commands, opened)
        if block:
            plan.keep('volume-worktree', block)
        else:
            plan.removals.append(Removal('volume-worktree', str(entry), str(volume), 'merged and idle', None))


def fresh(entry, threshold):
    """True when anything in the tree changed after the threshold; stops at the first fresh item."""
    if entry.lstat().st_mtime >= threshold:
        return True
    if not real_directory(entry):
        return False
    for parent, directories, files in os.walk(entry):
        for name in directories + files:
            try:
                if (Path(parent) / name).lstat().st_mtime >= threshold:
                    return True
            except OSError:
                return True
    return False


def holds_socket(directory):
    """Whether a directory's own entries include a socket."""
    try:
        return any(stat.S_ISSOCK(child.lstat().st_mode) for child in directory.iterdir())
    except OSError:
        return True   # unreadable: keep it rather than guess


def plan_tmp(tmp, policy, plan, commands, opened):
    threshold = policy.now - policy.tmp_age_hours * HOURS
    for entry in sorted(Path(tmp).iterdir()):
        if entry.name.startswith('.') or entry.name in policy.keep:
            continue
        try:
            info = entry.lstat()
        except OSError:
            continue
        if info.st_uid != os.getuid() or stat.S_ISLNK(info.st_mode):
            continue
        if not (stat.S_ISDIR(info.st_mode) or stat.S_ISREG(info.st_mode)):
            continue
        if not re.fullmatch(NAME, entry.name):
            plan.keep('tmp-entry', 'name outside the layout')
            continue
        if stat.S_ISDIR(info.st_mode) and holds_socket(entry):
            # A tmux or agent socket directory: its server holds the socket, which no /proc fd names by path, and the
            # directory stays old while it lives. The collector removed ralph's /tmp/tmux-1001 twice (2026-09-26,
            # 2026-09-28) and took the operator's tmux session with it.
            plan.keep('tmp-entry', 'holds a socket')
        elif fresh(entry, threshold):
            plan.keep('tmp-entry', 'younger than the tmp age')
        elif str(entry) in commands or held_open(entry, opened):
            plan.keep('tmp-entry', 'in use by a process')
        else:
            plan.removals.append(Removal('tmp-entry', str(entry), str(tmp), 'old and unused', None))


# --- volume report ---------------------------------------------------------------------------

def filesystem_type(path):
    """The filesystem type holding `path` (`stat -f`), or None when it cannot be read."""
    try:
        return subprocess.run(('stat', '-f', '-c', '%T', str(path)), check=True, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout.strip() or None
    except (OSError, subprocess.CalledProcessError):
        return None


def plain_usage(path, kind):
    """Free space of a non-btrfs filesystem. On alpha the state directory sits on the root filesystem, where
    `btrfs filesystem usage` fails, and every hourly run reported volume-unknown and exited 1 (2026-10-06)."""
    stats = os.statvfs(path)
    return {'available': True, 'path': str(path), 'filesystem': kind,
            'free_bytes': stats.f_bavail * stats.f_frsize, 'total_bytes': stats.f_blocks * stats.f_frsize}


def volume_usage(path, btrfs):
    """Unallocated bytes and metadata fill of the filesystem holding `path`; free bytes when it is not btrfs."""
    kind = filesystem_type(path)
    if kind is not None and kind != 'btrfs':
        return plain_usage(path, kind)
    if not btrfs.binary:
        return {'available': False, 'reason': 'btrfs is not installed'}
    report = {'available': True, 'path': str(path)}
    try:
        text = btrfs.sudo('filesystem', 'usage', '-b', str(path))
        unallocated = re.search(r'Device unallocated:\s+(\d+)', text)
        metadata = re.search(r'Metadata,\w+: Size:(\d+), Used:(\d+)', text)
        data = re.search(r'Data,\w+: Size:(\d+), Used:(\d+)', text)
        if not (unallocated and metadata):
            raise ValueError('unrecognized btrfs filesystem usage output')
        report['unallocated_bytes'] = int(unallocated.group(1))
        report['metadata_size_bytes'], report['metadata_used_bytes'] = map(int, metadata.groups())
        if data:
            report['data_size_bytes'], report['data_used_bytes'] = map(int, data.groups())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        report.update(available=False, reason=str(error)[:300])
        return report
    size = report['metadata_size_bytes']
    report['metadata_percent'] = round(100.0 * report['metadata_used_bytes'] / size, 2) if size else 0.0
    return report


def journal_usage():
    result = {}
    for name, command in (('user', ('journalctl', '--user', '--disk-usage')),
                          ('system', ('journalctl', '--disk-usage'))):
        try:
            text = subprocess.run(command, check=True, text=True, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT).stdout.strip()
        except (OSError, subprocess.CalledProcessError) as error:
            result[name] = {'available': False, 'reason': str(error)[:200]}
            continue
        match = re.search(r'take up ([\d.]+)\s*([KMGT]?)', text)
        scale = {'': 1, 'K': 1 << 10, 'M': 1 << 20, 'G': 1 << 30, 'T': 1 << 40}
        result[name] = {'available': bool(match), 'text': text,
                        **({'bytes': int(float(match.group(1)) * scale[match.group(2)])} if match else {})}
    return result


def volume_status(usage, *, min_unallocated_gib, max_metadata_percent):
    if not usage.get('available'):
        return 'volume-unknown'
    if usage.get('filesystem', 'btrfs') != 'btrfs':
        # No metadata pool to exhaust; the free-space floor is the unallocated one.
        return 'healthy' if usage['free_bytes'] >= min_unallocated_gib * (1 << 30) else 'free-low'
    if usage['unallocated_bytes'] < min_unallocated_gib * (1 << 30):
        return 'unallocated-low'
    # Metadata chunks are allocated on demand from unallocated space, so a high share of the *allocated*
    # metadata is a risk only when little is left to allocate (2026-09-26 ENOSPC: 8 GiB "free", no chunks).
    # Alpha's volume read 93% with 896 GiB unallocated (2026-10-15), which is healthy.
    if (usage['metadata_percent'] > max_metadata_percent
            and usage['unallocated_bytes'] < metadata_headroom_bytes(min_unallocated_gib)):
        return 'metadata-high'
    return 'healthy'


def metadata_headroom_bytes(min_unallocated_gib):
    """Below this much unallocated space a full metadata pool counts against the volume."""
    return max(min_unallocated_gib * 4, 16) * (1 << 30)


# --- execution -------------------------------------------------------------------------------

def compact_file(compaction, opened, *, zstd=None):
    path = check_file(compaction)
    if held_open(path, opened):
        compaction.skipped = 'open by a process'
        return
    before = path.stat()
    target = path.with_name(path.name + ('.zst' if zstd else '.gz'))
    if target.exists():
        compaction.skipped = 'compressed copy already exists'
        return
    partial = target.with_name(target.name + '.partial')
    partial.unlink(missing_ok=True)
    if zstd:
        subprocess.run((zstd, '-q', '-T1', '-o', str(partial), str(path)), check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    else:
        with path.open('rb') as source, gzip.open(partial, 'wb', compresslevel=6) as sink:
            shutil.copyfileobj(source, sink)
    after = path.stat()
    if (after.st_mtime_ns, after.st_size) != (before.st_mtime_ns, before.st_size):
        partial.unlink()
        compaction.skipped = 'file changed during compression'
        return
    os.utime(partial, ns=(before.st_atime_ns, before.st_mtime_ns))
    os.replace(partial, target)
    path.unlink()
    compaction.bytes_after = target.stat().st_size
    compaction.done = True


def check_file(compaction):
    root, path = Path(compaction.root), Path(compaction.path)
    if root not in path.parents or path.resolve() != path or not path.is_file():
        raise ValueError(f'compaction target left its root or is not a regular file: {path}')
    if not re.fullmatch(rf'driver/workers/{HEX32}/attempt/.+', path.relative_to(root).as_posix()):
        raise ValueError(f'compaction target is not under a dispatch attempt: {path}')
    if path.name in NEVER_COMPACT or path.name.endswith('.bundle') or path.name.endswith(COMPRESSED):
        raise ValueError(f'compaction target is protected: {path}')
    return path


def log(message):
    print(message, file=sys.stderr, flush=True)


def apply_plan(plan, btrfs, *, dry_run, keep, opened, zstd=None, repos=()):
    for removal in plan.removals:
        try:
            check_layout(removal.kind, removal.root, removal.path, keep)
            if dry_run:
                log(f'would remove {removal.kind} {removal.path} ({removal.reason})')
                continue
            remove_path(removal, btrfs, keep=keep)
            removal.removed = True
            log(f'removed {removal.kind} {removal.path} ({removal.reason})')
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            removal.error = describe(error)
            log(f'failed {removal.kind} {removal.path}: {removal.error}')
    for compaction in plan.compactions:
        try:
            if dry_run:
                check_file(compaction)
                continue
            compact_file(compaction, opened, zstd=zstd)
            if compaction.done:
                log(f'compacted {compaction.path} {compaction.bytes_before} -> {compaction.bytes_after}')
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            compaction.error = describe(error)
            log(f'failed compaction {compaction.path}: {compaction.error}')
    if not dry_run and any(r.removed for r in plan.removals):
        for repo in repos:
            try:
                git(repo, 'worktree', 'prune')
            except (OSError, subprocess.CalledProcessError) as error:
                log(f'worktree prune in {repo} failed: {describe(error)}')


def describe(error):
    if isinstance(error, subprocess.CalledProcessError):
        return f'{error.cmd[0]} exited {error.returncode}: {(error.stderr or "").strip()[:300]}'
    return f'{type(error).__name__}: {error}'[:400]


def collect(state_dir, database, policy, *, apply=False, volume=None, tmp=None,
            min_unallocated_gib=4.0, max_metadata_percent=85.0, btrfs=None, compact=True, staging=None,
            runtimes=None):
    """`tmp` is one root or several; `runtimes` is {'home', 'repo', 'references', 'roots'?} to collect runtime
    checkouts."""
    started = time.monotonic()
    state = Path(state_dir).resolve()
    if not state.is_dir() or not (state / 'integrator').is_dir():
        raise ValueError(f'state directory lacks an integrator directory: {state}')
    btrfs = btrfs or Btrfs()
    # `staging` is the projection already read elsewhere (`read_remote_staging`); else the local database.
    staging = read_staging(database) if staging is None else staging
    commands = process_commands()
    opened = open_paths()
    plan = Plan()
    plan_batches(state, staging, policy, plan)
    plan_diagnostics(state, staging, policy, plan)
    plan_coordinator(state, staging, policy, plan)
    plan_dispatches(state, staging, policy, plan, commands)
    plan_attempts(state, staging, policy, plan, commands)
    if not compact:
        plan.compactions.clear()
    if volume:
        plan_volume(Path(volume).resolve(), policy, plan, commands, opened)
    tmp_roots = [tmp] if isinstance(tmp, (str, Path)) else list(tmp or ())
    for root in tmp_roots:
        plan_tmp(Path(root).resolve(), policy, plan, commands, opened)
    if runtimes:
        plan_runtimes(runtimes['home'], runtimes['repo'], policy, plan, commands, opened,
                      runtimes.get('references', ''), runtimes.get('roots', ()))
    before = volume_usage(state, btrfs)
    repos = [w / 'repo' for w in workers(state) if (w / 'repo').is_dir()]
    if runtimes:
        repos.append(Path(runtimes['repo']))
    if staging['repo'] and Path(staging['repo']).is_dir():
        repos.append(Path(staging['repo']))
    apply_plan(plan, btrfs, dry_run=not apply, keep=policy.keep, opened=opened,
               zstd=shutil.which('zstd'), repos=repos)
    after = volume_usage(state, btrfs) if apply else before
    status = volume_status(after, min_unallocated_gib=min_unallocated_gib,
                           max_metadata_percent=max_metadata_percent)
    compactions = plan.compactions
    report = {
        'contract': CONTRACT, 'at': time.time(), 'dry_run': not apply, 'state_dir': str(state),
        'database': str(Path(database).resolve()),
        'policy': {'min_age_hours': policy.min_age_hours, 'orphan_age_hours': policy.orphan_age_hours,
                   'volume_age_hours': policy.volume_age_hours, 'tmp_age_hours': policy.tmp_age_hours,
                   'compact_age_days': policy.compact_age_days, 'keep': sorted(policy.keep),
                   'volume_worktrees': str(volume) if volume else None,
                   'tmp': [str(root) for root in tmp_roots] or None,
                   'runtimes': ({'home': str(runtimes['home']), 'repo': str(runtimes['repo']),
                                 'roots': [str(root) for root in runtimes.get('roots', ())],
                                 'age_days': policy.runtime_age_days, 'keep_newest': policy.runtime_keep_newest}
                                if runtimes else None),
                   'min_unallocated_gib': min_unallocated_gib, 'max_metadata_percent': max_metadata_percent},
        'removals': [asdict(item) for item in plan.removals],
        'kept': plan.kept,
        'compaction': {'planned': len(compactions), 'done': sum(c.done for c in compactions),
                       'skipped': sum(1 for c in compactions if c.skipped),
                       'failed': sum(1 for c in compactions if c.error),
                       'bytes_before': sum(c.bytes_before for c in compactions),
                       'bytes_after': sum(c.bytes_after for c in compactions if c.done),
                       'files': [asdict(c) for c in compactions if c.error or c.skipped][:50]},
        'volume': {'before': before, 'after': after, 'status': status},
        'journal': journal_usage(),
        'errors': [asdict(item) for item in plan.removals if item.error],
        'elapsed_seconds': round(time.monotonic() - started, 3),
    }
    report['summary'] = summary(report)
    write_report(state, report)
    return report


def summary(report):
    counts = {}
    for item in report['removals']:
        key = item['kind']
        counts.setdefault(key, {'planned': 0, 'removed': 0, 'failed': 0})
        counts[key]['planned'] += 1
        counts[key]['removed'] += item['removed']
        counts[key]['failed'] += bool(item['error'])
    return counts


def write_report(state, report):
    directory = state / 'gc'
    directory.mkdir(exist_ok=True)
    # A plan never replaces the report of the last applied run.
    name = 'last-report.dry.json' if report.get('dry_run') else 'last-report.json'
    partial = directory / (name + '.tmp')
    partial.write_text(json.dumps(report, indent=1, default=str) + '\n')
    os.replace(partial, directory / name)


def exit_code(report):
    if report['volume']['status'] != 'healthy':
        return 1
    if report['errors'] or report['compaction']['failed']:
        return 1
    return 0
