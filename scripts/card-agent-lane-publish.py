#!/usr/bin/env python3
"""Publish one leased lane delivery and atomically finish its queue promotion."""

import argparse
from contextlib import closing
import json
from pathlib import Path

import card_agent_lane_publication as lanes
import card_agent_publish as publisher
import card_agent_store as store
import card_agent_lane_observation as observation


def deliver(database, token, owner, expected_main, repo, ledger):
    with closing(store.connect(database)) as db:
        lease = lanes.require_publisher(db, token, owner, expected_main)
    receipt = publisher.publish(database, lease["build_id"], repo, ledger, expected_main=expected_main,
                                lane_token=token, lane_owner=owner)
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        authority = db.execute("SELECT authority FROM pipeline_lanes WHERE id=?", (lease["lane_id"],)).fetchone()[0]
        parent = db.execute("SELECT current_base FROM canary_runs WHERE id=?", (authority,)).fetchone()
        accepted_parent = observation.publication_parent_base(db, lease, receipt)
        if not parent or parent[0] not in {accepted_parent, receipt["observed_main"]}:
            raise ValueError("parent main differs from the exact retained publication")
        lanes.finish_publication(db, token, owner, expected_main, receipt["observed_main"],
                                 lanes.publication_receipt(db, lease["build_id"]), repo=repo)
        if parent[0] == accepted_parent:
            db.execute("UPDATE canary_runs SET current_base=?,completed_epochs=completed_epochs+1,updated_at=? WHERE id=?",
                       (receipt["observed_main"], store.now(), authority))
    return {"status": "published", "lane_id": lease["lane_id"], "generation": lease["generation"],
            "build_id": lease["build_id"], "delivery_commit": receipt["observed_main"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    for key in ("token", "owner", "expected-main", "lane-id", "authority"):
        parser.add_argument("--" + key)
    parser.add_argument("--generation", type=int)
    parser.add_argument("--prepare", action="store_true", help="observe main and reserve reconciliation before publishing")
    for key in ("repo", "ledger", "report"):
        parser.add_argument("--" + key, required=True, type=Path)
    args = parser.parse_args()
    if args.prepare:
        if not args.lane_id or args.generation is None or not args.authority or any((args.token, args.owner, args.expected_main)):
            parser.error("prepare requires lane-id, generation, authority and no existing lease arguments")
    elif not all((args.token, args.owner, args.expected_main)) or any((args.lane_id, args.generation, args.authority)):
        parser.error("delivery requires token, owner, expected-main and no preparation arguments")
    if args.report.exists():
        raise ValueError("publication report path must be new")
    args.report.parent.mkdir(parents=True, exist_ok=True)
    try:
        result = observation.prepare(args.database, args.lane_id, args.generation, args.authority, args.repo, args.ledger) if args.prepare else None
        if result is None or result["status"] == "leased":
            lease = result["lease"] if result else {"token": args.token, "owner": args.owner, "expected_main": args.expected_main}
            result = deliver(args.database, lease["token"], lease["owner"], lease["expected_main"], args.repo, args.ledger)
    except ValueError as error:
        result = {"status": "blocked", "reason": str(error)}
        # Keep ambiguous intent/receipt state intact. Only this lane pauses;
        # the next trusted publication must still resolve any prior Git intent.
        with closing(store.connect(args.database)) as db, db:
            saved = db.execute("SELECT * FROM pipeline_lanes WHERE id=? AND generation=? AND authority=?",
                (args.lane_id, args.generation, args.authority)).fetchone() if args.prepare else db.execute(
                "SELECT l.* FROM pipeline_lanes l JOIN lane_publications p ON p.lane_id=l.id WHERE p.token=?", (args.token,)).fetchone()
            if saved:
                from card_agent_lanes import pause_lane
                pause_lane(db, saved["id"], saved["generation"], str(error)[:2000], saved["authority"])
    with args.report.open("x") as output:
        json.dump(result, output, indent=2)
    print(json.dumps(result))
    return 0 if result["status"] in {"published", "reconciling", "waiting-publisher"} else 2


if __name__ == "__main__":
    raise SystemExit(main())
