#!/usr/bin/env python3
"""Retire an absent legacy global incident while the supervisor is paused."""

import argparse
from contextlib import closing
import json
from pathlib import Path

import card_agent_repair_watch_store as store
from card_agent_repair_incident_retirement import retire


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--state', type=Path, required=True)
    parser.add_argument('--incident', required=True)
    parser.add_argument('--reason', required=True)
    args = parser.parse_args()
    with closing(store.connect(args.state / 'repair.sqlite')) as db, db:
        db.execute('BEGIN IMMEDIATE')
        print(json.dumps(retire(db, args.incident, args.reason), indent=2))


if __name__ == '__main__':
    main()
