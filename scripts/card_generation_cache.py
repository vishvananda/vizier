#!/usr/bin/env python3
"""Reuse deterministic card generation outputs across runs with identical inputs.

Card-set refreshes, playtest packs and the derived compliance corpus are pure
functions of their inputs. Since the corpus grew to 210 sets, regenerating all
of them on every preflight run costs minutes even when nothing feeding them
changed. This cache stores each complete output under a key that names every
input: tool fingerprints, exact input bytes and the generator contract.

A hit restores the same bytes a fresh run writes, so callers keep every
comparison, promotion and publication check they apply to fresh output. It
never records a check as passed: an entry exists only for output its producer
completed. Blobs are content addressed and verified on every read; a damaged,
missing or mismatched entry is a miss. `VIZIER_GENERATION_CACHE=verify`
regenerates on hits and fails when the cached bytes differ; `off` disables it.
"""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import time
from typing import Iterable, Mapping

CONTRACT = "card-generation-cache-v1"
MODE_VARIABLE = "VIZIER_GENERATION_CACHE"
ROOT_VARIABLE = "VIZIER_GENERATION_CACHE_DIR"
MODES = ("use", "verify", "off")
# Each compiler generation adds only the outputs it changed: unchanged sets
# share blobs. Prune the least recently used entries above this bound.
MAX_BYTES = 2 * 1024 * 1024 * 1024
# Environment that changes what Cargo compiles for the same sources. Paths,
# job counts and target directories do not; they must not split the key.
BUILD_VARIABLES = (
    "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS", "RUSTC",
    "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTC_BOOTSTRAP", "CARGO_BUILD_TARGET",
)


class CacheMismatch(ValueError):
    """A cached output differs from the bytes its producer generates now."""


def mode(environment: Mapping[str, str] | None = None) -> str:
    value = (environment if environment is not None else os.environ).get(MODE_VARIABLE, "use")
    if value not in MODES:
        raise ValueError(f"{MODE_VARIABLE} must be one of {', '.join(MODES)}")
    return value


def digest(value: object) -> str:
    encoded = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(encoded.encode()).hexdigest()


def file_sha256(path: Path) -> str:
    result = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1 << 20):
            result.update(chunk)
    return result.hexdigest()


def _walk(root: Path, top: Path) -> list[tuple[Path, str]]:
    files = []
    for parent, directories, names in os.walk(top):
        # Bytecode is written whenever Python imports a module, and derives
        # from the source beside it; it must not make an identical tree miss.
        directories[:] = [name for name in directories if name != "__pycache__"]
        names = [name for name in names if not name.endswith(".pyc")]
        if not names:
            continue
        parent = Path(parent)
        relative = str(parent.relative_to(root))
        prefix = "" if relative == "." else relative + os.sep
        # Resolve the directory's lexical ancestry once, not once per file.
        # Keep Path ordering (not string ordering) and never resolve symlinks.
        files.extend((parent / name, prefix + name) for name in names)
    return sorted(files)


def tree_digest(root: Path, relatives: Iterable[str]) -> str:
    """Hash names, modes and bytes below each path; absent paths count too."""
    result = hashlib.sha256()
    for relative in sorted(set(relatives)):
        top = root / relative
        if not top.exists():
            result.update(f"absent\0{relative}\0".encode())
            continue
        files = [(top, str(top.relative_to(root)))] if top.is_file() else _walk(root, top)
        for path, name in files:
            if path.is_symlink():
                result.update(f"link\0{name}\0{os.readlink(path)}\0".encode())
                continue
            data = path.read_bytes()
            executable = int(os.access(path, os.X_OK))
            result.update(f"file\0{name}\0{executable}\0{len(data)}\0".encode())
            result.update(data)
    return result.hexdigest()


def default_root(repository: Path) -> Path:
    """Shared by a repository's worktrees and validation slots, outside any target."""
    configured = os.environ.get(ROOT_VARIABLE)
    if configured:
        return Path(configured)
    try:
        common = subprocess.run(
            ("git", "rev-parse", "--path-format=absolute", "--git-common-dir"),
            cwd=repository, check=True, capture_output=True, text=True,
        ).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return repository / "target" / "generation-cache"
    return Path(common) / "vizier-generation-cache"


def _dep_info_paths(dep_info: Path) -> list[str]:
    text = dep_info.read_text(encoding="utf-8")
    first = text.split("\n", 1)[0]
    _, separator, dependencies = first.partition(": ")
    if not separator:
        raise ValueError(f"unexpected dep-info format in {dep_info}")
    # Make escapes spaces with a backslash; shlex reads them the same way.
    return shlex.split(dependencies.replace("$$", "$"))


