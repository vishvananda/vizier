"""Reclaim old validator build profiles under the validator's existing slot lock."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import shutil

from card_agent_process import acquire_flock


MARKER = ".card-agent-build-cache.json"
CONTRACT = "card-validator-cache-v1"
MAX_SLOTS = 2
# Cargo.toml's fast profile inherits dev; it contains regenerable check/test
# outputs, unlike release artifacts. All profiles share the same slot fencing.
PROFILES = ("debug", "fast", "verify-checks", "verify-minimal")


@contextmanager
def record_slot_use(slot: Path):
    """Call only while holding slot.lock; mark both use and release time."""
    marker = slot / MARKER
    value = {"contract": CONTRACT, "slot": str(slot.resolve())}
    marker.write_text(json.dumps(value) + "\n", encoding="utf-8")
    try:
        yield
    finally:
        marker.touch()


def reclaim(roots: tuple[Path, ...], device: int, enough_space) -> dict:
    """Bound cleanup to two registered, idle slots; never remove evidence or release builds."""
    result = {"removed": [], "skipped": [], "errors": []}
    examined = 0
    slots = []
    for root in dict.fromkeys(roots):
        if not root.is_absolute() or root.resolve() != root or not root.is_dir():
            continue
        for slot in root.iterdir():
            if re.fullmatch(r"slot-[0-9]{2}", slot.name):
                try:
                    if eligible(slot, device):
                        slots.append(((slot / MARKER).stat().st_mtime, slot))
                except (OSError, ValueError) as error:
                    result["errors"].append({"slot": str(slot), "error": str(error)})
    # Age chooses eviction order, not safety. The validator holds slot.lock
    # throughout its check; a recently released cache is safe under pressure.
    for _, slot in sorted(slots):
        if enough_space() or examined >= MAX_SLOTS:
            return result
        try:
            if not eligible(slot, device):
                continue
            examined += 1
            fd = os.open(slot / "slot.lock", os.O_RDWR | os.O_NOFOLLOW)
            with os.fdopen(fd, "r+") as lock:
                try:
                    acquire_flock(lock, blocking=False)
                except BlockingIOError:
                    result["skipped"].append(str(slot))
                    continue
                # Recheck identity after acquiring the same lock as verification.
                if not eligible(slot, device):
                    continue
                for name in PROFILES:
                    target = slot / "worktree" / "target" / name
                    if enough_space():
                        return result
                    if target.resolve() == target and target.is_dir():
                        shutil.rmtree(target)
                        result["removed"].append(str(target))
        except (OSError, ValueError) as error:
            result["errors"].append({"slot": str(slot), "error": str(error)})
    return result


def eligible(slot: Path, device: int) -> bool:
    if slot.resolve() != slot or not slot.is_dir():
        return False
    marker = slot / MARKER
    if marker.is_symlink() or not marker.is_file():
        return False
    stat = marker.stat()
    if stat.st_dev != device or stat.st_uid != os.getuid():
        return False
    if stat.st_size > 4096:
        return False
    return json.loads(marker.read_text(encoding="utf-8")) == {"contract": CONTRACT, "slot": str(slot)}
