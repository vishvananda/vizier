"""Measure the bench boards' rules keys before a packet's gate runs `vizier-magic`'s package tests.

`the_bench_boards_keys_are_what_they_were` compares the key of every bench board with
`fixtures/bench/board-keys.txt`. A packet that bumps the codec or the state hash profile, or extends
what the rules key reads, moves every key and fails that test in `gates`, but a packet never carries
the record: it is a publication-generated path, and the integrator re-records it from narrow's
`bench-board-keys` finding (`bench_board_keys.predict`), where the key change is explained.
The WOE Celebration foundation (corpus-fnd-7e51edd7, 2026-10-20) met the failure after its
profile bump and parked a finished draft as needs_review. `gates` now measures the keys first:
unchanged, the tests run as they are; moved, the measured record stands in while the package
tests run and the base's copy is restored after.
"""

from contextlib import contextmanager
from pathlib import Path
import subprocess

import bench_board_keys as bench
import card_agent_check_status as check_status
from card_agent_process import git
from card_agent_resources import build_environment

FIXTURE = bench.FIXTURE
PACKAGE = "vizier-magic"
NOTE = ("bench board keys: this tree moves {count} bench board key(s) ({boards}). The integrator re-records "
        f"{FIXTURE} at validation from narrow's bench-board-keys finding; say in your summary and commit message "
        "why the key changed (a codec, hash-profile or rules-vocabulary change). This is not a needs_foundation or "
        "needs_review result. The package tests run against the measured keys; the file stays the base's.")
DIRTY = (f"{FIXTURE} is modified in the worktree; a packet never carries it. Restore it with "
         f"`git checkout HEAD -- {FIXTURE}` and run gates again.")


def measure(root: Path, environment: dict) -> dict[str, str]:
    try:
        return bench.measure(root, None, environment=build_environment(environment))
    except subprocess.SubprocessError as error:  # the gate reports a ValueError with its other findings
        raise ValueError(f"bench board keys could not be measured: {error}") from error


@contextmanager
def rerecorded(root: Path, environment: dict, packages: list[str]):
    """Hold the measured keys in the tree while the package tests run, then put the base's back.

    Yields the note the gate prints, or None when the tests do not read the record or nothing moved.
    """
    path = root / FIXTURE
    if PACKAGE not in packages or not path.is_file():
        yield None
        return
    if git(root, "status", "--porcelain", "--", FIXTURE):
        raise ValueError(DIRTY)
    original = path.read_bytes()
    check_status.note_stage("bench board keys: measuring this tree's keys")
    current = measure(root, environment)
    moved = bench.moved(bench.parse(original.decode("utf-8"), FIXTURE), current)
    if not moved:
        yield None
        return
    path.write_text(bench.render(current), encoding="utf-8")
    try:
        yield NOTE.format(count=len(moved), boards=", ".join(moved))
    finally:
        path.write_bytes(original)
