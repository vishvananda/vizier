#!/usr/bin/env python3
"""Approve an exact script-only executor upgrade for a stopped canary.

This records authority; it does not update a checkout, launch work, change
source pins, reset budgets or approve a delivery. Restart the canary normally
with the new --workflow-commit after updating both clean executor checkouts.
"""

import argparse
import json
from pathlib import Path
import sys

from card_agent_workflow_upgrade import approve


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("canary_id")
    parser.add_argument("--new-commit", required=True)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--approved-by", required=True)
    parser.add_argument("--reason", required=True)
    parser.add_argument("--supersedes", help="exact previously approved executor SHA, if replacing an unused approval")
    args = parser.parse_args()
    print(json.dumps(approve(args.database, args.canary_id, args.new_commit, args.repo,
                             args.output, args.approved_by, args.reason, supersedes=args.supersedes), indent=2))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        print(f"workflow upgrade stopped: {error}", file=sys.stderr)
        sys.exit(2)
