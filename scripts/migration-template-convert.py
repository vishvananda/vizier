#!/usr/bin/env python3
"""Convert hand-written set cases of wholly templated cards to generated class cases (design/migration-lane.md).

  scripts/migration-template-convert.py plan (--all | SET...) --output PLAN.json
  scripts/migration-template-convert.py apply PLAN.json

`plan` decides per card and changes nothing. `apply` writes the generated cases of every `convert` card through
the generator's admission, removes the hand cases they replace, and prints one
`scripts/check-card-increment.sh --set-code SET --promote ...` command per set: that gate runs the new cases and
records the support each card earns. Regenerate publication artifacts afterwards, as for any card change.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import shlex
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import card_agent_template_conversion as conversion  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    plan = commands.add_parser("plan")
    plan.add_argument("sets", nargs="*")
    plan.add_argument("--all", action="store_true")
    plan.add_argument("--output", type=Path, required=True)
    apply = commands.add_parser("apply")
    apply.add_argument("plan", type=Path)
    arguments = parser.parse_args()
    if arguments.command == "plan":
        sets = (sorted(path.name for path in (ROOT / "fixtures/card-support").iterdir() if path.is_dir())
                if arguments.all else arguments.sets)
        found = conversion.plan(ROOT, sets)
        # The migration planner converts from this plan and names the commit it was computed at.
        found["base"] = subprocess.check_output(("git", "-C", str(ROOT), "rev-parse", "HEAD"), text=True).strip()
        arguments.output.write_text(json.dumps(found, indent=1, sort_keys=True) + "\n")
        print(json.dumps(found["decisions"], sort_keys=True))
        return 0
    promotions, refused = conversion.apply(ROOT, json.loads(arguments.plan.read_text()))
    for name in refused:
        print(f"admission refused {name}; its hand cases stay", file=sys.stderr)
    for set_code, values in promotions.items():
        command = ["scripts/check-card-increment.sh", "--set-code", set_code]
        for value in values:
            command += ["--promote", value]
        print(shlex.join(command))
    return 0


if __name__ == "__main__":
    sys.exit(main())
