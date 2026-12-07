"""Coordinate cache readers and pruning without replacing lock inodes."""

from contextlib import contextmanager, ExitStack
import os
from pathlib import Path
import stat
import sys

from card_agent_process import acquire_flock

USE_LOCK = '.card-build-cache-use.lock'


def open_directory(path, *, create=False):
    path = Path(path).absolute()
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    descriptor = os.open(path.anchor, flags)
    try:
        for part in path.parts[1:]:
            if create:
                try:
                    os.mkdir(part, dir_fd=descriptor)
                except FileExistsError:
                    pass
            child = os.open(part, flags, dir_fd=descriptor)
            os.close(descriptor)
            descriptor = child
        return descriptor
    except BaseException:
        os.close(descriptor)
        raise


class Busy(ValueError):
    def __init__(self, path):
        self.path = str(path)
        super().__init__('build cache is in use: ' + self.path)


def same_lock(path, descriptor):
    actual, expected = Path(path).lstat(), os.fstat(descriptor)
    if (not stat.S_ISREG(actual.st_mode) or actual.st_dev != expected.st_dev
            or actual.st_ino != expected.st_ino):
        raise ValueError('build cache lock identity changed: ' + str(path))


@contextmanager
def lock(path, *, exclusive, blocking=False, create=True):
    path = Path(path).absolute()
    if path.parent.resolve() != path.parent:
        raise ValueError('build cache lock parent must not traverse a symlink: ' + str(path))
    try:
        parent = open_directory(path.parent, create=create)
    except FileNotFoundError:
        if create:
            raise
        yield None
        return
    try:
        descriptor = os.open(path.name, os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK
                             | (os.O_CREAT if create else 0), 0o600, dir_fd=parent)
    except FileNotFoundError:
        if create:
            raise
        yield None
        return
    finally:
        os.close(parent)
    try:
        if not stat.S_ISREG(os.fstat(descriptor).st_mode):
            raise ValueError('build cache lock must be a regular file: ' + str(path))
        try:
            acquire_flock(descriptor, exclusive=exclusive, blocking=False)
        except BlockingIOError:
            if not blocking:
                raise Busy(path) from None
            print('Waiting for build cache cleanup lock: ' + str(path), file=sys.stderr, flush=True)
            acquire_flock(descriptor, exclusive=exclusive)
        same_lock(path, descriptor)
        yield descriptor
        same_lock(path, descriptor)
    finally:
        os.close(descriptor)


@contextmanager
def use(root, environment=None):
    environment = os.environ if environment is None else environment
    root = Path(root).resolve()
    target = Path(environment.get('CARGO_TARGET_DIR', str(root / 'target')))
    target = target if target.is_absolute() else root / target
    # Nested verification and Rust runners can hold these shared leases together.
    with ExitStack() as stack:
        for directory in sorted({root / 'target', target.resolve()}):
            stack.enter_context(lock(directory / USE_LOCK, exclusive=False, blocking=True))
        yield
