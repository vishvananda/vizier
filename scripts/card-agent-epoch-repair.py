#!/usr/bin/env python3
"""Admit scoped repairs, then attach verified candidates to their original epoch."""

import argparse
import json
from pathlib import Path
import sys

import card_agent_epoch_repair as repair


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    authorize = commands.add_parser("authorize-continuation", help="record one explicit repair/review beyond the automatic budget; never resets history")
    authorize.add_argument("database", type=Path)
    authorize.add_argument("epoch_id")
    authorize.add_argument("--failed-build-id", required=True)
    authorize.add_argument("--review-id", required=True)
    authorize.add_argument("--prior-review-id", action="append", required=True)
    authorize.add_argument("--approved-by", required=True)
    authorize.add_argument("--reason", required=True)
    admit = commands.add_parser("admit", help="admit an owner-reviewed repair manifest on a paused queue")
    admit.add_argument("database", type=Path)
    admit.add_argument("manifest", type=Path)
    admit.add_argument("--owner-approval", type=Path,
                       help="exact manifest digest, owner, compatibility decision and retained supervisor ID")
    amend = commands.add_parser("amend", help="correct a blocked, candidate-free repair scope once without resetting history")
    amend.add_argument("database", type=Path)
    amend.add_argument("manifest", type=Path)
    amend.add_argument("--owner-approval", type=Path, required=True)
    amend.add_argument("--supersedes", required=True, help="exact pending repair manifest SHA-256")
    complete = commands.add_parser("complete", help="poll-safe handoff after independent candidate validation")
    complete.add_argument("database", type=Path)
    complete.add_argument("epoch_id")
    args = parser.parse_args()
    if args.command == "authorize-continuation":
        from card_agent_repair_continuation import authorize
        result = {"status": "authorized", **authorize(
            args.database, args.epoch_id, args.failed_build_id, args.review_id,
            args.prior_review_id, args.approved_by, args.reason,
        )}
    elif args.command == "admit":
        approval = json.loads(args.owner_approval.read_text()) if args.owner_approval else None
        result = repair.admit(args.database, args.manifest, owner_approval=approval)
    elif args.command == "amend":
        from card_agent_repair_amendment import amend
        result = amend(args.database, args.manifest, json.loads(args.owner_approval.read_text()), args.supersedes)
    else:
        result = repair.complete(args.database, args.epoch_id)
    print(json.dumps(result, indent=2))
    return 3 if result["status"] == "waiting" else 2 if result["status"] == "blocked" else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError) as error:
        print(f"epoch repair stopped: {error}", file=sys.stderr)
        sys.exit(2)
