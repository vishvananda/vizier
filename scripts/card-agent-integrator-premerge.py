#!/usr/bin/env python3
"""Continue the executor's pre-merge from the integrator's turn.

The executor merges what merges mechanically before the model's first call
and leaves the first real clash open. Once the model has committed that
merge, this command merges the candidates still missing from HEAD under the
same rules (generated files keep the merged side, a set's aggregate evidence
keeps both sides' rows, insertions at one point keep both) and opens the
next real clash, if any. A `git merge --no-ff` by hand gets none of that.
"""

import argparse
import json
from pathlib import Path
import subprocess
import sys

import card_agent_integrator_premerge as premerge


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--request', type=Path, required=True, help="the round's request.json")
    parser.add_argument('--root', type=Path, required=True, help='the batch worktree')
    args = parser.parse_args()
    request = json.loads(args.request.read_text())
    labels = {packet['candidate']['commit']: packet['job']['job_id']
              for packet in request['manifest'].get('packets', []) if 'candidate' in packet and 'job' in packet}
    try:
        report = premerge.premerge(args.root.resolve(), request['candidates'], labels)
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        print(json.dumps({'status': 'failed', 'error': str(error)}, indent=2))
        return 2
    report['status'] = 'conflict' if report['in_progress'] else 'merged'
    print(json.dumps({**report, 'instructions': premerge.describe(report)['instructions']
                      if report['merged'] or report['in_progress'] else 'Every candidate is an ancestor of HEAD.'},
                     indent=2))
    return int(report['in_progress'] is not None)


if __name__ == '__main__':
    sys.exit(main())