def tool_fingerprint(repository: Path, executables: Iterable[Path],
                     command: Iterable[str], environment: Mapping[str, str]) -> str | None:
    """Identify what a freshly built Cargo binary computes, independent of its path.

    Cargo's dep-info lists every workspace source file the binary compiled,
    including files embedded with include_str!. Registry crates are fixed by
    Cargo.lock and the toolchain by rustc -vV. A build script can read
    undeclared inputs, so a binary with one in its closure is not cached.
    Validation slots and batch worktrees build the same sources at different
    paths; this key lets them share outputs where a binary hash would not.
    """
    repository = repository.resolve()
    files: set[Path] = set()
    for executable in executables:
        dep_info = Path(executable).with_suffix(".d")
        if not dep_info.is_file():
            return None
        for listed in _dep_info_paths(dep_info):
            path = Path(listed).resolve()
            if not path.is_relative_to(repository):
                return None
            files.add(path)
    if not files:
        return None
    packages = set()
    for path in files:
        # Embedded fixtures outside a package are hashed like any source.
        relative = path.relative_to(repository).parts
        if len(relative) > 2 and relative[0] == "crates":
            packages.add(repository / relative[0] / relative[1])
    if not packages:
        return None
    if any((package / "build.rs").exists() for package in packages):
        return None
    try:
        rustc = subprocess.run(("rustc", "-vV"), cwd=repository, env=dict(environment),
                               check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    inputs = [path.relative_to(repository).as_posix() for path in files]
    inputs += [(package / "Cargo.toml").relative_to(repository).as_posix() for package in packages]
    inputs += ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain",
               ".cargo/config.toml", ".cargo/config"]
    home = Path(environment.get("CARGO_HOME", str(Path.home() / ".cargo")))
    home_configuration = {
        name: file_sha256(home / name) if (home / name).is_file() else None
        for name in ("config", "config.toml")
    }
    return digest({
        "contract": CONTRACT,
        "command": list(command),
        "sources": tree_digest(repository, inputs),
        "rustc": rustc,
        "cargo_home_configuration": home_configuration,
        "environment": {
            name: environment[name] for name in sorted(environment)
            if name in BUILD_VARIABLES or name.startswith("CARGO_PROFILE_")
        },
    })


class Cache:
    def __init__(self, root: Path, *, maximum_bytes: int = MAX_BYTES) -> None:
        self.root = Path(root)
        self.maximum_bytes = maximum_bytes

    def _entry(self, namespace: str, key: Mapping) -> Path:
        return self.root / "entries" / namespace / f"{digest(dict(key))}.json"

    def _blob(self, sha256: str) -> Path:
        return self.root / "blobs" / sha256[:2] / sha256

    def get(self, namespace: str, key: Mapping) -> dict[str, bytes] | None:
        path = self._entry(namespace, key)
        try:
            record = json.loads(path.read_bytes())
            if record.get("contract") != CONTRACT or record.get("key") != json.loads(json.dumps(dict(key))):
                return None
            outputs = {}
            for name, sha256 in record["outputs"].items():
                data = self._blob(sha256).read_bytes()
                if hashlib.sha256(data).hexdigest() != sha256:
                    return None
                outputs[name] = data
            os.utime(path)
            return outputs
        except (OSError, ValueError, TypeError, KeyError, AttributeError):
            return None

    def put(self, namespace: str, key: Mapping, outputs: Mapping[str, bytes]) -> None:
        """Best effort: a cache that cannot be written leaves the fresh result intact."""
        try:
            hashes = {}
            for name, data in outputs.items():
                sha256 = hashlib.sha256(data).hexdigest()
                blob = self._blob(sha256)
                if not blob.is_file() or file_sha256(blob) != sha256:
                    _atomic_write(blob, data)
                hashes[name] = sha256
            _atomic_write(self._entry(namespace, key), json.dumps(
                {"contract": CONTRACT, "key": dict(key), "outputs": hashes},
                sort_keys=True, indent=1).encode())
            self.prune()
        except OSError:
            pass

    def prune(self) -> None:
        blobs = [path for path in (self.root / "blobs").glob("*/*") if path.is_file()]
        if sum(path.stat().st_size for path in blobs) <= self.maximum_bytes:
            return
        entries = sorted((self.root / "entries").glob("*/*.json"), key=lambda path: path.stat().st_mtime)
        # Drop the older half of the entries, then every blob none still names.
        for path in entries[: max(1, len(entries) // 2)]:
            path.unlink(missing_ok=True)
        referenced = set()
        for path in (self.root / "entries").glob("*/*.json"):
            try:
                referenced.update(json.loads(path.read_bytes())["outputs"].values())
            except (OSError, ValueError, TypeError, KeyError):
                path.unlink(missing_ok=True)
        # A blob written after this scan began is younger than a minute; keep it
        # for the writer that is about to name it.
        cutoff = time.time() - 60
        for path in blobs:
            if path.name not in referenced and path.stat().st_mtime < cutoff:
                path.unlink(missing_ok=True)


def _atomic_write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".tmp-", delete=False) as stream:
        temporary = Path(stream.name)
        try:
            stream.write(data)
        except BaseException:
            temporary.unlink(missing_ok=True)
            raise
    try:
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


def verified(cached: Mapping[str, bytes] | None, fresh: Mapping[str, bytes], label: str) -> None:
    if cached is not None and dict(cached) != dict(fresh):
        changed = sorted(name for name in fresh if cached.get(name) != fresh[name])
        raise CacheMismatch(f"cached {label} differs from fresh generation: {', '.join(changed)}")
