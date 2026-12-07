#!/usr/bin/env python3
"""Plan/apply approved peer catalog sources after a settled retirement cohort."""

import argparse
import json
from pathlib import Path

from card_agent_lane_admission import SETTLED as admission


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    plan = sub.add_parser("plan")
    plan.add_argument("--repo", type=Path, required=True)
    plan.add_argument("--snapshot", type=Path, required=True)
    plan.add_argument("--lane-id", required=True)
    plan.add_argument("--generation", type=int, required=True)
    plan.add_argument("--authority", required=True)
    plan.add_argument("--catalog-id", required=True)
    plan.add_argument("--donor-lane", required=True)
    plan.add_argument("--approval", type=Path, required=True,
                      help="Exact sets, max_cards, approved_by and reason JSON")
    apply = sub.add_parser("apply")
    apply.add_argument("--manifest", type=Path, required=True)
    for command in (plan, apply):
        command.add_argument("database", type=Path)
    args = parser.parse_args(argv)
    if args.command == "plan":
        result = admission.plan(args.database, args.repo, args.snapshot, lane_id=args.lane_id,
            generation=args.generation, authority=args.authority, catalog_id=args.catalog_id,
            donor_lane=args.donor_lane, approval=json.loads(args.approval.read_text()))
    else:
        result = admission.apply(args.database, json.loads(args.manifest.read_text()))
    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from error
