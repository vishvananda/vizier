#!/usr/bin/env python3
"""git diff --check for the untracked files an editor's candidate will add.

The validator's candidate audit runs git diff --check on the committed
candidate, where new files are ordinary additions. An editor's worktree has
not committed them, and git diff --check HEAD never reads untracked files.
Run from the worktree root; exits 1 and prints each problem when any exists.
"""

from __future__ import annotations

from pathlib import Path
import subprocess
import sys


def problems(root: Path) -> list[str]:
    listed = subprocess.run(("git", "ls-files", "--others", "--exclude-standard", "-z"), cwd=root,
                            check=True, text=True, stdout=subprocess.PIPE).stdout
    found = []
    for name in filter(None, listed.split("\0")):
        result = subprocess.run(("git", "diff", "--no-index", "--check", "--", "/dev/null", name), cwd=root,
                                text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        # --no-index reports any difference as 1; whitespace errors add 2.
        if result.returncode & 2 or result.returncode not in (0, 1, 3):
            found.append(result.stdout.strip() or f"{name}: git diff exited {result.returncode}")
    return found


def main() -> int:
    found = problems(Path.cwd())
    for problem in found:
        print(problem)
    if found:
        print(f"whitespace errors in {len(found)} new file(s); fix them before returning")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
