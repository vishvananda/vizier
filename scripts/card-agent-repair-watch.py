#!/usr/bin/env python3
"""Run a persistent local Astra/low pipeline repair supervisor.

The private config names ssh, database, service, worktree and context paths.
Optional optimistic: {database, worktree, executor_commit, owner, manage_ready}
pins staging on the same SSH host. manage_ready defaults false (failures only).
Optional fleet: {worktree, executor_commit} reserves the supervisor's model/Astra
slot on that SSH host's legacy database. Enable after both admission paths use
the shared ledger. Configuration reloads between turns, never during one.
Run under launchd/systemd with restart-on-exit. Pause stops NEW turns; an active
turn finishes. Inbox and transcripts remain in the private state directory.
"""

import argparse
from contextlib import closing
import json
from pathlib import Path
import signal

import card_agent_repair_watch as watch
import card_agent_repair_watch_store as store


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--state', type=Path, required=True)
    commands = parser.add_subparsers(dest='command', required=True)
    run = commands.add_parser('run', help='Poll failures and resume the persistent thread')
    run.add_argument('--config', type=Path, required=True)
    run.add_argument('--once', action='store_true')
    for name in ('status', 'pause', 'resume', 'rotate-thread'):
        commands.add_parser(name)
    wake = commands.add_parser('wake', help='Wake unresolved work after an operator change; retain attempts')
    wake.add_argument('--reason', required=True)
    wake.add_argument('--grant-one-turn', action='store_true', help='Authorize one more parked-incident turn without resetting attempts')
    args = parser.parse_args()
    args.state = args.state.resolve()
    if args.command == 'run':
        def stop(*_):
            raise KeyboardInterrupt('repair supervisor stopped')
        signal.signal(signal.SIGTERM, stop)
        watch.serve(json.loads(args.config.read_text()), args.state, args.once, args.config.resolve())
        return
    with closing(store.connect(args.state/'repair.sqlite')) as db, db:
        if args.command in {'pause', 'resume'}:
            store.set_setting(db, 'enabled', args.command == 'resume')
        if args.command == 'rotate-thread':
            store.set_setting(db, 'rotate_requested', True)
        if args.command == 'wake':
            import time
            notices = store.setting(db, 'operator_notices', [])
            notices.append({'at': time.time(), 'reason': args.reason,
                            'grant_one_turn': args.grant_one_turn})
            store.set_setting(db, 'operator_notices', notices)
            db.execute("UPDATE incidents SET next_try=0 WHERE status IN ('pending','verifying')")
            if args.grant_one_turn:
                store.grant_turn(db, args.reason)
        print(json.dumps(store.status(db), indent=2))


if __name__ == '__main__':
    main()
