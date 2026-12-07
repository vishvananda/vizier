"""Prepare card artifacts with product work selected from actual changed inputs.

Preparation grants no validation credit. The final gate independently selects
its obligations from the normalized committed source and current target.

After generation the bench boards' recorded rules keys are refreshed when the
grown supported pack alone moved them (`bench_board_keys`); the report carries
that record, and the normalization receipt carries the report to review.

Given the batch's packet-union inventory (`--promotions`), it first writes the
promotions the union's validation would write (`card_agent_packet_union.promote`),
so generation reads the promoted records and normalization commits both.
"""

import argparse
import json
from pathlib import Path
import time

import card_agent_validation_scope as scope
from card_agent_process import bounded_run
from card_agent_resources import verification_environment
from validation_limits import CHECK_TIMEOUT_SECONDS


CONTRACT = 'card-publication-preparation-v1'
PUBLICATION = ('scripts/update-publication-artifacts.sh',)


def plan(root, base):
    root = Path(root).resolve()
    target = scope.git(root, 'rev-parse', '--verify', base + '^{commit}',
                       text=False, strip=False).decode().strip()
    source = scope.git(root, 'rev-parse', '--verify', 'HEAD^{commit}',
                       text=False, strip=False).decode().strip()
    if not scope.supported(root):
        return {'mode': 'full', 'target': target, 'source': source, 'matching_tooling': False,
                'reason': 'Candidate preparation/selection tooling differs; retain full publication preparation.',
                'commands': [list(PUBLICATION)], 'validation_credit': False}
    selection = scope.describe(root, target, working=True)
    return {'mode': selection['mode'], 'target': target, 'source': source, 'matching_tooling': True,
            'selection': selection, 'commands': [list(PUBLICATION)], 'validation_credit': False,
            'after_generation': 'Recompute changed inputs; the gate selection follows the generated tree.'}


def prepare(root, base, report, promotions=None):
    root, report = Path(root).resolve(), Path(report).absolute()
    if report.resolve() != report or report.is_relative_to(root):
        raise ValueError('publication preparation evidence must be outside the source without symlinks')
    if report.exists():
        raise ValueError('publication preparation needs a new evidence path')
    initial = plan(root, base)
    report.parent.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    value = {'contract': CONTRACT, 'status': 'preparing', 'initial': initial,
             'commands': [], 'validation_credit': False}
    with report.open('x') as output:
        output.write(json.dumps(value, indent=2) + '\n')
    environment = verification_environment()

    def run(command):
        print('Publication preparation: ' + ' '.join(command), flush=True)
        bounded_run(command, cwd=root, env=environment, check=True, timeout=CHECK_TIMEOUT_SECONDS)
        value['commands'].append(list(command))

    try:
        if promotions is not None:
            import card_agent_packet_union as union
            print('Publication preparation: promoting the batch\'s proven cards', flush=True)
            value['promotions'] = union.promote(root, union.read_jobs(*promotions)['jobs'], environment=environment)
        run(tuple(initial['commands'][0]))
        import bench_board_keys
        if (root / bench_board_keys.FIXTURE).is_file():  # a tree from before the record kept its constant
            value['bench_board_keys'] = bench_board_keys.refresh(root, initial['target'], environment=environment)
            print(bench_board_keys.summary(value['bench_board_keys']), flush=True)
        final = plan(root, initial['target'])
        if initial['matching_tooling'] and not final['matching_tooling']:
            raise ValueError('publication preparation tooling changed during generation; restore it before retrying')
        if final['source'] != initial['source']:
            raise ValueError('publication preparation source commit moved during generation')
        value.update(status='prepared', final=final)
    except BaseException as error:
        value.update(status='interrupted' if isinstance(error, (KeyboardInterrupt, SystemExit)) else 'failed',
                     error=str(error))
        raise
    finally:
        value['elapsed_seconds'] = time.monotonic() - started
        report.write_text(json.dumps(value, indent=2) + '\n')
    return value


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--base', required=True)
    parser.add_argument('--report', type=Path)
    parser.add_argument('--plan', action='store_true')
    parser.add_argument('--promotions', type=Path, help="the batch's retained packet-union inventory")
    parser.add_argument('--promotions-sha256')
    args = parser.parse_args(arguments)
    if not args.plan and args.report is None:
        parser.error('--report is required for preparation')
    if (args.promotions is None) != (args.promotions_sha256 is None):
        parser.error('--promotions and --promotions-sha256 go together')
    promotions = (args.promotions, args.promotions_sha256) if args.promotions else None
    value = plan(Path.cwd(), args.base) if args.plan else prepare(Path.cwd(), args.base, args.report, promotions)
    print(json.dumps(value, indent=2))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
