#!/usr/bin/env python3
"""Plan, reserve or admit one exact test-only integration maintenance cycle."""

import argparse
import json
from pathlib import Path

import card_agent_integration_maintenance as maintenance
import card_agent_publish as publisher
import card_agent_review as review


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("plan", "enqueue", "admit"))
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--authority", required=True)
    parser.add_argument("--lane-id", required=True)
    parser.add_argument("--generation", type=int, required=True)
    parser.add_argument("--epoch-id")
    parser.add_argument("--patch-commit")
    parser.add_argument("--test", action="append", default=[])
    parser.add_argument("--job", type=Path)
    parser.add_argument("--job-id")
    parser.add_argument("--directory", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    scope = {"authority": args.authority, "lane_id": args.lane_id, "generation": args.generation}
    if args.operation == "plan":
        if not args.epoch_id or not args.patch_commit or not args.test:
            parser.error("plan requires --epoch-id, --patch-commit and --test")
        value = maintenance.plan(args.database, args.epoch_id, args.repo, scope, args.patch_commit, sorted(args.test))
    elif args.operation == "enqueue":
        if not args.job or not args.directory:
            parser.error("enqueue requires --job and --directory")
        value = maintenance.enqueue(args.database, json.loads(args.job.read_text()), args.repo, args.directory, scope)
    else:
        if not args.job_id or not args.directory:
            parser.error("admit requires --job-id and --directory")
        value = maintenance.admit(args.database, args.job_id, args.repo, args.directory, scope)
    if args.output:
        publisher.retain(args.output, review.canonical_bytes(value))
    print(json.dumps(value, indent=2))


if __name__ == "__main__":
    main()
