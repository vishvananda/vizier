"""Lease fixed source/build paths for committed card validation.

Cache discovery, uncertain prior ownership, and contention fall back to the
candidate checkout. A slot never grants validation credit and never moves source
or evidence from a candidate. Interrupted ownership is retained, not guessed dead.
"""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time
import uuid

import card_agent_build_freshness as freshness
from card_agent_integrator_lease import save
from card_agent_process import acquire_flock, observe_groups, OperationalFailure
from card_agent_process import git


CONTRACT = 'card-validation-slot-v1'
MAX_SLOTS = 2
MAX_POOL_BYTES = 20 * 1024 ** 3
PURPOSE_SLOTS = {'validation': tuple(f'slot-{number:02}' for number in range(MAX_SLOTS)),
                 'characterization-base': ('characterization-base',),
                 'characterization-source': ('characterization-source',)}


def pool(root):
    common = Path(git(root, 'rev-parse', '--path-format=absolute', '--git-common-dir')).resolve()
    # Source under .git is denied by Vite and other product tools. Keep one
    # shared, repository-scoped pool beside the repository, outside its source
    # and metadata. Existing pools remain untouched until their owners finish.
    identity = hashlib.sha256(os.fsencode(common)).hexdigest()[:24]
    return common.parent.parent / f'.vizier-card-validation-{identity}'


def read(path):
    if path.resolve() != path or not path.is_file():
        raise ValueError('stable slot ownership must be a regular local file')
    value = json.loads(path.read_text())
    if not isinstance(value, dict):
        raise ValueError('stable slot record must be an object')
    return value


def size(path):
    if not path.exists():
        return 0
    return int(subprocess.check_output(('du', '-sk', str(path)), stderr=subprocess.PIPE).split()[0]) * 1024


def allocated(parent):
    return sum(size(parent / name / 'worktree' / 'target')
               for names in PURPOSE_SLOTS.values() for name in names)


def describe(root, purpose='validation'):
    parent = pool(root)
    return {'contract': CONTRACT, 'pool': str(parent), 'purpose': purpose,
            'maximum_slots': len(PURPOSE_SLOTS[purpose]), 'purposes': PURPOSE_SLOTS,
            'maximum_pool_slots': sum(map(len, PURPOSE_SLOTS.values())),
            'maximum_pool_bytes': MAX_POOL_BYTES, 'all_profiles_in_quota': True,
            'on_unavailable': ('Run the same required checks in the private candidate checkout; no cache credit.'
                if purpose == 'validation' else 'Run the exact disposable diagnostic with a separate target; no cache credit.'),
            'recovery': 'Unfinished slot ownership is retained. Use its original integration process recovery; '
                        'do not clear an ownership record to make a cache reusable.',
            'computation_reuse': False}


def retain(directory, info):
    save(Path(directory) / 'build-slot.json', info)
    print('Build slot: ' + json.dumps({key: info[key] for key in ('status', 'root', 'reason') if key in info}), flush=True)


def save_ownership(lease, state, info):
    """Cache metadata failure cannot turn a completed check into a retry."""
    try:
        save(lease, state)
    except OSError as error:
        # The initial running lease or an existing worktree without a lease
        # continues to prevent acquisition. Do not erase either on failure.
        info['ownership_write_error'] = str(error)
        return False
    return True


def release_cache(slot, cache, current, info):
    """Only called with stopped children and clean source, under the slot lock."""
    try:
        save(cache, current)
        pool_bytes = allocated(slot.parent)
        target = slot / 'worktree' / 'target'
        if pool_bytes > MAX_POOL_BYTES and target.is_dir():
            if target.resolve() != target:
                raise ValueError('cannot reclaim a symlinked build target')
            shutil.rmtree(target)
            cache.unlink()
            info['evicted_after_use'] = True
        return True
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        info['cache_write_error'] = str(error)
        return False


