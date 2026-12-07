#!/usr/bin/env python3
"""Explicit host editor dispatch only; never admits, retries or publishes.

Run tick on the configured host from an explicitly configured scheduler. No service is
installed here. Worker sessions outlive their launching controller process, but
NOT a systemd KillMode=control-group stop. Linux production may use
--launch-mode systemd-user for independent retained worker units. Never infer
worker quiescence from controller/service exit. Unknown launches remain blocked
for checked recovery and no TTL frees their resources.

Registration and process journals preserve evidence, but unknown-launch status
is NOT authority to park a packet or release its fleet token. Use the separate
checked dispatch-recovery command; packet status alone never completes an
unknown launch, and direct-launch crash evidence may remain insufficient.
"""
import argparse
import json
from pathlib import Path
import card_agent_optimistic_dispatch as dispatch


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--database', type=Path, required=True)
    commands = parser.add_subparsers(dest='command', required=True)
    tick = commands.add_parser('tick')
    tick.add_argument('--state-dir', type=Path, required=True)
    tick.add_argument('--max-workers', type=int, default=4)
    tick.add_argument('--launch-mode', choices=['direct','systemd-user'], default='direct')
    commands.add_parser('status')
    commands.add_parser('worker').add_argument('token')
    args = parser.parse_args()
    if args.command == 'tick':
        result = dispatch.tick(args.database, args.state_dir, args.max_workers, launch_mode=args.launch_mode)
    elif args.command == 'worker':
        result = dispatch.worker(args.database, args.token)
    else:
        result = dispatch.status(args.database)
    print(json.dumps(result))


if __name__ == '__main__':
    main()
