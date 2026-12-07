#!/usr/bin/env python3
"""Watch a bounded remote canary and prepare its merge once both editors finish.

This controller never admits jobs, renews model attempts, starts a reviewer or
publishes. It leaves a durable frozen/conflicted batch for local consolidation.
"""

import argparse
import json
from pathlib import Path
import shlex
import subprocess
import time


def selected_batch(snapshot, packets):
    """Ignore only linked scope predecessors and disjoint delivered history."""
    batches = snapshot['batches']
    wanted = set(packets)
    states = {p['id']: p['status'] for p in snapshot['packets']}
    if len({b['id'] for b in batches}) != len(batches):
        raise ValueError('canary has duplicate batches')
    selected = []
    for batch in batches:
        members = batch.get('packets')
        if members is not None and (not isinstance(members, list) or not members
                                   or len(set(members)) != len(members)):
            raise ValueError('canary batch membership is malformed')
        if batch['status'] in {'scope-superseded','target-superseded'}:
            key = 'scope_predecessor' if batch['status'] == 'scope-superseded' else 'target_predecessor'
            successors = [b for b in batches if b.get(key) == batch['id']]
            if (members is None or len(successors) != 1
                    or set(successors[0].get('packets', [])) != set(members)):
                raise ValueError('superseded batch lacks its exact successor membership')
            seen, current = {batch['id']},successors[0]
            while current['status'] in {'scope-superseded','target-superseded'}:
                if current['id'] in seen or len(seen)>5:
                    raise ValueError('superseded batch lineage is cyclic or unbounded')
                seen.add(current['id'])
                edge = 'scope_predecessor' if current['status']=='scope-superseded' else 'target_predecessor'
                children = [b for b in batches if b.get(edge)==current['id']]
                if len(children)!=1 or set(children[0].get('packets',[])) != set(members):
                    raise ValueError('superseded batch lacks its exact successor membership')
                current = children[0]
            continue
        if batch['status'] == 'settled':
            if members is None or any(states.get(p) != 'released' for p in members):
                raise ValueError('settled batch lacks released membership')
            if set(members).isdisjoint(wanted):
                continue
        if members is not None and set(members) != wanted:
            raise ValueError('canary batch membership changed; operator must inspect it')
        selected.append(batch)
    if len(selected) > 1:
        raise ValueError('canary has multiple batches; operator must inspect them')
    return selected[0] if selected else None


def decision(snapshot, packets):
    if snapshot['config']['paused']:
        return 'paused'
    # Retained predecessors are history, not members of the replacement cohort.
    current = {p['id']: p['status'] for p in snapshot['packets'] if p['status'] != 'released'}
    batch = selected_batch(snapshot, packets)
    if batch and batch['status'] == 'settled':
        if current:
            raise ValueError('canary membership changed; unrelated active packets remain')
        return 'settled'
    if set(current) != set(packets):
        raise ValueError('canary membership changed; operator must inspect it')
    if batch:
        return 'prepare' if batch['status'] == 'frozen' else 'prepared'
    if any(s == 'parked' for s in current.values()):
        return 'blocked'
    if all(s == 'candidate' for s in current.values()):
        return 'freeze'
    if any(s not in {'queued', 'running', 'candidate'} for s in current.values()):
        raise ValueError('unexpected canary packet state')
    return 'waiting'


def run(args):
    def invoke(*command):
        remote = shlex.join(['python3', str(args.repo / 'scripts/card-agent-optimistic.py'),
                             '--database', str(args.database), *command])
        value = subprocess.run(['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5',
                                args.ssh, remote], text=True, capture_output=True,
                               timeout=60, check=True)
        return json.loads(value.stdout)

    deadline = time.monotonic() + args.timeout
    previous = None
    while time.monotonic() < deadline:
        snapshot = invoke('status')
        state = decision(snapshot, args.packets)
        if state != previous:
            print(json.dumps({'phase': state, 'packets': snapshot['packets'],
                              'batches': snapshot['batches']}), flush=True)
            previous = state
        if state in {'paused', 'blocked', 'prepared', 'settled'}:
            return 0 if state in {'prepared', 'settled'} else 2
        if state == 'freeze':
            identity = invoke('freeze', *args.packets, '--target', snapshot['config']['base'],
                              '--worktree', str(args.worktree))
            print(json.dumps(invoke('prepare', identity)), flush=True)
            return 0
        if state == 'prepare':
            print(json.dumps(invoke('prepare', selected_batch(snapshot, args.packets)['id'])), flush=True)
            return 0
        time.sleep(min(20, max(0, deadline - time.monotonic())))
    raise TimeoutError('canary watch deadline reached; retained workers and artifacts unchanged')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--ssh', required=True)
    for name in ('repo', 'database', 'worktree'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--timeout', type=int, default=7200)
    parser.add_argument('packets', nargs='+')
    args = parser.parse_args()
    if (not 2 <= len(args.packets) <= 4 or len(set(args.packets)) != len(args.packets)
            or not 1 <= args.timeout <= 10800
            or any(not getattr(args, p).is_absolute() for p in ('repo', 'database', 'worktree'))):
        parser.error('use two to four distinct packets, absolute paths and a timeout up to three hours')
    return run(args)


if __name__ == '__main__':
    raise SystemExit(main())
