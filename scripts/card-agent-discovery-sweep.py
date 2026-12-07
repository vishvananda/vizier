#!/usr/bin/env python3
"""Run one deterministic PlayerView discovery sweep (alpha timer; design/discovery-fix-lane.md)."""

import argparse
import json
import sys

import card_agent_discovery_sweep as sweep


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--state', required=True, help='alpha-local sweep state: worktree, cargo target, runs, seeds')
    parser.add_argument('--repo', required=True, help='alpha repository to fetch origin/main into and add the worktree from')
    parser.add_argument('--ssh', default='ralph', help='staging host')
    parser.add_argument('--ralph-runtime', required=True, help="ralph's pinned runtime checkout (ingest runs from it)")
    parser.add_argument('--ralph-state', required=True, help="ralph's staging state directory (staging.sqlite)")
    parser.add_argument('--ralph-root', required=True, help="ralph's discovery root: intake/ and runs/ live under it")
    parser.add_argument('--remote', default='origin', help="git remote whose main carries the base (alpha units: staging-host)")
    parser.add_argument('--games', type=int, default=32)
    parser.add_argument('--game-ms', type=int, default=2000)
    parser.add_argument('--steps', type=int, default=200)
    parser.add_argument('--profile', choices=('rich', 'normal'), default='rich')
    args = parser.parse_args()
    row = sweep.sweep(args.state, args.repo, ssh=args.ssh, ralph_runtime=args.ralph_runtime,
                      ralph_state=args.ralph_state, ralph_root=args.ralph_root, games=args.games,
                      game_ms=args.game_ms, steps=args.steps, profile=args.profile, remote=args.remote)
    print(json.dumps(row, indent=2))
    return 0 if row['ingest'] == 'ingested' else 1


if __name__ == '__main__':
    sys.exit(main())
