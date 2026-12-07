#!/usr/bin/env python3
"""Run reviewed card batches, publish each green delivery, and retain restart history."""

import argparse
import importlib.util
import json
from pathlib import Path
import sqlite3
import subprocess
import sys

from card_agent_process import OperationalFailure
from card_agent_rollout import CONTRACT
from card_agent_paths import ROOT


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--review-id", required=True)
    parser.add_argument("--review-set", action="append", dest="review_sets")
    parser.add_argument("--base-commit", required=True, help="initial exact reviewed main, unchanged on restart")
    parser.add_argument("--workflow-commit", required=True, help="exact clean trusted executor revision")
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--slot-root", required=True, type=Path)
    parser.add_argument("--report", required=True, type=Path, help="new report path for this invocation")
    parser.add_argument("--ledger-dir", required=True, type=Path, help="same durable publisher directory on restart")
    parser.add_argument("--remote", default="origin", help="trusted publisher's configured Git remote")
    parser.add_argument("--batches", type=int, default=24, help="bounded total batches in this retained chain (1–1000)")
    parser.add_argument("--max-cards", type=int, default=12, help="match the coordinator's two-epoch policy")
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--validators", type=int, default=2)
    parser.add_argument("--refresh-workers", type=int, default=1)
    parser.add_argument("--retry-failed-build", help="retry this exact retained pre-review focused-check failure")
    parser.add_argument("--retry-reason", help="required owner diagnosis/repair for --retry-failed-build")
    parser.add_argument("--initial-prefill-plan", type=Path, help="exact already-activated mixed plan; retain the same file on restart")
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location("card_agent_rolling_coordinator", ROOT / "scripts/card_agent_canary.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    report = module.run_canary(
        args.database, args.review_id, args.base_commit, args.state_dir, args.slot_root, args.report,
        repo=ROOT, publication_ref=args.base_commit, workflow_commit=args.workflow_commit,
        target_epochs=args.batches, max_cards=args.max_cards, workers=args.workers,
        validators=args.validators, refresh_workers=args.refresh_workers,
        retry_failed_build=args.retry_failed_build, retry_reason=args.retry_reason,
        initial_prefill_plan=json.loads(args.initial_prefill_plan.read_text()) if args.initial_prefill_plan else None,
        required_review_sets=args.review_sets or module.DEFAULT_REVIEW_SETS,
        rolling_publication={"contract": CONTRACT, "expected_main": args.base_commit,
                             "remote": args.remote, "branch": "refs/heads/main",
                             "ledger_dir": str(args.ledger_dir.resolve())})
    print(json.dumps(report, indent=2))
    return 0 if report["status"] == "ready-for-publication" else 2


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, sqlite3.Error, subprocess.CalledProcessError, OperationalFailure) as error:
        print(f"card rolling publisher stopped: {error}", file=sys.stderr)
        raise SystemExit(2) from error
