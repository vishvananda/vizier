"""Length-framed persistent adapter protocol."""

from __future__ import annotations

from dataclasses import dataclass
import json
from typing import BinaryIO


class ProtocolError(ValueError):
    pass


@dataclass(frozen=True)
class Ready:
    version: int
    metadata: dict


@dataclass(frozen=True)
class ResultFrame:
    request_id: int
    result_code: int
    payload: bytes


def _read_line(stream: BinaryIO, limit: int) -> bytes:
    data = bytearray()
    while len(data) <= limit:
        chunk = stream.read(1)
        if not chunk:
            raise ProtocolError("unexpected EOF while reading frame header")
        if chunk == b"\n":
            return bytes(data)
        data.extend(chunk)
    raise ProtocolError("frame header exceeds the byte limit")


def _read_exact(stream: BinaryIO, length: int) -> bytes:
    data = bytearray()
    while len(data) < length:
        chunk = stream.read(length - len(data))
        if not chunk:
            raise ProtocolError("unexpected EOF while reading frame payload")
        data.extend(chunk)
    trailer = stream.read(1)
    if trailer != b"\n":
        raise ProtocolError("frame payload lacks its trailing LF")
    return bytes(data)


def _uint(value: bytes, field: str) -> int:
    if not value or not value.isdigit():
        raise ProtocolError(f"{field} must be an unsigned decimal integer")
    return int(value)


def read_ready(stream: BinaryIO, header_limit: int, metadata_limit: int) -> Ready:
    fields = _read_line(stream, header_limit).split(b" ")
    if len(fields) != 3 or fields[0] != b"READY":
        raise ProtocolError("expected READY frame")
    version = _uint(fields[1], "READY version")
    length = _uint(fields[2], "READY metadata length")
    if length > metadata_limit:
        raise ProtocolError("READY metadata exceeds the byte limit")
    payload = _read_exact(stream, length)
    try:
        metadata = json.loads(payload)
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ProtocolError("READY metadata is not a UTF-8 JSON object") from error
    if not isinstance(metadata, dict):
        raise ProtocolError("READY metadata must be a JSON object")
    return Ready(version, metadata)


def write_ready(stream: BinaryIO, metadata: dict) -> None:
    payload = json.dumps(metadata, sort_keys=True, separators=(",", ":")).encode("utf-8")
    version = metadata.get("protocol")
    if not isinstance(version, int) or version < 1:
        raise ProtocolError("READY metadata needs a positive protocol version")
    stream.write(f"READY {version} {len(payload)}\n".encode("ascii"))
    stream.write(payload)
    stream.write(b"\n")
    stream.flush()


def read_case(stream: BinaryIO, header_limit: int, input_limit: int) -> tuple[int, bytes] | None:
    first = stream.read(1)
    if not first:
        return None
    fields = (first + _read_line(stream, header_limit - 1)).split(b" ")
    if len(fields) != 3 or fields[0] != b"CASE":
        raise ProtocolError("expected CASE frame")
    request_id = _uint(fields[1], "CASE request ID")
    length = _uint(fields[2], "CASE input length")
    if length > input_limit:
        raise ProtocolError("CASE input exceeds the byte limit")
    return (request_id, _read_exact(stream, length))


def write_case(stream: BinaryIO, request_id: int, payload: bytes) -> None:
    stream.write(f"CASE {request_id} {len(payload)}\n".encode("ascii"))
    stream.write(payload)
    stream.write(b"\n")
    stream.flush()


def read_result(stream: BinaryIO, header_limit: int, output_limit: int) -> ResultFrame:
    fields = _read_line(stream, header_limit).split(b" ")
    if len(fields) != 4 or fields[0] != b"RESULT":
        raise ProtocolError("expected RESULT frame")
    request_id = _uint(fields[1], "RESULT request ID")
    result_code = _uint(fields[2], "RESULT code")
    if result_code > 4:
        raise ProtocolError("RESULT code is outside 0 through 4")
    length = _uint(fields[3], "RESULT output length")
    if length > output_limit:
        raise ProtocolError("RESULT output exceeds the byte limit")
    return ResultFrame(request_id, result_code, _read_exact(stream, length))


def write_result(stream: BinaryIO, request_id: int, result_code: int, payload: bytes) -> None:
    stream.write(f"RESULT {request_id} {result_code} {len(payload)}\n".encode("ascii"))
    stream.write(payload)
    stream.write(b"\n")
    stream.flush()
