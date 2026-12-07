"""Run-local TOML parse results, bound to the exact generated text."""
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
import multiprocessing
from pathlib import Path
import tomllib


@dataclass(frozen=True)
class PreparedDocument:
    source: str
    payload: bytes | None
    error: str | None = None


def _parse_document(item):
    from .corpus import _parse_toml
    path, source = item
    try:
        value = PreparedDocument(source, _parse_toml.__wrapped__(source))
    except tomllib.TOMLDecodeError as error:
        # Unused generated indexes must not introduce validation failures.
        # The ordinary loader raises this only if it consumes the same text.
        value = PreparedDocument(source, None, str(error))
    return path, value


def prepare_documents(root: Path, outputs: dict[str, str], workers: int) -> dict[Path, PreparedDocument]:
    inputs = [(root / path, text) for path, text in outputs.items() if path.endswith(".conf")]
    with ProcessPoolExecutor(max_workers=workers,
                             mp_context=multiprocessing.get_context("spawn")) as pool:
        return dict(pool.map(_parse_document, inputs, chunksize=4))
