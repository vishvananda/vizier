"""Hand off disposable Cargo profiles between quiescent local integration turns.

Call under the worker lock and the recipient's integration lease, before its
model starts. Source and verification evidence stay with their original batch;
only compiled profiles move. Cache misses never reject an integration attempt.
"""

import json
import os
from pathlib import Path
import platform
import re
import subprocess
import time
import tomllib
import uuid
from card_agent_process import git

CONTRACT = 'card-integrator-build-cache-handoff-v1'
PROFILES = ('debug', 'fast', 'release', 'verify-checks', 'verify-minimal', 'wasm32-unknown-unknown')
MAX_BATCHES = 512
MAX_RECORD_BYTES = 4 * 1024 * 1024


def regular_directory(path):
    return path.resolve() == path and path.is_dir()


def record(path):
    if path.resolve() != path or not path.is_file() or path.stat().st_size > MAX_RECORD_BYTES:
        raise ValueError('cache handoff needs a bounded regular ownership record')
    value = json.loads(path.read_text())
    if not isinstance(value, dict):
        raise ValueError('cache ownership record must be an object')
    return value


def donor(directory):
    """A successful submission and released leases prove the old model is done."""
    root = directory / 'worktree'
    target = root / 'target'
    if not regular_directory(root) or not regular_directory(target):
        return None
    rounds = list(directory.glob('round-*'))
    if not rounds or len(rounds) > 64 or any(not regular_directory(path) for path in rounds):
        return None
    latest = None
    for path in rounds:
        lease_path = path / 'turn-resource.json'
        if not lease_path.exists():
            # A merely created round is not proof of stopped process ownership.
            return None
        lease = record(lease_path)
        if (lease.get('phase') != 'released' or lease.get('quiescence', {}).get('stopped') is not True
                or lease.get('intent', {}).get('host') != platform.node()):
            return None
        submitted = path / 'submitted.json'
        if not submitted.exists():
            continue
        result = record(submitted)
        if result.get('status') not in ('sealed', 'checkpointed') or result.get('batch') != directory.name:
            continue
        ready = record(path / 'ready.json')
        if not isinstance(ready.get('commit'), str) or not re.fullmatch('[0-9a-f]{40}', ready['commit']):
            continue
        current = (submitted.stat().st_mtime_ns, ready['commit'], path)
        if latest is None or current[0] > latest[0]:
            latest = current
    if latest is None or git(root, 'rev-parse', 'HEAD', timeout=10, stderr=subprocess.DEVNULL) != latest[1] or git(root, 'status', '--porcelain', timeout=10, stderr=subprocess.DEVNULL):
        return None
    if not any(regular_directory(target / name) for name in PROFILES):
        return None
    return {'directory': directory, 'target': target, 'commit': latest[1],
            'round': latest[2], 'completed_at_ns': latest[0]}


def workspace_packages(root):
    """Tracked manifests identify local packages whose old freshness cannot travel."""
    result = set()
    for name in git(root, 'ls-files', '-z', '--', 'Cargo.toml', '**/Cargo.toml', timeout=10, stderr=subprocess.DEVNULL).split('\0'):
        if not name:
            continue
        path = root / name
        if path.resolve() != path or not path.is_file():
            raise ValueError('cache reuse requires regular local package manifests')
        package = tomllib.loads(path.read_text()).get('package', {}).get('name')
        if package is not None:
            if not isinstance(package, str) or not re.fullmatch('[A-Za-z0-9_-]+', package):
                raise ValueError('cache reuse cannot identify a local Cargo package')
            result.add(package)
    return result


