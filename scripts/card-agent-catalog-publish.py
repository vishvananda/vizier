#!/usr/bin/env python3
"""Prepare/accept/publish an exact catalog through retained review and gate proof."""

import argparse
import json
from pathlib import Path
import subprocess

import card_agent_catalog_publication as catalog
import card_agent_catalog_proof as proof
import card_agent_test_inventory as inventory


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    prepare = sub.add_parser("prepare")
    prepare.add_argument("--target", required=True)
    prepare.add_argument("--sets", required=True, nargs="+")
    prepare.add_argument("--snapshot", required=True, type=Path)
    prepare.add_argument("--predecessor-build", required=True)
    prepare.add_argument("--authority", required=True)
    prepare.add_argument("--approved-by", required=True)
    prepare.add_argument("--reason", required=True)
    prepare.add_argument("--directory", required=True, type=Path)
    prepare.add_argument("--characterization", type=Path,
                         help="checked native catalog-identity proof for the exact baseline refresh")
    accept = sub.add_parser("accept", help="require the existing full verify.sh --report result")
    accept.add_argument("--gate", required=True, type=Path)
    accept.add_argument("--bundle", required=True, type=Path)
    accept.add_argument("--directory", required=True, type=Path)
    publish = sub.add_parser("publish")
    publish.add_argument("--ledger", required=True, type=Path)
    publish.add_argument("--remote", default="origin")
    settle = sub.add_parser("settle", help="retire a stale terminal/unstarted catalog without renewing its review")
    settle.add_argument("--ledger", required=True, type=Path)
    settle.add_argument("--authority", required=True)
    settle.add_argument("--reason", required=True)
    for command in (prepare, accept, publish, settle):
        command.add_argument("--database", required=True, type=Path)
        if command is not prepare:
            command.add_argument("--catalog-id", required=True)
    expected = sub.add_parser("inventory", help="check the exact prerequisite, then extend predecessor expected tests")
    expected.add_argument("--predecessor", required=True)
    for command in (prepare, expected):
        command.add_argument("--prerequisite", type=Path, help="explicit blob-bound rules-text prerequisite approval")
    for command in (prepare, accept, publish, settle, expected):
        command.add_argument("--repo", required=True, type=Path)
    args = parser.parse_args(arguments)
    args.repo = args.repo.resolve()
    if args.command == "inventory":
        previous = json.loads(proof.blob(args.repo, args.predecessor, inventory.POLICY))
        current = json.loads((args.repo / inventory.POLICY).read_text())
        before = proof.tree(args.repo, args.predecessor)
        after = proof.tree(args.repo, "HEAD")
        extra = json.loads(args.prerequisite.read_text()) if args.prerequisite else None
        tests, _ = proof.prerequisite.check(extra, args.predecessor, before, after)
        specs = ([proof.METADATA_TEST] if before.get(proof.ADAPTER) != after.get(proof.ADAPTER) else []) + tests
        present = [spec for spec in specs if proof.parse(spec).selection_name in current.get("selected_tests", [])]
        if current != proof.expected_inventory(previous, present):
            raise ValueError("catalog inventory must start from its accepted predecessor")
        catalog.evidence.check_exact_rust_tests(args.repo, specs, catalog.resources.verification_environment())
        result = {"added": [], "previous_sha256": current["selected_tests_sha256"],
                  "expected_sha256": current["selected_tests_sha256"]}
        for start in range(0, len(specs), 8):
            chunk = inventory.extend_tests(args.repo, specs[start:start + 8])
            result["added"] += chunk["added"]
            result["expected_sha256"] = chunk["expected_sha256"]
        result["added"].sort()
    elif args.command == "prepare":
        result = catalog.prepare(args.database, args.repo, args.target, args.sets, args.snapshot,
            args.predecessor_build, args.authority, args.directory, approved_by=args.approved_by, reason=args.reason,
            prerequisite=json.loads(args.prerequisite.read_text()) if args.prerequisite else None,
            characterization=json.loads(args.characterization.read_text()) if args.characterization else None)
    elif args.command == "accept":
        result = catalog.accept(args.database, args.catalog_id, args.repo, args.gate, args.bundle, args.directory)
    elif args.command == "settle":
        result = catalog.settle(args.database, args.catalog_id, args.repo, args.ledger, authority=args.authority, reason=args.reason)
    else:
        result = catalog.publish(args.database, args.catalog_id, args.repo, args.ledger, remote=args.remote)
    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
