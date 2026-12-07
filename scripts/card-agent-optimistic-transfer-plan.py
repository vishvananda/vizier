#!/usr/bin/env python3
"""Print a checked retained-frontier transfer PLAN; no apply or candidate acceptance."""
import argparse
import json
from pathlib import Path
import card_agent_optimistic_transfer_plan as transfer


def main():
    parser=argparse.ArgumentParser(description=__doc__,epilog=(
        'Approval JSON: inventory_digest, oracle_ids, source_jobs, max_cards, '
        'max_source_jobs, owner, approved_by, reason. Missing historical settlement '
        'requires a new checked disposition; planning approval does not grant it.'))
    for key in ('legacy','database','snapshot','approval'):
        parser.add_argument('--'+key,type=Path,required=True)
    parser.add_argument('--sets',nargs='+',required=True)
    parser.add_argument('--inventory-limit',type=int,default=128)
    args=parser.parse_args()
    print(json.dumps(transfer.plan(args.legacy,args.database,args.snapshot,args.sets,
        json.loads(args.approval.read_text()),inventory_limit=args.inventory_limit),indent=2,sort_keys=True))


if __name__=='__main__':
    main()
