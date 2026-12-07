#!/usr/bin/env python3
"""Recover a completed checkpoint after its owning wrapper was interrupted."""

import argparse
import json
from pathlib import Path
import sys

from card_agent_completed_checkpoint_recovery import recover


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--executor', type=Path, required=True, help='original clean owning runtime')
    parser.add_argument('--config', type=Path, required=True)
    parser.add_argument('--record', type=Path, required=True)
    parser.add_argument('--attempt', type=Path, required=True)
    parser.add_argument('--reason', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    sys.path.insert(0, str(args.executor.resolve() / 'scripts'))
    import card_agent_integrator_lease as lease
    import card_agent_integrator_recovery as recovery
    import card_agent_optimistic_integrator_worker as worker
    import card_agent_integrator_session as sessions
    import card_agent_integrator_checkpoint as checkpoint
    from workflow_test_lane import binding
    pinned = lease, recovery, worker, sessions, checkpoint, binding
    config = worker.configuration(json.loads(args.config.read_text()))
    print(json.dumps(recover(config, args.record, args.attempt, pinned, args.reason, args.apply), indent=2))


if __name__ == '__main__':
    main()
