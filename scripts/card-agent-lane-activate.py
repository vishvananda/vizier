#!/usr/bin/env python3
"""Authorize a prepared parent's exact workflow upgrade, without starting work.

plan reads the paused queue and writes a snapshot-bound manifest. activate
holds the canary lock and applies it atomically. Run this script from the clean
new executor checkout: there is deliberately no --repo override. Retained
lane-local pauses remain in force. This is not approval to accept or publish a
delivery; changed main still requires the normal exact-tree review and CAS.
"""

import argparse
import json
from pathlib import Path

import card_agent_lane_activation as activation


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    plan = commands.add_parser("plan", help="prepare an explicit executor activation manifest")
    plan.add_argument("database", type=Path)
    plan.add_argument("--authority", required=True)
    plan.add_argument("--new-commit", required=True)
    plan.add_argument("--approved-by", required=True)
    plan.add_argument("--reason", required=True)
    plan.add_argument("--output", type=Path, required=True)
    apply = commands.add_parser("activate", help="apply the exact manifest; no worker launch")
    apply.add_argument("database", type=Path)
    apply.add_argument("manifest", type=Path)
    args = parser.parse_args()
    if args.command == "plan":
        result = activation.plan(args.database, args.authority, args.new_commit, args.approved_by, args.reason)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("x") as stream:
            json.dump(result, stream, indent=2)
            stream.write("\n")
    else:
        result = activation.activate(args.database, json.loads(args.manifest.read_text()))
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
