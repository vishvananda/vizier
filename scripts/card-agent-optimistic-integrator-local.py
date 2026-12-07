#!/usr/bin/env python3
"""Run the staging integrator and reviewer models on this host.

  once   handle the unit's next request, then exit
  run    keep polling (a launchd or systemd user service)
  recover --record PATH [--apply] [--reason TEXT]
         inspect or release retained local ownership

The config names the SSH host, the remote executor checkout, the unit's
config, the staging repository and database, a local state directory and the
integrator backend, model and effort.

A stop (SIGTERM from the unit, or SIGINT) ends the current turn: its owned
process groups are stopped, their final census is written to the round's
turn-resource.json as phase `retained`, and the worker exits without another
attempt or reservation. `recover` releases such a record from the record's
exact executor pin. A `running` record whose wrapper was killed before it
could write that census is released from that pin or any descendant of it,
after a fresh census of its journaled groups and of the whole host; that path
needs --apply with --reason, which the release proof records.
"""

import argparse
import json
from pathlib import Path

import card_agent_optimistic_integrator_worker as worker
from card_agent_process import stop_signals


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('command', choices=('once', 'run', 'recover'))
    parser.add_argument('--config', type=Path, required=True)
    parser.add_argument('--record', type=Path)
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--reason', help='why a killed running wrapper is released; recorded in the proof')
    arguments = parser.parse_args()
    config = worker.configuration(json.loads(arguments.config.read_text()))
    if arguments.command != 'recover' and (arguments.record or arguments.apply or arguments.reason):
        parser.error('--record, --apply and --reason belong to recover')
    if arguments.command == 'run':
        result = worker.run(config)
    elif arguments.command == 'once':
        with worker.worker_lock(config), stop_signals():
            result = worker.once(config)
    else:
        if not arguments.record:
            parser.error('recover requires --record')
        with worker.worker_lock(config):
            from card_agent_integrator_recovery import recover
            result = recover(config, arguments.record, apply=arguments.apply, reason=arguments.reason)
    print(json.dumps(result, indent=2, sort_keys=True, default=str))


if __name__ == '__main__':
    main()
