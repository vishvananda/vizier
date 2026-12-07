"""One bounded, disposable decoded-printing selection, never validation results."""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import tempfile
from typing import Callable


# The whole selection is one entry. At 210 imported sets on 2026-09-23 it
# encoded to 25 MB, over the earlier 16 MB bound, so every import rescanned the
# snapshot (12 s) and never wrote a hit; a hit reads it back in about 1 s.
MAX_BYTES = 256 * 1024 * 1024
READER_FILES = ("card_corpus.py", "card_set.py", "card_support.py", "membership_cache.py")


def reader_hash() -> str:
    digest = hashlib.sha256()
    for name in READER_FILES:
        data = Path(__file__).with_name(name).read_bytes()
        digest.update(name.encode("ascii"))
        digest.update(len(data).to_bytes(8, "big"))
        digest.update(data)
    return digest.hexdigest()


def encoded(value: object) -> bytes:
    return json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode()


def read(path: Path, key: dict) -> dict | None:
    try:
        with path.open("rb") as stream:
            data = stream.read(MAX_BYTES + 1)
        if len(data) > MAX_BYTES:
            return None
        record = json.loads(data)
        if record["key"] != key:
            return None
        payload = record["payload"]
        if hashlib.sha256(encoded(payload)).hexdigest() != record["payload_sha256"]:
            return None
        if set(payload) != set(key["sets"]):
            return None
        for members, originals in payload.values():
            if not isinstance(members, list) or not isinstance(originals, dict):
                return None
            if not all(isinstance(member, dict) for member in members):
                return None
            if not all(
                isinstance(oracle_id, str)
                and isinstance(codes, list)
                and all(isinstance(code, str) for code in codes)
                for oracle_id, codes in originals.items()
            ):
                return None
        return {code: (members, originals) for code, (members, originals) in payload.items()}
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError):
        return None


def write(path: Path, key: dict, payload: dict) -> None:
    data = encoded({
        "key": key,
        "payload": payload,
        "payload_sha256": hashlib.sha256(encoded(payload)).hexdigest(),
    })
    if len(data) > MAX_BYTES:
        return
    temporary = None
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".membership-", delete=False) as out:
            temporary = Path(out.name)
            out.write(data)
        os.replace(temporary, path)
    except OSError:
        # A disposable acceleration cache cannot make a valid import fail.
        pass
    finally:
        if temporary is not None:
            try:
                temporary.unlink(missing_ok=True)
            except OSError:
                pass


def select(
    path: Path,
    snapshot_sha256: str,
    set_codes: list[str],
    scan: Callable[[], dict],
    *,
    checked: bool = False,
) -> dict:
    """Call only after verifying the current snapshot bytes against the pin.

    The key excludes support records and collection metadata: callers must
    validate those against the selected rows on both hits and misses. The
    checksum detects accidental cache damage, not hostile local tool changes.
    """
    key = {"snapshot_sha256": snapshot_sha256, "reader_sha256": reader_hash(), "sets": sorted(set_codes)}
    cached = read(path, key)
    if cached is not None and not checked:
        return cached
    fresh = scan()
    if cached is not None and cached != fresh:
        raise ValueError("membership cache disagrees with the complete snapshot scan")
    write(path, key, fresh)
    return fresh
