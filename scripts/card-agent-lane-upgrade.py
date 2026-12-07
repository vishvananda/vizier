#!/usr/bin/env python3
"""Upgrade an activated parent's executor, leaving every pause in force.

Stop the parent process and drain its owned executions before applying a
planned upgrade. The actual checkout must be clean at the exact new commit,
descend from the recorded executor, and change only scripts/design. Unused
candidate retries must finish on their pinned executor first. No workers,
resume, baseline changes, model budgets or publication approvals are created.
"""

import argparse
import json
from pathlib import Path

import card_agent_lane_upgrade as upgrade


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    plan = commands.add_parser("plan")
    plan.add_argument("database", type=Path)
    for name in ("authority", "new-commit", "upgrade-id", "approved-by", "reason"):
        plan.add_argument("--" + name, required=True)
    plan.add_argument("--output", type=Path, required=True)
    apply = commands.add_parser("apply")
    apply.add_argument("database", type=Path)
    apply.add_argument("manifest", type=Path)
    args = parser.parse_args()
    if args.command == "plan":
        result = upgrade.plan(args.database, args.authority, args.new_commit, args.upgrade_id, args.approved_by, args.reason)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("x") as stream:
            json.dump(result, stream, indent=2)
            stream.write("\n")
    else:
        result = upgrade.apply(args.database, json.loads(args.manifest.read_text()))
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
