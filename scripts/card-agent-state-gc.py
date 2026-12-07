#!/usr/bin/env python3
"""Collect finished worktrees, temp snapshots and old logs from a staging state directory.

Dry-run by default: the plan and the volume report are printed as JSON and
retained at <state>/gc/last-report.dry.json (an applied run's at last-report.json). `--apply` deletes and
compresses.
The exit status is 1 when the volume is short of unallocated space or its
metadata is nearly full, so a timer's failure shows in the journal.
"""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import time

import card_agent_state_gc as gc


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('state_dir', type=Path)
    parser.add_argument('--database', type=Path, help='staging database (default <state>/staging.sqlite)')
    parser.add_argument('--remote-staging', metavar='HOST',
                        help='the --database is on this SSH host: read it there, read-only, and fetch only the '
                        'projection the collector uses (a worker host such as alpha)')
    parser.add_argument('--apply', action='store_true', help='remove and compress; the default only plans')
    parser.add_argument('--min-age-hours', type=float, default=6.0,
                        help='a batch or dispatch must have finished this long ago')
    parser.add_argument('--orphan-age-hours', type=float, default=48.0,
                        help='age for a coordinator worktree that maps to no batch')
    parser.add_argument('--volume-age-hours', type=float, default=48.0)
    parser.add_argument('--tmp-age-hours', type=float, default=24.0)
    parser.add_argument('--compact-age-days', type=float, default=2.0,
                        help='compress logs of dispatches finished this many days ago')
    parser.add_argument('--no-compact', action='store_true')
    parser.add_argument('--volume-worktrees', type=Path, help='also collect merged idle git worktrees here')
    parser.add_argument('--tmp', type=Path, action='append', default=[],
                        help='also collect old unused entries here (repeatable)')
    parser.add_argument('--tmp-from-units', type=Path, metavar='UNIT_DIR',
                        help="also collect the TMPDIR roots the pipeline's vizier-*.service units in UNIT_DIR set")
    parser.add_argument('--runtimes', type=Path, metavar='HOME',
                        help='also collect unpinned old vizier-card-pipeline-runtime-* checkouts in HOME')
    parser.add_argument('--runtime-root', type=Path, action='append', default=[],
                        help='another directory of runtime checkouts, collected with HOME (repeatable)')
    parser.add_argument('--runtime-repo', type=Path, help='repository the runtime checkouts are worktrees of')
    parser.add_argument('--runtime-age-days', type=float, default=3.0)
    parser.add_argument('--runtime-keep-newest', type=int, default=12)
    parser.add_argument('--runtime-reference', type=Path, action='append', default=[],
                        help='another file whose text pins runtimes (beside units and ~/.vizier configs)')
    parser.add_argument('--keep', action='append', default=[], help='entry name never removed outside the state dir')
    parser.add_argument('--min-unallocated-gib', type=float, default=4.0)
    parser.add_argument('--max-metadata-percent', type=float, default=85.0)
    args = parser.parse_args(arguments)
    for value, name in ((args.min_age_hours, 'min age'), (args.orphan_age_hours, 'orphan age'),
                        (args.volume_age_hours, 'volume age'), (args.tmp_age_hours, 'tmp age')):
        if not 1 <= value <= 24 * 365:
            raise ValueError(f'{name} must be from 1 hour through one year')
    if not 0.5 <= args.compact_age_days <= 365:
        raise ValueError('compact age must be from half a day through one year')
    if not 1 <= args.runtime_age_days <= 365 or not 1 <= args.runtime_keep_newest <= 100:
        raise ValueError('runtime age must be 1-365 days and the kept runtimes 1-100')
    if args.runtimes and not args.runtime_repo:
        raise ValueError('--runtimes needs --runtime-repo')
    if args.runtime_root and not args.runtimes:
        raise ValueError('--runtime-root needs --runtimes')
    policy = gc.Policy(now=time.time(), min_age_hours=args.min_age_hours, orphan_age_hours=args.orphan_age_hours,
                       volume_age_hours=args.volume_age_hours, tmp_age_hours=args.tmp_age_hours,
                       compact_age_days=args.compact_age_days, keep=frozenset(args.keep),
                       runtime_age_days=args.runtime_age_days, runtime_keep_newest=args.runtime_keep_newest)
    database = args.database or args.state_dir / 'staging.sqlite'
    if args.remote_staging and not (args.database and args.database.is_absolute()):
        raise ValueError('--remote-staging needs an absolute --database on that host')
    staging = gc.read_remote_staging(args.remote_staging, database) if args.remote_staging else None
    tmp = list(args.tmp)
    if args.tmp_from_units:
        tmp += [root for root in gc.unit_tmpdirs(args.tmp_from_units, exclude=[args.state_dir.resolve()])
                if root.resolve() not in {path.resolve() for path in tmp}]
    runtimes = None
    if args.runtimes:
        files = gc.reference_files(args.runtimes) + list(args.runtime_reference)
        runtimes = {'home': args.runtimes, 'repo': args.runtime_repo, 'references': gc.reference_text(files),
                    'roots': [root for root in args.runtime_root if root.is_dir()]}
    report = gc.collect(args.state_dir, database, policy, apply=args.apply, volume=args.volume_worktrees,
                        tmp=tmp, min_unallocated_gib=args.min_unallocated_gib,
                        max_metadata_percent=args.max_metadata_percent, compact=not args.no_compact,
                        staging=staging, runtimes=runtimes)
    print(json.dumps(report, indent=1, default=str))
    return gc.exit_code(report)


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f'card-agent state gc failed: {error}', file=sys.stderr)
        raise SystemExit(2) from error
