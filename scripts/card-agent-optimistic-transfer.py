#!/usr/bin/env python3
"""Prepare/apply an explicit investigation handoff; preserve original claims and spend."""
import argparse
import json
from pathlib import Path
import card_agent_optimistic_transfer as transfer
from card_agent_optimistic_reassessment_transport import MIGRATION as migration


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__,epilog=(
        'Disposition JSON: plan_digest, decision="handoff-investigation", authority (exact queue owner, null only for unowned queue), approved_by, reason, '
        'max_editor_attempts (1–3 NEW attempts per packet; old spend/attempts never reset). '
        'Route-required output is not an applicable manifest. No candidates or foundation authority are imported.'))
    commands=parser.add_subparsers(dest='command',required=True)
    prepare=commands.add_parser('prepare')
    prepare.add_argument('--plan',type=Path,required=True)
    prepare.add_argument('--disposition',type=Path,required=True)
    apply=commands.add_parser('apply')
    apply.add_argument('--database',type=Path,required=True)
    apply.add_argument('--manifest',type=Path,required=True)
    proposed=commands.add_parser('migration-plan', help='Read-only cross-executor revalidation of an authenticated decision')
    for key in ('legacy','database','disposition'):
        proposed.add_argument('--'+key,type=Path,required=True)
    proposed.add_argument('--owner',required=True)
    proposed.add_argument('--attempt',required=True)
    approved=commands.add_parser('migration-prepare', help='Bind explicit approval to an exact migration plan; no database writes')
    approved.add_argument('--plan',type=Path,required=True)
    approved.add_argument('--approval',type=Path,required=True)
    args=parser.parse_args(argv)
    if args.command=='migration-plan':
        result=migration.plan(args.legacy,args.database,args.owner,args.attempt,json.loads(args.disposition.read_text()))
    elif args.command=='migration-prepare':
        result=migration.prepare(json.loads(args.plan.read_text()),json.loads(args.approval.read_text()))
    elif args.command=='prepare':
        result=transfer.prepare(json.loads(args.plan.read_text()),json.loads(args.disposition.read_text()))
    else:
        result=transfer.apply(args.database,json.loads(args.manifest.read_text()))
    print(json.dumps(result,indent=2,sort_keys=True))


if __name__=='__main__':
    main()
