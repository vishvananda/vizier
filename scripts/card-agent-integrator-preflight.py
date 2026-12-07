#!/usr/bin/env python3
"""Check the exact consolidation report and live batch authority without submitting.

Write the final report to a file, pass it with --report, and repair failures
within the same model turn. No command here changes batch status or retry counts.
"""

import argparse
import json
from pathlib import Path
import sys

import card_agent_integrator_preflight as preflight


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    config = parser.add_mutually_exclusive_group(required=True)
    config.add_argument('--config', type=Path, help='coordinator config on the database host')
    config.add_argument('--worker-config', type=Path, help='worker config for remote authority and local builds')
    parser.add_argument('--request', type=Path, required=True)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--report', type=Path, help='required except for --checks plan, lint and narrow')
    parser.add_argument('--checks', choices=('plan', 'report', 'lint', 'narrow', 'full', 'final', 'checkpoint', 'drop',
                                             'target-baseline'), default='report')
    parser.add_argument('--output-parent', type=Path)
    args = parser.parse_args()
    try:
        if args.checks not in ('plan', 'lint', 'narrow') and args.report is None:
            raise ValueError('--report is required except for --checks plan, lint and narrow')
        inputs = (json.loads((args.config or args.worker_config).read_text()), json.loads(args.request.read_text()),
                  args.root.resolve(), json.loads(args.report.read_text()) if args.report else None)
        options = {'remote_authority': args.worker_config is not None}
        evidence = args.output_parent or args.request.parent / 'preflight'
        if args.checks == 'plan':
            result = preflight.plan(*inputs, **options)
        elif args.checks == 'lint':
            # No executor: lint commits nothing, so nothing it ran needs adopting.
            result = preflight.lint(inputs[2], evidence, base=inputs[1].get('target'))
        elif args.checks == 'narrow' and inputs[1].get('preflight_executor'):
            # Through the worker-owned executor, so the normalization narrow commits ran in its own process groups
            # and a later full attempt adopts it (card_agent_preflight_executor.Executor.narrow).
            from card_agent_preflight_executor import call
            result = call(inputs[1]['preflight_executor'], inputs[3], checks='narrow')
        elif args.checks == 'narrow':
            result = preflight.narrow(inputs[2], evidence, request=inputs[1], report=inputs[3],
                                      live=preflight.live_context(inputs[0], inputs[1], **options))
        elif args.checks == 'full' and (refused := preflight.require_narrow_passed(inputs[2], evidence)):
            result = refused
        elif args.checks in ('full', 'final') and inputs[1].get('preflight_executor'):
            from card_agent_preflight_executor import call
            result = call(inputs[1]['preflight_executor'], inputs[3], checks=args.checks)
        elif args.checks in ('full', 'final', 'target-baseline'):
            if args.checks == 'target-baseline':
                from card_agent_integrator_baseline_prepare import run as operation
            else:
                operation = preflight.full if args.checks == 'full' else preflight.final
            result = operation(*inputs, evidence, **options)
        else:
            operation = {'checkpoint': preflight.checkpoint, 'drop': preflight.drop}.get(args.checks, preflight.run)
            result = operation(*inputs, **options)
    except (ValueError, OSError) as error:
        result = {'contract': preflight.CONTRACT, 'status': 'failed', 'submitted': False,
                  'failures': [{'check': 'input', 'message': str(error)}]}
    print(json.dumps(result, indent=2))
    return int(result['status'] not in ('planned', 'passed', 'prepared'))


if __name__ == '__main__':
    sys.exit(main())
