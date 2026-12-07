#!/usr/bin/env python3
"""Capture and attach exact-target performance evidence; never accept a review."""
import argparse
import json
from pathlib import Path

import card_agent_epoch_performance as flow
from card_agent_epoch_performance_capture import capture


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("database", "repo", "classification"):
        parser.add_argument("--" + key, required=True, type=Path)
    for key in ("epoch", "review", "authority", "lane-id"):
        parser.add_argument("--" + key, required=True)
    parser.add_argument("--generation", required=True, type=int)
    commands = parser.add_subparsers(dest="operation", required=True)
    producer = commands.add_parser("capture-and-authorize")
    producer.add_argument("--output", required=True, type=Path)
    producer.add_argument("--slot", required=True, type=Path)
    producer.add_argument("--workflow", required=True)
    attach = commands.add_parser("authorize")
    attach.add_argument("--capture-digest", required=True)
    args = parser.parse_args()
    classification = json.loads(args.classification.read_text())
    scope = {key: getattr(args, key) for key in ("authority", "lane_id", "generation")}
    checksum = args.capture_digest if args.operation == "authorize" else capture(args.database, args.epoch,
        args.review, args.repo, args.output, classification, workflow=args.workflow, slot=args.slot, **scope)["capture_digest"]
    result = flow.authorize(args.database, args.epoch, args.review, args.repo, classification, checksum, **scope)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
