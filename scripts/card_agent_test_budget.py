"""Carry the owner-approved timing policy into retained pre-policy candidates.

Only disposable validators and integration builders call this. Card editors
cannot change budgets. Retain the policy commit in the reviewed delivery so
later source baselines use the ordinary gate without an overlay.
"""

import json
from pathlib import Path
import subprocess
from card_agent_paths import ROOT

POLICY_COMMIT = "30eaf39aec9df6acd924c616b57aee9dbdc083c2"


def apply(root: Path) -> dict:
    def git(*args, **kwargs):
        return subprocess.run(("git", *args), cwd=root, capture_output=True, check=True, **kwargs)

    record = {"policy_commit": POLICY_COMMIT, "rust_limit_seconds": 10, "rust_target_seconds": 2}
    if not (root / "scripts/verify.py").exists():
        return {**record, "status": "not-applicable"}
    if git("status", "--porcelain").stdout:
        raise ValueError("test-budget migration requires a clean disposable tree")
    if (root / "scripts/validation_limits.py").is_file():
        # The current gate carries its watchdog policy in the source tree.
        return {"status": "current-policy"}
    patch = subprocess.run(
        ("git", "diff", f"{POLICY_COMMIT}^", POLICY_COMMIT, "--binary"),
        cwd=ROOT, check=True, capture_output=True,
    ).stdout
    reverse = subprocess.run(("git", "apply", "--reverse", "--check"),
                             cwd=root, input=patch, capture_output=True)
    if reverse.returncode == 0:
        return {**record, "status": "already-applied"}
    # git apply checks all hunks before changing any file; unfamiliar policy
    # edits fail instead of being overwritten or weakening other checks.
    git("apply", "--index", input=patch)
    git("-c", "user.name=Vizier Card Integrator", "-c", "user.email=card-agent@vizier.invalid",
        "commit", "-m", "Apply approved ten-second Rust test ceiling",
        "-m", f"Policy source: {POLICY_COMMIT}. Owner approved 2026-09-08.")
    return {**record, "status": "applied", "commit": git("rev-parse", "HEAD").stdout.decode().strip()}


if __name__ == "__main__":
    print(json.dumps(apply(Path.cwd()), sort_keys=True))