def acquire(root, purpose='validation'):
    parent = pool(root)
    parent.mkdir(exist_ok=True)
    if parent.resolve() != parent:
        raise ValueError('stable slot pool must not use symlinks')
    for name in PURPOSE_SLOTS[purpose]:
        slot = parent / name
        slot.mkdir(exist_ok=True)
        if slot.resolve() != slot:
            continue
        lock = os.open(slot / 'slot.lock', os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        keep = False
        try:
            try:
                acquire_flock(lock, blocking=False)
            except BlockingIOError:
                continue
            record = slot / 'lease.json'
            if record.exists():
                value = read(record)
                if (value.get('contract') != CONTRACT or value.get('phase') != 'released'
                        or value.get('stopped') is not True or value.get('clean_source') is not True):
                    continue
            elif (slot / 'worktree').exists():
                continue
            keep = True
            return slot, lock
        finally:
            if not keep:
                os.close(lock)
    return None


@contextmanager
def checkout(root, commit, directory, environment, *, purpose='validation', capture_inputs=None):
    started = time.monotonic()
    root = Path(root).resolve()
    info = {'contract': CONTRACT, 'status': 'miss', 'root': str(root), 'purpose': purpose,
            'computation_reuse': False}
    chosen = None
    try:
        chosen = acquire(root, purpose)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        info['reason'] = str(error)
    if chosen is None:
        info.setdefault('reason', 'no released slot is available')
        info['preparation_seconds'] = time.monotonic() - started
        retain(directory, info)
        yield root, info
        return
    slot, lock = chosen
    worktree = slot / 'worktree'
    lease = slot / 'lease.json'
    state = {'contract': CONTRACT, 'phase': 'running', 'token': uuid.uuid4().hex,
             'commit': commit, 'source': str(root), 'evidence': str(directory), 'owner_pid': os.getpid(),
             'purpose': purpose}
    try:
        save(lease, state)
        if worktree.exists():
            if worktree.resolve() != worktree or git(worktree, 'status', '--porcelain'):
                raise ValueError('prior validation slot has retained source changes')
            git(worktree, 'switch', '--quiet', '--detach', commit)
        else:
            git(root, 'worktree', 'add', '--quiet', '--detach', str(worktree), commit)
        if not freshness.compatible_configuration(root, worktree, environment):
            raise ValueError('fixed checkout would inherit different Cargo configuration; use the private candidate')
        cache = slot / 'freshness.json'
        previous = read(cache) if cache.exists() else None
        # All profiles, including release/WASM/custom targets, belong to this
        # disposable slot. Receipts and diagnostics always live outside it.
        pool_bytes = allocated(slot.parent)
        if pool_bytes > MAX_POOL_BYTES and (worktree / 'target').exists():
            if (worktree / 'target').resolve() != worktree / 'target':
                raise ValueError('cannot reclaim a symlinked build target')
            shutil.rmtree(worktree / 'target')
            previous = None
        effective = {**environment, 'CARGO_TARGET_DIR': str(worktree / 'target')}
        external = capture_inputs(worktree, effective) if capture_inputs else None
        current, changes = freshness.prepare(worktree, previous, effective, extra_configuration=external)
        changed = changes.pop('changed_paths')
        save(Path(directory) / 'build-slot-inputs.json', {'changed_paths': changed})
        changes.update(changed_path_count=len(changed), changed_paths_sha256=freshness.digest(changed))
        info.update(status='leased', root=str(worktree), slot=str(slot), source=current['source'],
                    freshness=changes, pool_allocated_bytes=pool_bytes, maximum_pool_bytes=MAX_POOL_BYTES,
                    preparation_seconds=time.monotonic() - started)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        # A setup miss changes no candidate source and must not restart a model.
        info.update(status='miss', root=str(root), reason=str(error))
        info['preparation_seconds'] = time.monotonic() - started
        state.update(phase='retained', reason=str(error))
        try:
            save_ownership(lease, state, info)
        finally:
            os.close(lock)
        retain(directory, info)
        yield root, info
        return
    failure = None
    try:
        retain(directory, info)
        with observe_groups() as observations:
            try:
                yield worktree, info
            except BaseException as error:
                failure = error
                raise
            finally:
                stopped = (not isinstance(failure, (OperationalFailure, KeyboardInterrupt, SystemExit, OSError))
                           and all(item['stopped'] for item in observations))
                clean = not git(worktree, 'status', '--porcelain')
                reusable = stopped and clean and release_cache(slot, cache, current, info)
                state.update(phase='released' if reusable else 'retained',
                             groups=observations, clean_source=clean, stopped=stopped, finished_ns=time.time_ns())
                recorded = save_ownership(lease, state, info)
                info.update(released=reusable and recorded, lease_seconds=time.monotonic() - started)
                save(Path(directory) / 'build-slot.json', info)
                if not stopped and failure is None:
                    raise OperationalFailure('validation-processes', ['stable-validation-slot'],
                        'validation children remain live or unverified; retain the slot and recover its owning integration process')
                if not clean and failure is None:
                    raise ValueError('validation changed the fixed checkout source; retain its slot')
    finally:
        os.close(lock)
