"""Read the Oracle lowering reset state from serialized-boundary policy.

While the reset is open, the architecture check allows a version constant to
move past its migration chain; closing the reset records the boundary versions.
"""

import json
from pathlib import Path
import subprocess

POLICY = 'policy/serialized-boundaries.json'
KEYS = frozenset({'design', 'opened', 'obligation'})


def parse(text):
    """Whether the policy text has the reset open; None text (no policy) is closed."""
    reset = json.loads(text).get('reset') if text is not None else None
    if reset is None:
        return False
    if not isinstance(reset, dict) or set(reset) != KEYS or not all(
            isinstance(value, str) and value.strip() for value in reset.values()):
        raise ValueError(f'{POLICY}: reset needs exactly ' + ', '.join(sorted(KEYS)))
    return True


def open_at(root, commit=None):
    """Whether the reset is open in `commit` of the repository at `root`, or in its worktree without one."""
    if commit is None:
        path = Path(root) / POLICY
        return parse(path.read_text(encoding='utf-8') if path.is_file() else None)
    result = subprocess.run(['git', '-C', str(root), 'show', f'{commit}:{POLICY}'], capture_output=True, text=True)
    return parse(result.stdout if result.returncode == 0 else None)
