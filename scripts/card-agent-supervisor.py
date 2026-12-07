#!/usr/bin/env python3
"""Inspect a retained repair task. The canary queues and admits supervisor work."""

import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys

from card_agent_supervisor import packet


def main():
    parser = argparse.ArgumentParser(description=__doc__, epilog=
        "Run on the coordinator host with its existing SQLite database. This command is read-only: "
        "it neither launches a model nor grants files. Resume card-agent-canary.py for execution.")
    parser.add_argument("database", type=Path)
    parser.add_argument("epoch_id")
    args = parser.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        task, _ = packet(db, args.epoch_id)
        print(json.dumps(task, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, sqlite3.Error) as error:
        print(f"supervisor inspection failed: {error}", file=sys.stderr)
        sys.exit(2)