def invalidate_local_fingerprints(profile, packages, archive):
    """Keep external dependencies, but force Cargo to rebuild local package inputs.

    Source timestamps may predate the donated build. Cargo can otherwise reuse
    an old executable even though the recipient's source differs. Quarantine
    local fingerprints before making any profile visible to the new worktree.
    """
    paths = [profile / '.fingerprint',
             *[profile / name / '.fingerprint' for name in ('debug', 'release', 'fast')]]
    moved = []
    for path in paths:
        if not path.exists():
            continue
        if not regular_directory(path):
            raise ValueError('Cargo fingerprint directory is not regular')
        for entry in path.iterdir():
            if not any(entry.name.startswith(package + '-') for package in packages):
                continue
            if not regular_directory(entry):
                raise ValueError('local Cargo fingerprint is not a regular directory')
            destination = archive / profile.name / entry.relative_to(profile)
            destination.parent.mkdir(parents=True, exist_ok=True)
            os.rename(entry, destination)
            moved.append(str(entry.relative_to(profile)))
    return moved


def handoff(root, directory):
    """Move one finished donor's profiles without copying, deleting, or sharing them."""
    started = time.monotonic()
    root, directory = Path(root).absolute(), Path(directory).absolute()
    result = {'contract': CONTRACT, 'status': 'miss', 'validation_credit': False,
              'moved': [], 'skipped': [], 'errors': []}
    try:
        batches = directory.parent
        target = root / 'target'
        if (batches.name != 'batches' or root != directory / 'worktree'
                or not regular_directory(directory) or not regular_directory(root)
                or target.resolve() != target):
            raise ValueError('cache handoff requires this private batch worktree')
        if all((target / name).exists() for name in PROFILES):
            return {**result, 'reason': 'recipient already has compiled profiles'}
        candidates = list(batches.iterdir())
        if len(candidates) > MAX_BATCHES:
            return {**result, 'reason': 'batch inventory exceeds the cache discovery bound'}
        choices = []
        for path in candidates:
            if path == directory or not re.fullmatch('[0-9a-f]{24,32}', path.name) or not regular_directory(path):
                continue
            try:
                if value := donor(path):
                    choices.append(value)
            except (ValueError, TypeError, AttributeError, OSError, subprocess.SubprocessError) as error:
                result['errors'].append({'batch': path.name, 'reason': str(error)[:300]})
        if not choices:
            return {**result, 'reason': 'no released local turn has reusable profiles'}
        chosen = max(choices, key=lambda value: value['completed_at_ns'])
        packages = workspace_packages(root) | workspace_packages(chosen['directory'] / 'worktree')
        target.mkdir(exist_ok=True)
        result.update(donor=str(chosen['directory']), donor_commit=chosen['commit'])
        # Recheck immediately before mutation. The caller's worker lock prevents
        # another managed local model from resuming the donor during the handoff.
        if donor(chosen['directory']) != chosen:
            raise ValueError('cache donor changed before handoff')
        journal = directory / 'runtime' / 'build-cache-handoff.json'
        journal.parent.mkdir(parents=True, exist_ok=True)
        from card_agent_integrator_lease import save
        archive = journal.parent / 'build-cache-fingerprints' / uuid.uuid4().hex
        result['invalidated_local_fingerprints'] = {}
        save(journal, {**result, 'status': 'moving'})
        for name in PROFILES:
            source, destination = chosen['target'] / name, target / name
            if destination.exists() or destination.is_symlink():
                result['skipped'].append({'profile': name, 'reason': 'recipient already owns this profile'})
                continue
            if not regular_directory(source) or source.stat().st_dev != target.stat().st_dev:
                result['skipped'].append({'profile': name, 'reason': 'no regular same-filesystem donor profile'})
                continue
            try:
                result['invalidated_local_fingerprints'][name] = invalidate_local_fingerprints(
                    source, packages, archive)
                # Rename is constant-space. Never fall back to a large copy or
                # overwrite a recipient profile; source/evidence are not moved.
                os.rename(source, destination)
                result['moved'].append(name)
            except (ValueError, OSError) as error:
                result['errors'].append({'profile': name, 'reason': str(error)[:300]})
            save(journal, {**result, 'status': 'moving'})
        result['status'] = 'reused' if result['moved'] else 'miss'
        result['elapsed_seconds'] = time.monotonic() - started
        save(journal, result)
    except (ValueError, TypeError, AttributeError, OSError, subprocess.SubprocessError) as error:
        result['errors'].append({'reason': str(error)[:300]})
    return result
