#!/usr/bin/env python3
"""Lease and independently verify card candidates in one fixed-path slot."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from card_agent_heartbeat import LeaseHeartbeat
from card_agent_resources import require_capacity
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT, bounded_run
import card_agent_store as store
from card_agent_paths import ROOT


COORDINATOR = ROOT / "scripts" / "card-agent-coordinator.py"
VERIFIER = ROOT / "scripts" / "card-agent-verify.py"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--worker", required=True)
    parser.add_argument("--slot", required=True, type=Path)
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--once", action="store_true")
    parser.add_argument("--drain", action="store_true")
    parser.add_argument("--poll-seconds", type=int, default=10)
    parser.add_argument("--lane-id")
    parser.add_argument("--lane-generation", type=int)
    arguments = parser.parse_args()
    if (arguments.lane_id is None) != (arguments.lane_generation is None):
        raise ValueError("lane validator requires both identity and generation")
    if re.fullmatch(r"[A-Za-z0-9._-]{1,80}", arguments.worker) is None:
        raise ValueError("invalid validation worker identifier")
    if not 1 <= arguments.poll_seconds <= 30:
        raise ValueError("poll interval must be from 1 through 30 seconds")
    while True:
        require_capacity(ROOT, arguments.state_dir, arguments.slot)
        envelope_path = arguments.state_dir / "validation" / f"{arguments.worker}.json"
        envelope_path.parent.mkdir(parents=True, exist_ok=True)
        claim = subprocess.run(
            [
                sys.executable,
                str(COORDINATOR),
                "claim-validation",
                str(arguments.database),
                "--worker",
                arguments.worker,
                "--output",
                str(envelope_path),
                *(("--lane-id", arguments.lane_id, "--lane-generation", str(arguments.lane_generation))
                  if arguments.lane_id is not None else ()),
            ],
            cwd=ROOT,
        )
        if claim.returncode == 3:
            if arguments.once or arguments.drain:
                return 0
            time.sleep(arguments.poll_seconds)
            continue
        if claim.returncode != 0:
            return claim.returncode
        envelope = json.loads(envelope_path.read_text(encoding="utf-8"))
        job_id = envelope["job"]["job_id"]
        validation_id = envelope.get("validation_id")
        validation_arguments = ["--validation-id", validation_id] if validation_id is not None else []
        job_root = arguments.state_dir / "validation" / job_id
        job_root.mkdir(parents=True, exist_ok=True)
        attempt = Path(tempfile.mkdtemp(prefix="attempt-", dir=job_root))
        job_path = attempt / "job.json"
        candidate_path = attempt / "candidate.json"
        report_path = attempt / "verification.json"
        job_path.write_text(store.pretty_json_ascii(envelope["job"]), encoding="utf-8")
        candidate_path.write_text(store.pretty_json_ascii(envelope["candidate"]), encoding="utf-8")
        try:
            with LeaseHeartbeat(
                arguments.database,
                "validation",
                job_id,
                arguments.worker,
                3600,
                validation_id=validation_id,
            ), (attempt / "executor.log").open("w", encoding="utf-8") as log:
                bounded_run(
                    [
                        sys.executable,
                        str(VERIFIER),
                        "--slot",
                        str(arguments.slot),
                        "--job",
                        str(job_path),
                        "--candidate",
                        str(candidate_path),
                        "--report",
                        str(report_path),
                        *(("--database", str(arguments.database), "--validation-id", validation_id,
                           "--worker", arguments.worker) if validation_id is not None else ()),
                    ],
                    cwd=ROOT,
                    check=True,
                    timeout=7200,
                    stdout=log,
                    stderr=subprocess.STDOUT,
                )
            subprocess.run(
                [
                    sys.executable,
                    str(COORDINATOR),
                    "finish-validation",
                    str(arguments.database),
                    job_id,
                    "--worker",
                    arguments.worker,
                    "--report",
                    str(report_path),
                    *validation_arguments,
                ],
                cwd=ROOT,
                check=True,
            )
        except (OSError, subprocess.CalledProcessError, KeyError, json.JSONDecodeError) as error:
            retained_logs = [
                str(path) for path in (attempt / "executor.log", report_path.with_suffix(".log"))
                if path.is_file()
            ]
            retained_artifacts = sorted([
                *attempt.glob("gate-reports/gate-*/report.json"),
                *attempt.glob("performance-*.json"),
                *attempt.glob("validation-publication.json"),
                *attempt.glob("validation-publication.patch"),
            ])
            subprocess.run(
                [
                    sys.executable,
                    str(COORDINATOR),
                    "fail-validation",
                    str(arguments.database),
                    job_id,
                    "--worker",
                    arguments.worker,
                    "--reason",
                    str(error)[:2000],
                    *validation_arguments,
                    *(argument for path in retained_logs for argument in ("--log", path)),
                    *(argument for path in retained_artifacts for argument in ("--artifact", str(path))),
                ],
                cwd=ROOT,
                check=False,
            )
            if isinstance(error, subprocess.CalledProcessError) and error.returncode == OPERATIONAL_EXIT:
                store.set_leasing_paused(arguments.database, True, "Validator reported an operational failure; inspect retained logs")
                return OPERATIONAL_EXIT
        if arguments.once:
            return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card validation admission paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (OSError, ValueError) as error:
        print(f"card-agent validation worker failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
