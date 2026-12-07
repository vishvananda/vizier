#!/usr/bin/env python3
"""Run prepared lane cohorts under one existing parent; no automatic migration.

Use status to inspect the queue. run requires retained lane membership and the
same running parent authority. Publication is opt-in; without --publish a
cohort stops at its accepted, reviewed ready-to-publish boundary.
"""

import argparse
from contextlib import closing
import importlib
import json
import os
from pathlib import Path
import time

import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_lane_runner import Parent
from card_agent_pool import process_pool
from card_agent_lane_failure import FailurePause


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("status", "run"))
    parser.add_argument("database", type=Path)
    parser.add_argument("--authority", required=True)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--state-dir", type=Path)
    parser.add_argument("--slot-root", type=Path)
    parser.add_argument("--ledger", type=Path)
    parser.add_argument("--publish", action="store_true")
    parser.add_argument("--poll-seconds", type=float, default=2)
    args = parser.parse_args()
    for name in ("database", "repo", "state_dir", "slot_root", "ledger"):
        path = getattr(args, name)
        if path is not None:
            setattr(args, name, path.resolve())
    if args.command == "status":
        with closing(store.connect(args.database)) as db:
            print(json.dumps(lanes.list_lanes(db, args.authority), indent=2))
        return 0
    if not all((args.state_dir, args.slot_root, args.ledger)) or not 0.1 <= args.poll_seconds <= 30:
        parser.error("run requires state-dir, slot-root, ledger and a 0.1–30 second poll")
    canary = importlib.import_module("card_agent_canary")
    with canary.canary_lock(args.database):
        failure = FailurePause(args.database, args.authority)
        previous = os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY")
        runner = None
        pool_stopped = False
        claims_closed = False
        stage = "startup"
        try:
            try:
                with closing(store.connect(args.database)) as db:
                    parent = lanes._parent(db, args.authority)
                    config = json.loads(parent["config_json"])
                canary.require_execution_checkout(args.repo, parent["initial_base"],
                    allow_external=False, workflow_commit=config["workflow_commit"])
                os.environ["VIZIER_CARD_QUEUE_AUTHORITY"] = args.authority
                stage = "pool-start"
                with process_pool(args.repo) as start:
                    try:
                        stage = "parent-start"
                        runner = Parent(args.database, args.authority, args.repo, args.state_dir, args.slot_root,
                                        args.ledger, start, publish=args.publish)
                        stage = "run"
                        while True:
                            result = runner.tick()
                            if result["status"] in {"target-complete", "cohort-budget-exhausted"}:
                                print(json.dumps(result))
                                break
                            time.sleep(args.poll_seconds)
                    except BaseException as error:
                        failure.capture(error, stage)  # Fence Mac listeners before child cleanup.
                    finally:
                        if runner is not None:
                            try:
                                runner.close_claims()
                                claims_closed = True
                            except BaseException as error:
                                failure.capture(error, "close-claims")
                        stage = "pool-stop"
                pool_stopped = True
            except BaseException as error:
                failure.capture(error, stage)
            if pool_stopped and claims_closed and runner is not None:
                try:
                    runner.release_stopped()
                except BaseException as error:
                    failure.capture(error, "release-stopped")
            failure.raise_if_failed()
        finally:
            if previous is None:
                os.environ.pop("VIZIER_CARD_QUEUE_AUTHORITY", None)
            else:
                os.environ["VIZIER_CARD_QUEUE_AUTHORITY"] = previous
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
