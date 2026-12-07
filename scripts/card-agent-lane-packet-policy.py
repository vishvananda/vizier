#!/usr/bin/env python3
"""Activate a bounded source-approved policy or run one non-model packet tick."""

import argparse
import json
from pathlib import Path

import card_agent_lane_packet_policy as policy


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("activate", "tick", "enable-terminal"):
        command = commands.add_parser(name)
        command.add_argument("database", type=Path)
        command.add_argument("--authority", required=True)
        command.add_argument("--lane-id", required=True)
        command.add_argument("--generation", required=True, type=int)
        command.add_argument("--report", required=True, type=Path)
        if name == "activate":
            for option in ("repo", "snapshot", "approval"):
                command.add_argument("--" + option, required=True, type=Path)
        if name == "enable-terminal":
            command.add_argument("--approved-by", required=True)
            command.add_argument("--reason", required=True)
    args = parser.parse_args()
    status = 0
    try:
        scope = {"lane_id": args.lane_id, "generation": args.generation, "authority": args.authority}
        if args.command == "activate":
            result = policy.activate(args.database, args.repo, args.snapshot, **scope,
                                     approval=json.loads(args.approval.read_text()))
        elif args.command == "enable-terminal":
            from card_agent_lane_terminal_cohort import enable
            result = enable(args.database, **scope, approved_by=args.approved_by, reason=args.reason)
        else:
            result = policy.tick(args.database, **scope)
    except Exception as error:
        # The child reports failures with a nonzero exit, never as a held pool.
        result = {"status": "failed", "reason": type(error).__name__, "error": str(error)}
        status = 1
    result = {"lane_id": args.lane_id, "generation": args.generation, **result}
    args.report.parent.mkdir(parents=True, exist_ok=True)
    with args.report.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    print(json.dumps(result))
    return status


if __name__ == "__main__":
    raise SystemExit(main())
