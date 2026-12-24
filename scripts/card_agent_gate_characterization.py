"""Classify the characterization drift a packet's Rust change causes before its gate runs the hash shards.

`vizier-compliance`'s `specialized_paths_preserve_production_hashes_*` tests compare 24 retained
cases with `policy/card-scale-behavior.json` as the packet's base recorded it. A packet that
legitimately moves an event chain fails them in `gates`, although the integrator re-records event
chains at validation (`card_agent_integrator_characterization`, under the owner decision of
2026-09-11) and refuses only a moved command trace. Ascendant Evincar's reviewer met that failure
on 2026-09-23 and returned needs_foundation on a working packet. `gates` now recomputes the
baseline first: unchanged, the shards run as they are; event chains alone moved, the recomputed
file stands in while the package tests run and the base's copy is restored after; a moved command
trace or case identity fails the gate naming its cases. While the Oracle lowering reset is open
(lowering_reset), a moved command trace is treated as a moved event chain: the integrator re-records
both, and the case's own checks decide the behavior.
"""

from contextlib import contextmanager
from pathlib import Path
import subprocess

import card_agent_characterization as characterization
import card_agent_check_status as check_status
from card_agent_process import bounded_run, git
from card_agent_resources import build_environment
import lowering_reset

BASELINE = characterization.BASELINE
# scripts/update-card-scale-behavior.sh's command: the coverage test rewrites the baseline under this variable.
RECOMPUTE = ("cargo", "test", "--locked", "-p", "vizier-compliance", "--all-features", "--lib",
             "characterization_tests::specialized_path_baseline_covers_runtime_debt", "--", "--exact")
NOTE = ("characterization: {count} retained event chain(s) move ({cases}); every command trace and identity "
        "is unchanged, so the integrator re-records them at validation. This is not a needs_foundation or "
        "needs_review result. The package tests run against the recomputed baseline; the file stays the base's.")
RESET_NOTE = ("characterization: {count} retained case(s) move ({cases}) while the Oracle lowering reset is open. "
              "The integrator re-records their command traces and event chains, and each case's own checks decide "
              "its behavior. This is not a needs_foundation or needs_review result. The package tests run against "
              "the recomputed baseline; the file stays the base's.")
DIRTY = (f"{BASELINE} is modified in the worktree; a packet never carries it. Restore it with "
         f"`git checkout HEAD -- {BASELINE}` and run gates again.")


def recompute(root: Path, environment: dict) -> bytes:
    """Rewrite the baseline from this tree and return it; the caller restores the base's copy."""
    command = (*RECOMPUTE[:3], "--manifest-path", str(root / "Cargo.toml"), *RECOMPUTE[3:])
    result = bounded_run(command, cwd=root, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         env={**build_environment(environment), "VIZIER_UPDATE_CARD_SCALE_BEHAVIOR": "1"})
    if result.returncode:
        raise ValueError("characterization: a retained case no longer runs on this tree:\n" + result.stdout[-3000:])
    return (root / BASELINE).read_bytes()


def moved(original: bytes, recomputed: bytes, reset: bool = False) -> list[str]:
    """The cases whose event chain alone moved. A moved identity is refused here, and so is a moved command trace
    unless the lowering reset is open, when its case is returned with the moved chains."""
    before = characterization.baseline_value(original)
    after = characterization.baseline_value(recomputed)
    if before["schema"] != after["schema"] or before["hash_domains"] != after["hash_domains"]:
        raise ValueError("characterization: the recomputed baseline changed its schema or hash domains")
    commands, chains = [], []
    for old, new in zip(before["cases"], after["cases"], strict=True):
        if any(old[key] != new[key] for key in characterization.IDENTITY):
            raise ValueError("characterization: a retained case identity moved; the baseline's cases are fixed: "
                             + old["case"])
        if old["command_trace_hash"] != new["command_trace_hash"]:
            commands.append(old["case"])
        elif old["event_chain_hash"] != new["event_chain_hash"]:
            chains.append(old["case"])
    if reset:
        return commands + chains
    if commands:
        raise ValueError("characterization: command traces moved for " + ", ".join(commands) + "; that is a "
                         "behavior change in an existing card. Repair it: the integrator re-records event "
                         "chains, never command traces.")
    return chains


@contextmanager
def rerecorded(root: Path, environment: dict):
    """Hold the recomputed baseline in the tree while the package tests run, then put the base's back.

    Yields the note the gate prints, or None when nothing moved.
    """
    path = root / BASELINE
    if not path.is_file():
        yield None
        return
    if git(root, "status", "--porcelain", "--", BASELINE):
        raise ValueError(DIRTY)
    original = path.read_bytes()
    check_status.note_stage("characterization: recomputing the retained baseline on this tree")
    try:
        reset = lowering_reset.open_at(root)
        cases = moved(original, recompute(root, environment), reset)
    except BaseException:
        path.write_bytes(original)
        raise
    if not cases:
        path.write_bytes(original)
        yield None
        return
    try:
        yield (RESET_NOTE if reset else NOTE).format(count=len(cases), cases=", ".join(cases))
    finally:
        path.write_bytes(original)
