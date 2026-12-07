#!/usr/bin/env python3
"""Prepare or apply an owner-reviewed retirement; never accept an old candidate."""

import argparse
import json
from pathlib import Path

import card_agent_baseline as baseline


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    prepare = commands.add_parser("prepare")
    prepare.add_argument("database", type=Path)
    prepare.add_argument("--epoch-id", required=True)
    prepare.add_argument("--candidate-id", required=True)
    prepare.add_argument("--target-commit", required=True)
    prepare.add_argument("--gate-report", required=True, type=Path)
    prepare.add_argument("--repo", required=True, type=Path)
    prepare.add_argument("--output", required=True, type=Path)
    apply = commands.add_parser("apply")
    apply.add_argument("database", type=Path)
    apply.add_argument("review", type=Path)
    apply.add_argument("--repo", required=True, type=Path)
    args = parser.parse_args()
    if args.command == "prepare":
        result = baseline.prepare(args.database, args.epoch_id, args.candidate_id,
                                  args.target_commit, args.gate_report, args.repo)
        with args.output.open("x") as output:
            json.dump(result, output, indent=2)
            output.write("\n")
    else:
        result = baseline.apply(args.database, args.review, args.repo)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
