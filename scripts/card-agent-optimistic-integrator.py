#!/usr/bin/env python3
"""Run the staging integrator unit, or answer its model worker.

  run [--once]                  advance batches (the staging host's service loop)
  tick                          advance the active batch by one step (each lane's, with parallel_lanes)
  status                        read-only summary
  next                          read-only: the model worker's next request
  preflight-context < TASK_JSON  read-only authority for a worker's local checks
  submit BATCH --round N --commit SHA < REPORT_JSON
  checkpoint BATCH --round N --commit SHA < CHECKPOINT_JSON
  baseline-publish < REVIEWED_BASELINE_JSON
  unblock BATCH --reason TEXT   resume a batch the repair supervisor fixed
"""

import argparse
import json
from pathlib import Path
import sys

import card_agent_optimistic_integrator as integrator


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--config', type=Path, required=True)
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('run').add_argument('--once', action='store_true')
    for name in ('tick', 'status', 'next', 'preflight-context', 'preflight-producer-register', 'preflight-upload',
                 'resource-acquire', 'resource-release', 'resource-check', 'baseline-publish'):
        sub.add_parser(name)
    for name in ('submit', 'checkpoint'):
        submit = sub.add_parser(name)
        submit.add_argument('batch')
        submit.add_argument('--round', type=int, required=True)
        submit.add_argument('--commit', required=True)
    unblock = sub.add_parser('unblock')
    unblock.add_argument('batch')
    unblock.add_argument('--reason', required=True)
    arguments = parser.parse_args()
    config = json.loads(arguments.config.read_text())
    if arguments.command == 'run':
        result = integrator.run(config, once=arguments.once)
    elif arguments.command == 'tick':
        result = integrator.tick(config)
    elif arguments.command == 'status':
        result = integrator.status(config)
    elif arguments.command == 'next':
        result = integrator.next_request(config)
    elif arguments.command == 'preflight-context':
        from card_agent_integrator_preflight import context
        result = context(config, json.load(sys.stdin))
    elif arguments.command == 'preflight-producer-register':
        from card_agent_preflight_producers import register
        result = register(config, json.load(sys.stdin))
    elif arguments.command == 'preflight-upload':
        from card_agent_preflight_adoption import upload
        result = upload(config, sys.stdin.buffer)
    elif arguments.command.startswith('resource-'):
        import card_agent_integrator_resources as resources
        function = {'resource-acquire': resources.acquire, 'resource-release': resources.release,
                    'resource-check': resources.require_parent}[arguments.command]
        result = function(config, json.load(sys.stdin))
    elif arguments.command == 'submit':
        result = integrator.submit(config, arguments.batch, arguments.round, arguments.commit, json.load(sys.stdin))
    elif arguments.command == 'checkpoint':
        from card_agent_integrator_checkpoint import retain
        result = retain(config, arguments.batch, arguments.round, arguments.commit, json.load(sys.stdin))
    elif arguments.command == 'baseline-publish':
        from card_agent_integrator_baseline_publish import accept
        result = accept(config, json.load(sys.stdin))
    else:
        result = integrator.unblock(config, arguments.batch, arguments.reason)
    print(json.dumps(result, indent=2, sort_keys=True, default=str))


if __name__ == '__main__':
    main()
