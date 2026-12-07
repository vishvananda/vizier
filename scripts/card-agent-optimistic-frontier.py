#!/usr/bin/env python3
"""Print bounded retained-frontier evidence; never transfer, admit or release ownership."""
import argparse
import json
from pathlib import Path
import card_agent_optimistic_frontier as frontier


def main():
    parser=argparse.ArgumentParser(description=__doc__,epilog=(
        'Inventory only: classifications are non-authorizing. A proposed candidate '
        'has not passed current bundle/tree/grant/base reuse checks. No apply operation exists.'))
    parser.add_argument('--database',type=Path,required=True)
    parser.add_argument('--snapshot',type=Path,required=True)
    parser.add_argument('--sets',nargs='+',required=True)
    parser.add_argument('--max-cards',type=int,default=128)
    args=parser.parse_args()
    print(json.dumps(frontier.plan(args.database,args.snapshot,args.sets,max_cards=args.max_cards),indent=2,sort_keys=True))


if __name__=='__main__':
    main()
