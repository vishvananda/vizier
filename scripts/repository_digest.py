import hashlib
import json


def canonical(value: object) -> str:
    """The existing review digest encoding as canonical ASCII JSON."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)


def canonical_bytes(value: object) -> bytes:
    """The existing review digest encoding, including ASCII JSON escapes."""
    return canonical(value).encode("utf-8")


def digest(value: object) -> str:
    return hashlib.sha256(canonical_bytes(value)).hexdigest()
