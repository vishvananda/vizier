#!/usr/bin/env python3
"""Restore an already-authorized parked workset, leaving all executor pins intact."""

import argparse
import json
from pathlib import Path
import sys

from card_agent_workset_retry_recovery import recover


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("job_id")
    parser.add_argument("--authority", required=True)
    parser.add_argument("--lane", required=True)
    parser.add_argument("--generation", required=True, type=int)
    parser.add_argument("--reason", required=True)
    parser.add_argument("--check-only", action="store_true")
    args = parser.parse_args()
    print(json.dumps(recover(args.database, args.job_id, authority=args.authority, lane_id=args.lane,
                             generation=args.generation, reason=args.reason, check_only=args.check_only), indent=2))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        print(f"workset retry recovery stopped: {error}", file=sys.stderr)
        sys.exit(2)
