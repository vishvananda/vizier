#!/usr/bin/env python3
"""Show or record the owner's release of the cards the retired route abandoned.

    card-agent-legacy-release.py --legacy QUEUE.sqlite plan DRK FEM ICE LEG
    card-agent-legacy-release.py --legacy QUEUE.sqlite apply APPROVAL.json

`plan` reads only. `apply` records one event in the legacy database; it deletes
and rewrites nothing. See card_agent_legacy_release.
"""
import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys

import card_agent_legacy_release as release


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--legacy', type=Path, required=True)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('plan').add_argument('sets', nargs='+')
    commands.add_parser('apply').add_argument('approval', type=Path)
    args = parser.parse_args()
    if args.command == 'plan':
        with closing(sqlite3.connect(args.legacy.resolve().as_uri() + '?mode=ro', uri=True)) as db:
            value = release.plan(db, sorted(set(args.sets)))
        print(json.dumps({**value, 'jobs': len(value['jobs']), 'cards': len(value['cards']),
                          'card_names': list(value['cards'].values())}, indent=1))
    else:
        print(json.dumps(release.apply(args.legacy, json.loads(args.approval.read_text())), indent=1))


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError) as error:
        print(f'legacy release refused: {error}', file=sys.stderr)
        raise SystemExit(2)
