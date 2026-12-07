#!/usr/bin/env python3
"""Record stop-after-current-generation without pausing repairs or publication."""

import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3

import card_agent_lane_drain as drain


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command',choices=('request','status'))
    parser.add_argument('database',type=Path)
    parser.add_argument('--authority',required=True)
    parser.add_argument('--lane-id',required=True)
    parser.add_argument('--generation',type=int)
    parser.add_argument('--reason')
    args=parser.parse_args()
    if args.command=='request':
        if args.generation is None or args.reason is None:
            parser.error('request requires --generation and --reason')
        result=drain.request(args.database,args.lane_id,args.generation,args.authority,args.reason)
    else:
        with closing(sqlite3.connect(args.database.resolve().as_uri()+'?mode=ro',uri=True)) as db:
            result=drain.boundary(db,args.lane_id,args.authority)
    print(json.dumps(result,indent=2))


if __name__=='__main__':
    main()
