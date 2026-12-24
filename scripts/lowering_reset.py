"""Whether the Oracle lowering reset is open (design/oracle-lowering-reset.md#reset-rules).

The `reset` entry of policy/serialized-boundaries.json opens it, and reset close removes it. While it is open:

- a packet does not move a serialized version: the integrator moves each changed boundary's versions once per
  batch, and no move needs a migration record (card_agent_serialized_admission);
- a version constant may move past its migration chain in the architecture check
  (check-card-scale-architecture), since reset close records one entry per boundary;
- a retained characterization case may move its command trace as well as its event chain: the integrator
  re-records both, and the case's own checks decide whether behavior is right (card_agent_gate_characterization,
  card_agent_integrator_characterization).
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
