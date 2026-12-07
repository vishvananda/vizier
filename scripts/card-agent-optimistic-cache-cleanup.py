#!/usr/bin/env python3
"""Opt-in idle staging debug-cache recovery; preserves sources and evidence.

Plan is read-only. Apply requires an exact retained plan/current authority/reason
and rechecks both resource ledgers under writer locks. Only one or two proven
released source/target/debug directories can be removed. No age-based release,
glob cleanup, release-profile deletion, or automatic supervisor hook.
"""

import argparse
import json
from pathlib import Path

import card_agent_optimistic_cache_cleanup as cleanup


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    plan = sub.add_parser('plan', help='read-only inventory of checked history-owned caches')
    plan.add_argument('--database', type=Path, required=True)
    plan.add_argument('--legacy', type=Path, required=True)
    plan.add_argument('--max-targets', type=int, default=2, choices=(1, 2))
    apply = sub.add_parser('apply', help='delete only exact checked debug caches; not recoverable except by rebuilding')
    apply.add_argument('plan', type=Path)
    apply.add_argument('--authority', required=True)
    apply.add_argument('--reason', required=True)
    args = parser.parse_args()
    if args.command == 'plan':
        result = cleanup.plan(args.database, args.legacy, max_targets=args.max_targets)
    else:
        result = cleanup.apply(json.loads(args.plan.read_text()), authority=args.authority, reason=args.reason)
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
