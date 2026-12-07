#!/usr/bin/env python3
"""Recover assigned worker usage without changing job outcomes or old receipts.

export reads a queue and retained attempt directories on the execution host.
import records sanitized receipts in the authoritative queue; source logs stay
on their original host. Missing threads remain unknown. Re-import is idempotent.
"""
from contextlib import closing
import argparse
import json
from pathlib import Path
import sqlite3

import card_agent_store as store
from card_agent_usage import collect, TOKENS


def export(database, roots, sessions=None):
    receipts = []
    with closing(sqlite3.connect(database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        for attempt, job in db.execute("SELECT id,job_id FROM attempts ORDER BY id"):
            for root in roots:
                parent = root.resolve() / attempt
                if not parent.resolve().is_relative_to(root.resolve()):
                    raise ValueError("attempt path leaves the assigned root")
                usage = None
                for directory in (parent / "review", parent / "jobs" / job, parent):
                    if directory.is_dir():
                        usage = collect(directory, sessions)
                    if usage:
                        break
                if usage:
                    receipts.append({"attempt_id": attempt, "job_id": job, "usage": usage})
                    break
    return {"contract": "card-agent-usage-import-v1", "captured_at": store.now(), "receipts": receipts}


def ingest(database, path):
    envelope = json.loads(path.read_text())
    if envelope.get("contract") != "card-agent-usage-import-v1":
        raise ValueError("invalid usage import")
    updated = 0
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        artifact = store.register_artifact(db, path, "application/json")
        for entry in envelope["receipts"]:
            row = db.execute("SELECT job_id,state_json FROM attempts WHERE id=?", (entry["attempt_id"],)).fetchone()
            if row is None or row["job_id"] != entry["job_id"]:
                raise ValueError("usage does not name the retained attempt")
            usage = entry["usage"]
            if usage.get("contract") != "card-agent-usage-v1":
                raise ValueError("invalid usage receipt")
            state = json.loads(row["state_json"])
            old = state.get("usage")
            if old == usage:
                continue
            if old and (old["thread_id"] != usage["thread_id"] or any(
                    usage[key] < old[key] for key in TOKENS)):
                raise ValueError("usage import cannot replace or decrease a thread")
            duplicate = db.execute(
                "SELECT id FROM attempts WHERE id!=? AND json_extract(state_json,'$.usage.thread_id')=?",
                (entry["attempt_id"], usage["thread_id"])).fetchone()
            if duplicate:
                raise ValueError("thread already accounted to another attempt")
            state["usage"] = usage
            if len(usage["models"]) == 1:
                for key in ("model", "reasoning_effort"):
                    if not state.get(key):
                        state[key] = usage["models"][0][key]
            db.execute("UPDATE attempts SET state_json=? WHERE id=?",
                       (store.canonical_json(state), entry["attempt_id"]))
            store.record_event(db, "attempt", entry["attempt_id"], "usage-recovered", {"artifact": artifact})
            updated += 1
    return {"updated_attempts": updated, "receipt_count": len(envelope["receipts"])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    capture = sub.add_parser("export", help="Read usage for exact assigned thread IDs; no queue writes")
    capture.add_argument("database", type=Path)
    capture.add_argument("--attempt-root", type=Path, action="append", required=True)
    capture.add_argument("--sessions", type=Path)
    capture.add_argument("--output", type=Path, required=True)
    load = sub.add_parser("import", help="Retain sanitized receipts; preserve job state, timing and old evidence")
    load.add_argument("database", type=Path)
    load.add_argument("receipts", type=Path)
    args = parser.parse_args()
    if args.command == "export":
        result = export(args.database, args.attempt_root, args.sessions)
        with args.output.open("x") as output:
            json.dump(result, output, indent=2)
        print(json.dumps({"recovered_attempts": len(result["receipts"])}))
    else:
        print(json.dumps(ingest(args.database, args.receipts)))


if __name__ == "__main__":
    main()
