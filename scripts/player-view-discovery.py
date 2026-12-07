#!/usr/bin/env python3
"""Run discovery, ingest counterexamples, freeze batches and replay their pins."""
import argparse
import json
from pathlib import Path
import sys

import card_agent_discovery_intake as intake
import card_agent_discovery_run as run


def published_fixes(staging):
    """Fix packets staging published, each with the main commit its batch published (`batch-settled`), and those
    an operator landed on main outside staging, each with its landed commit (`packet-released-landed`)."""
    import sqlite3
    from contextlib import closing
    from card_agent_optimistic_release import LANDED_EVENT
    with closing(sqlite3.connect(Path(staging).resolve().as_uri() + '?mode=ro', uri=True)) as db:
        rows = db.execute("SELECT payload FROM history WHERE kind='batch-settled' "
                          "AND payload LIKE '%' || ? || '%'", (intake.FIX_PREFIX,)).fetchall()
        landed = db.execute("SELECT payload FROM history WHERE kind=? AND payload LIKE '%' || ? || '%'",
                            (LANDED_EVENT, intake.FIX_PREFIX)).fetchall()
    published = {}
    for (payload,) in rows:
        value = json.loads(payload)
        for packet in value.get('packets') or []:
            if isinstance(packet, str) and packet.startswith(intake.FIX_PREFIX) and intake.SHA.fullmatch(value.get('next_base', '')):
                published[packet] = value['next_base']
    for (payload,) in landed:
        value = json.loads(payload)
        packet, commit = value.get('job_id'), (value.get('landed') or {}).get('commit')
        if (isinstance(packet, str) and packet.startswith(intake.FIX_PREFIX) and isinstance(commit, str)
                and intake.SHA.fullmatch(commit)):
            published.setdefault(packet, commit)
    return published


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    build = commands.add_parser('build')
    build.add_argument('--root', type=Path, required=True)
    sweep = commands.add_parser('run')
    for key in ('root', 'runner', 'pack', 'output', 'intake'):
        sweep.add_argument('--' + key, type=Path, required=True)
    sweep.add_argument('--seed', type=int, default=1)
    sweep.add_argument('--games', type=int, default=8)
    sweep.add_argument('--steps', type=int, default=200)
    sweep.add_argument('--game-ms', type=int, default=2000)
    sweep.add_argument('--profile', choices=('rich', 'normal'), default='rich')
    sweep.add_argument('--focus', action='append', default=[])
    ingest = commands.add_parser('ingest')
    ingest.add_argument('--intake', type=Path, required=True)
    ingest.add_argument('--run', type=Path, required=True)
    batch = commands.add_parser('batch')
    for key in ('intake', 'output'):
        batch.add_argument('--' + key, type=Path, required=True)
    batch.add_argument('--base', required=True)
    batch.add_argument('--batch-id', required=True)
    batch.add_argument('--max-fixes', type=int, default=4)
    release = commands.add_parser('release')
    release.add_argument('--intake', type=Path, required=True)
    release.add_argument('--batch-id', required=True)
    replay = commands.add_parser('replay-batch')
    for key in ('root', 'runner', 'pack', 'manifest', 'output'):
        replay.add_argument('--' + key, type=Path, required=True)
    replay.add_argument('--resolve-intake', type=Path)
    plan = commands.add_parser('resolution-plan', help='fix batches whose packet published, with class samples')
    plan.add_argument('--intake', type=Path, required=True)
    plan.add_argument('--staging', type=Path, required=True)
    settle = commands.add_parser('settle', help='record a published fix\'s replay (JSON on standard input)')
    settle.add_argument('--intake', type=Path, required=True)
    waiting = commands.add_parser('awaiting', help='fix batches that wait for a sweep to settle them')
    waiting.add_argument('--intake', type=Path, required=True)
    by_sweep = commands.add_parser('settle-sweep', help='settle waiting fix batches from one sweep (JSON on standard input)')
    by_sweep.add_argument('--intake', type=Path, required=True)
    args = parser.parse_args()
    if args.command == 'build':
        value = run.build(args.root)
    elif args.command == 'run':
        value = run.run(args.root, args.runner, args.pack, args.output, seed=args.seed,
                        games=args.games, steps=args.steps, game_ms=args.game_ms,
                        profile=args.profile, focus=args.focus)
        value['intake'] = intake.ingest(args.intake, args.output)
        if value['intake']['status'] == 'failure':
            value['status'] = 'failure'
    elif args.command == 'ingest':
        value = intake.ingest(args.intake, args.run)
    elif args.command == 'batch':
        value = intake.reserve(args.intake, args.base, args.batch_id, args.max_fixes)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        encoded = json.dumps(value, sort_keys=True, indent=2) + '\n'
        if args.output.exists() and args.output.read_text() != encoded:
            raise ValueError('frozen output already exists with different pins')
        args.output.write_text(encoded)
    elif args.command == 'release':
        value = intake.release(args.intake, args.batch_id)
    elif args.command == 'resolution-plan':
        value = {'plan': intake.resolution_plan(args.intake, published_fixes(args.staging))}
    elif args.command == 'settle':
        request = json.loads(sys.stdin.read())
        value = intake.settle(args.intake, request['batch_id'], request['source_commit'], request['results'],
                              request.get('samples') or [])
    elif args.command == 'awaiting':
        value = {'awaiting': intake.awaiting(args.intake)}
    elif args.command == 'settle-sweep':
        request = json.loads(sys.stdin.read())
        value = {'settled': intake.settle_sweep(args.intake, request['source_commit'], request['games'],
                                                request.get('seen') or [], request.get('batches') or [])}
    else:
        value = run.replay_batch(args.root, args.runner, args.pack, json.loads(args.manifest.read_text()),
                                 args.output, resolve_intake=args.resolve_intake)
    print(json.dumps(value, indent=2))
    return int(value.get('status') in ('failure', 'unresolved'))


if __name__ == '__main__':
    sys.exit(main())
