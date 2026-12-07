#!/usr/bin/env python3
"""Run the approved serial campaign/editor loop; worker units survive driver restart."""
import argparse
import json
from pathlib import Path

import card_agent_optimistic_driver as driver


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--config', type=Path, required=True)
    parser.add_argument('--once', action='store_true', help='one deterministic tick, no recurring loop')
    args = parser.parse_args()
    result = driver.run(json.loads(args.config.read_text()), once=args.once)
    if result is not None:
        print(json.dumps(result, sort_keys=True))


if __name__ == '__main__':
    main()
