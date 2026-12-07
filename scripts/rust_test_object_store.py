"""Keep one verified private executable for unchanged bytes.

The object store grants no test-result credit. Busy or damaged objects use a
new private copy, never a wait or an overwrite of another generation's bytes.
"""

import os
from pathlib import Path
import tempfile

from card_agent_snapshots import clone_or_copy
from card_agent_process import acquire_flock


def checked_copy(source, destination, expected, identify):
    clone_or_copy(source, destination)
    destination.chmod(0o555)
    if identify(source) != expected or identify(destination) != expected:
        raise ValueError('Rust executable changed while preserving its generation')
    return destination


def private_copy(root, source, expected, identify):
    directory = Path(tempfile.mkdtemp(prefix='generation-', dir=root))
    return checked_copy(source, directory / source.name, expected, identify)


def preserve(checkout, source, expected, identify):
    root = Path(checkout) / 'target/verify/rust-executables'
    if root.resolve() != root:
        raise ValueError('Rust executable generations must not traverse a symlink')
    root.mkdir(parents=True, exist_ok=True)
    objects = root / 'objects'
    checksum = expected['sha256']
    lock = None
    try:
        objects.mkdir(exist_ok=True)
        if objects.resolve() != objects:
            return private_copy(root, source, expected, identify)
        lock = os.open(objects / (checksum + '.lock'), os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        acquire_flock(lock, blocking=False)
        directory = objects / checksum
        directory.mkdir(exist_ok=True)
        if directory.resolve() != directory:
            return private_copy(root, source, expected, identify)
        destination = directory / source.name
        if destination.exists() or destination.is_symlink():
            try:
                if identify(destination) == expected and not destination.stat().st_mode & 0o222:
                    if identify(source) != expected:
                        raise ValueError('Rust executable changed while reusing its private copy')
                    return destination
            except (OSError, ValueError):
                pass
            return private_copy(root, source, expected, identify)
        # Publish only a finished copy. An interrupted copy is never discovered
        # at an object's final path. No hard link points back into Cargo output.
        with tempfile.TemporaryDirectory(prefix='copy-', dir=root) as temporary:
            staged = checked_copy(source, Path(temporary) / source.name, expected, identify)
            os.link(staged, destination)
        return destination
    except (OSError, ValueError):
        return private_copy(root, source, expected, identify)
    finally:
        if lock is not None:
            os.close(lock)
