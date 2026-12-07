#!/usr/bin/env python3
"""Inspect disjoint worksets and run bounded read-only intake reviews.

scan is read-only. review/collect/admit require a migrated coordinator database and
either its active canary authority or a paused, quiescent queue. They do not
publish code. admit transfers the checked assignment's claims and queues its
editor; the existing executor still owns leasing and independent validation.
"""

import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3

import card_agent_store as store
import card_agent_worksets as worksets


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--base", required=True, help="exact existing green source base")
    parser.add_argument("--authority", help="active coordinator owner; never passed to a model")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("scan", help="show eligible sources and exact blockers without changing state")
    batch = commands.add_parser("batch", help="prepare up to four independent worksets in one read-only review")
    batch.add_argument("source_id", nargs="+")
    batch.add_argument("--replan-reason", help="One paused correction of unadmitted pre-routing-policy proposals")
    for name in ("review", "reopen", "redeliver", "collect", "recheck", "admit"):
        command = commands.add_parser(name)
        command.add_argument("source_id")
        if name == "admit":
            command.add_argument("--receipts", type=Path, required=True)
        if name == "reopen":
            command.add_argument("--reason", required=True,
                                 help="One explicit second review after a recorded intake-policy/evidence change")
        if name == "redeliver":
            command.add_argument("--reason", required=True,
                                 help="One replacement delivery for a lease cancelled before executor start")
        if name == "recheck":
            command.add_argument("--reason", required=True,
                                 help="Recheck a retained approval after a tooling fix; requires a stopped queue")
    args = parser.parse_args()
    if args.command == "scan":
        with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
            db.row_factory = sqlite3.Row
            result = worksets.scan(db, args.base)
    elif args.command == "batch":
        from card_agent_workset_batch import enqueue
        result = enqueue(args.database, args.source_id, args.base, Path(__file__).resolve().parents[1],
                         owner=args.authority, replan_reason=args.replan_reason)
    elif args.command in {"review", "reopen"}:
        result = worksets.enqueue(args.database, args.source_id, args.base, owner=args.authority,
                                  reopen_reason=args.reason if args.command == "reopen" else None)
    elif args.command == "redeliver":
        from card_agent_workset_delivery import redeliver
        result = redeliver(args.database, args.source_id, args.base, owner=args.authority, reason=args.reason)
    elif args.command == "collect":
        result = worksets.collect(args.database, args.source_id, Path(__file__).resolve().parents[1], owner=args.authority)
    elif args.command == "recheck":
        if args.authority:
            parser.error("recheck is only available at a stopped, paused handoff")
        from card_agent_workset_recheck import recheck
        result = recheck(args.database, args.source_id, Path(__file__).resolve().parents[1], reason=args.reason)
    else:
        from card_agent_workset_admission import admit
        result = admit(args.database, args.source_id, Path(__file__).resolve().parents[1], args.receipts, owner=args.authority)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
