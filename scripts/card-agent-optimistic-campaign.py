#!/usr/bin/env python3
"""Audit an optimistic campaign's ledger against a full replay of its history; read-only."""

import argparse
import json
from pathlib import Path

import card_agent_optimistic_campaign as campaign


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, epilog=(
        'Ticks read the ledger and never replay. The audit replays every retained event with the '
        'checks made on append and exits 1 unless the ledger a tick would read matches.'))
    parser.add_argument('--database', type=Path, required=True, help='staging coordinator the campaign is bound to')
    parser.add_argument('--legacy', type=Path, required=True, help='legacy coordinator holding the campaign events')
    commands = parser.add_subparsers(dest='command', required=True)
    audit = commands.add_parser('audit', help='compare the ledger with a full validated replay')
    audit.add_argument('prefix', metavar='PREFIX', help='campaign owner prefix')
    args = parser.parse_args(argv)
    result = campaign.audit(args.database, args.legacy, args.prefix)
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result['status'] == 'match' else 1


if __name__ == '__main__':
    raise SystemExit(main())
