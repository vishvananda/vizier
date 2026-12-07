"""Prepare assigned canonical sources for a scoped check, without promotion."""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import tempfile

from card_agent_contract import ORACLE_ID


def regular_catalog(root: Path, set_code: str) -> Path:
    if re.fullmatch(r"[A-Z0-9]{3}", set_code) is None:
        raise ValueError("canonical source preparation requires an exact set code")
    path = root / "fixtures/cards/sets" / set_code / "candidates.jsonl"
    if any(part.is_symlink() for part in (path, *path.parents)):
        raise ValueError("canonical source catalog must not use symlinks")
    if not path.is_file():
        raise ValueError("canonical source preparation requires an existing catalog")
    return path


def rows(data: bytes) -> dict[str, bytes]:
    result = {}
    for line in data.splitlines(keepends=True):
        if not line.strip():
            continue
        value = json.loads(line)
        oracle = value.get("oracle_id") if isinstance(value, dict) else None
        if not isinstance(oracle, str) or ORACLE_ID.fullmatch(oracle) is None or oracle in result:
            raise ValueError("canonical source catalog has invalid or duplicate Oracle identities")
        result[oracle] = line
    return result


def assigned_catalog(original: bytes, fresh: bytes, assigned: set[str]) -> bytes:
    old_rows, fresh_rows = rows(original), rows(fresh)
    missing = sorted(assigned - fresh_rows.keys())
    if missing:
        raise ValueError(f"assigned Oracle identity still does not compile: {missing[0]}")
    fresh_rows = {oracle: line if line.endswith(b"\n") else line + b"\n"
                  for oracle, line in fresh_rows.items()}
    replacements = {old_rows[oracle]: fresh_rows[oracle] for oracle in assigned & old_rows.keys()}
    output = b"".join(replacements.get(line, line) for line in original.splitlines(keepends=True))
    for oracle in sorted(assigned - old_rows.keys()):
        if output and not output.endswith(b"\n"):
            output += b"\n"
        output += fresh_rows[oracle]
    return output


def replace_bytes(path: Path, data: bytes, mode: int) -> None:
    # Cargo tracks embedded catalogs by mtime. A byte-identical preparation or
    # restoration must not invalidate their compiled consumers.
    if (not path.is_symlink() and path.is_file()
            and path.stat().st_mode == mode and path.read_bytes() == data):
        return
    # Replacing the directory entry does not follow a symlink left by a child.
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        temporary = Path(stream.name)
        try:
            stream.write(data)
            stream.flush()
            os.chmod(temporary, mode)
            os.replace(temporary, path)
        finally:
            temporary.unlink(missing_ok=True)


def parent_identity(root: Path, path: Path) -> list[tuple[Path, int, int]]:
    result = []
    for parent in path.parents:
        if parent.is_symlink() or not parent.is_dir():
            raise ValueError("canonical catalog parent directory changed; restoration refused")
        stat = parent.stat()
        result.append((parent, stat.st_dev, stat.st_ino))
        if parent == root:
            return result
    raise ValueError("canonical catalog is outside its repository")


def refresh(root: Path, set_code: str, scratch: Path, environment: dict, checked) -> bytes:
    manager = root / "scripts/manage-card-set.py"
    snapshot = Path(environment.get("VIZIER_ORACLE_GRAMMAR_SOURCE")
                    or root / "research/snapshots/oracle-grammar-source.jsonl.gz")
    faces = Path(environment.get("VIZIER_ORACLE_FACES")
                 or root / "research/snapshots/oracle-faces.jsonl.gz")
    inventory, candidates, audit = (scratch / name for name in
                                   ("source-inventory.json", "candidates.jsonl", "audit.json"))
    checked(("python3", str(manager), "--set-code", set_code, "source-inventory", str(inventory)),
            root, environment)
    # The shared refresher checks the raw source pin before building the
    # compiler and reuses the output of an identical earlier refresh.
    checked(("python3", str(Path(__file__).resolve().with_name("card_set_refresh.py")),
             "--root", str(root), "--published-faces", str(faces),
             str(snapshot), str(inventory), str(candidates), str(audit)),
            root, environment)
    return candidates.read_bytes()


def refreshed(root: Path, set_code: str, environment: dict, checked) -> tuple[bytes, bytes]:
    """The catalog as the refresh found it and the refresh's output, for `prepared(..., refreshed=)`.

    A refresh reads only its own set, so a packet union refreshes its sets at once and then
    prepares them in order."""
    original = regular_catalog(root.resolve(), set_code).read_bytes()
    with tempfile.TemporaryDirectory(prefix="vizier-canonical-sources-") as directory:
        return original, refresh(root.resolve(), set_code, Path(directory), environment, checked)


@contextmanager
def prepared(root: Path, set_code: str, oracle_ids: list[str], environment: dict, checked, *, refreshed=None):
    """Caller holds the normal check lock; restore before promotion and audit.

    `refreshed` is an earlier `refreshed()` of this set; the catalog must still be what it read."""
    if not isinstance(oracle_ids, list) or not 1 <= len(oracle_ids) <= 32 or any(
            not isinstance(oracle, str) or ORACLE_ID.fullmatch(oracle) is None for oracle in oracle_ids):
        raise ValueError("canonical source preparation requires one through 32 distinct Oracle IDs")
    assigned = set(oracle_ids)
    if len(assigned) != len(oracle_ids):
        raise ValueError("canonical source preparation requires distinct Oracle IDs")
    root = root.resolve()
    path = regular_catalog(root, set_code)
    original, mode = path.read_bytes(), path.stat().st_mode
    parents = parent_identity(root, path)
    try:
        with tempfile.TemporaryDirectory(prefix="vizier-canonical-sources-") as directory:
            if refreshed is None:
                fresh = refresh(root, set_code, Path(directory), environment, checked)
            elif refreshed[0] != original:
                raise ValueError("canonical catalog changed during source refresh")
            else:
                fresh = refreshed[1]
            if (regular_catalog(root, set_code).read_bytes() != original
                    or path.stat().st_mode != mode or parent_identity(root, path) != parents):
                raise ValueError("canonical catalog changed during source refresh")
            prepared_bytes = assigned_catalog(original, fresh, assigned)
            replace_bytes(path, prepared_bytes, mode)
            print("Prepared assigned canonical sources (not behavior verification): "
                  f"catalog_sha256={hashlib.sha256(prepared_bytes).hexdigest()} "
                  f"original_sha256={hashlib.sha256(original).hexdigest()}", flush=True)
            yield
            if (regular_catalog(root, set_code).read_bytes() != prepared_bytes
                    or path.stat().st_mode != mode or parent_identity(root, path) != parents):
                raise ValueError("canonical catalog changed during scoped behavior checks")
    finally:
        if parent_identity(root, path) != parents:
            raise ValueError("canonical catalog parent directory changed; restoration refused")
        replace_bytes(path, original, mode)
        if regular_catalog(root, set_code).read_bytes() != original:
            raise ValueError("canonical source restoration failed")
