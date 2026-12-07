#!/usr/bin/env python3
"""Publish an accepted delivery to main from a trusted credential-bearing host."""

import argparse
import json
from pathlib import Path

import card_agent_publish as publisher


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("publish", "verify-receipt"))
    parser.add_argument("database", type=Path)
    parser.add_argument("build_id")
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--ledger-dir", required=True, type=Path)
    parser.add_argument("--expected-main", required=True)
    parser.add_argument("--remote", default="origin")
    parser.add_argument("--branch", default=publisher.BRANCH)
    args = parser.parse_args()
    operation = publisher.publish if args.command == "publish" else publisher.verify_receipt
    result = operation(args.database, args.build_id, args.repo, args.ledger_dir,
                       expected_main=args.expected_main, remote=args.remote, branch=args.branch)
    print(json.dumps(result, indent=2))
    return 0 if result is not None else 2


if __name__ == "__main__":
    raise SystemExit(main())
