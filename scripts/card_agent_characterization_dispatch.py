"""Dispatch authority-bound codec proofs without changing issued v1 evidence."""
from __future__ import annotations

import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3

import card_agent_characterization as legacy

BASELINE = legacy.BASELINE
CODEC_CONTRACT = "card-characterization-codec-transition-refresh-v1"


def refresh(root, output, *, authority=None, **arguments):
    if authority is None:
        return legacy.refresh(root, output, **arguments)
    import card_agent_codec_transition as codec
    return codec.refresh(root, output, authority=authority, **arguments)


def require_refresh(root, record, *, authority=None):
    if record and record.get("contract") == CODEC_CONTRACT:
        import card_agent_codec_transition as codec
        return codec.require_refresh(root, record, authority=authority)
    if record and record.get("contract") not in {legacy.REFRESH_CONTRACT, legacy.REBASELINE_CONTRACT}:
        raise ValueError("unknown characterization refresh contract")
    return legacy.require_refresh(root, record)


def retained_artifacts(output):
    return legacy.retained_artifacts(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--base-commit", required=True)
    parser.add_argument("--source-commit")
    parser.add_argument("--database", type=Path)
    parser.add_argument("--candidate-id", action="append", default=[])
    parser.add_argument("--epoch-id")
    args = parser.parse_args()
    authority = None
    if args.database is not None or args.candidate_id or args.epoch_id:
        if args.database is None or not args.candidate_id:
            parser.error("host authority requires --database and --candidate-id")
        import card_agent_characterization_authority as host
        base = legacy.git(args.root, "rev-parse", args.base_commit + "^{commit}")
        source = legacy.git(args.root, "rev-parse", (args.source_commit or "HEAD") + "^{commit}")
        with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
            db.row_factory = sqlite3.Row
            db.execute("BEGIN")
            authority = host.resolve_many(db, args.candidate_id, args.root, base, source,
                                          epoch_id=args.epoch_id)
    print(json.dumps(refresh(args.root, args.output, base_commit=args.base_commit,
                             source_commit=args.source_commit, authority=authority), sort_keys=True))


if __name__ == "__main__":
    main()
