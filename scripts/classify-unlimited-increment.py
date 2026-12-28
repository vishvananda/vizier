#!/usr/bin/env python3
"""Detect changed paths that require the systemic card gate."""

from __future__ import annotations

from pathlib import Path
import re
import subprocess
import sys
from repository_paths import ROOT


EXACT_PATHS = {
    "Cargo.lock": "workspace dependency graph",
    "Cargo.toml": "workspace dependency contract",
    "policy/card-scale-architecture.json": "card-scale architecture baseline",
    "policy/card-scale-behavior.json": "card-scale behavior baseline",
    "policy/compatibility-versions.json": "compatibility boundary ownership",
    "policy/native-extension-descriptors.json": "native extension policy",
    "policy/required-tests.json": "required Rust test selection",
    "policy/version-migrations.json": "compatibility migration policy",
    "policy/vocabulary-budget.json": "engine vocabulary budget",
    "rust-toolchain.toml": "pinned toolchain",
    "scripts/card_evidence.py": "aggregate card-evidence contract",
    "scripts/card_support.py": "card-support shard contract",
    "scripts/card_set.py": "card-set publication workflow",
    "scripts/card_set_playtest.py": "card-support publication workflow",
    "scripts/check-client-transcript.sh": "client transcript contract",
    "scripts/build-client-wasm.sh": "client WASM build",
    "scripts/check-card-scale-architecture.py": "card-scale architecture gate",
    "scripts/vocabulary_budget.py": "card-scale architecture gate",
    "scripts/check-unlimited-increment.sh": "card-gate definition",
    "scripts/check-card-increment.sh": "card-gate definition",
    "scripts/classify-unlimited-increment.py": "card-gate scope classifier",
    "scripts/generate-compliance-indexes.py": "compliance index generator",
    "scripts/manage-unlimited-tracker.py": "card-support publication workflow",
    "scripts/manage-card-set.py": "card-support publication workflow",
    "scripts/update-publication-artifacts.sh": "publication artifact workflow",
    "scripts/update-unlimited-increment.sh": "card-support publication workflow",
    "scripts/update-card-set.sh": "card-support publication workflow",
    "scripts/update-card-set-playtest.sh": "card-support publication workflow",
    "scripts/update-supported-playtest.sh": "publication artifact workflow",
    "scripts/supported_cards.py": "supported catalog publication workflow",
    "scripts/sync-protocol-transcript.py": "protocol transcript refresh",
    "scripts/verify.py": "repository verification definition",
    "scripts/verify.sh": "repository verification entrypoint",
    "fixtures/card-support/2ED/collection.json": "card-support collection contract",
}

PREFIX_PATHS = (
    (".github/workflows/", "repository automation"),
    ("crates/vizier-client-core/", "client kernel contract"),
    ("crates/vizier-client-protocol/", "client protocol contract"),
    ("crates/vizier-magic-wire/", "checkpoint or public wire contract"),
    ("crates/vizier-protocol/", "network protocol contract"),
    ("fixtures/cardpacks/supported-playtest/", "published supported cardpack"),
    ("fixtures/client-kernel/", "client transcript artifact"),
    ("fixtures/protocol/", "protocol transcript artifact"),
    ("proto/", "Protobuf contract"),
    ("scripts/tests/", "repository verification self-test"),
)

MTG_SYSTEMIC_PATHS = (
    "crates/vizier-magic/src/game/command.rs",
    "crates/vizier-magic/src/game/in_flight.rs",
    "crates/vizier-magic/src/game/types.rs",
    "crates/vizier-magic-state/src/state/build.rs",
    "crates/vizier-magic-state/src/state/topology.rs",
)

MTG_SYSTEMIC_PREFIXES = (
    "crates/vizier-magic/src/game/projection",
    "crates/vizier-magic-state/src/state/hash",
    "crates/vizier-magic-state/src/state/validate",
)

CARD_INPUT_PREFIXES = ("compliance/cases/",)

# Central source owners. A closed-grant card worker never edits them. An
# open-grant packet builds the foundation its cards need, including new typed
# IR, so it may; its frozen batch's integration authority judges the result.
# Generated and published outputs below stay forbidden to every card worker.
CARD_WORKER_CENTRAL_SOURCES = {
    "crates/vizier-content-magic/src/artifact.rs": "cardpack codec boundary",
    "crates/vizier-content-magic/src/lib.rs": "central content exports",
    "crates/vizier-content-magic-compiler/src/authoring.rs": "central compiler model",
    "crates/vizier-content-magic-compiler/src/compiler_fingerprint.rs": "compiler fingerprint",
    "crates/vizier-rules/src/model.rs": "central rules IR",
    "crates/vizier-rules/src/ruleset.rs": "central ruleset registry",
}

CARD_WORKER_FORBIDDEN = {
    "compliance/coverage/comprehensive.conf": "generated rule coverage",
    "compliance/coverage/sets/2ED.conf": "generated set coverage",
    "compliance/suites/comprehensive.conf": "suite selection policy",
    "compliance/suites/foundation.conf": "suite selection policy",
    "compliance/suites/sets/index.conf": "set selection policy",
    "compliance/suites/sets/2ED.conf": "suite selection policy",
    "design/unlimited/tracker.md": "generated tracker",
    "fixtures/cardpacks/unlimited-playtest.vzc": "published cardpack",
    "fixtures/cards/unlimited-audit.json": "generated compiler audit",
    "fixtures/cards/unlimited-candidates.jsonl": "aggregate candidate source",
    "fixtures/cards/unlimited-playtest.jsonl": "aggregate playtest source",
    "fixtures/cards/supported-playtest.jsonl": "aggregate supported source",
    "policy/required-tests.json": "test-selection fingerprint",
}


def reason_for_path(path: str) -> str | None:
    normalized = path.replace("\\", "/")
    if normalized in EXACT_PATHS:
        return EXACT_PATHS[normalized]
    if re.fullmatch(
        r"fixtures/card-support/[A-Z0-9]{3}/collection\.json", normalized
    ):
        return "card-support collection contract"
    if normalized in MTG_SYSTEMIC_PATHS:
        return "persisted command or state contract"
    for prefix, reason in PREFIX_PATHS:
        if normalized.startswith(prefix):
            return reason
    if normalized.startswith(MTG_SYSTEMIC_PREFIXES):
        return "state hash, validation, or public projection contract"
    return None


def changed_paths(repository: Path = ROOT) -> tuple[str, ...]:
    commands = (
        ("git", "diff", "--name-only", "--diff-filter=ACDMR", "HEAD"),
        ("git", "ls-files", "--others", "--exclude-standard"),
    )
    paths: set[str] = set()
    for command in commands:
        result = subprocess.run(
            command,
            check=True,
            cwd=repository,
            stdout=subprocess.PIPE,
            text=True,
        )
        paths.update(line for line in result.stdout.splitlines() if line)
    return tuple(sorted(paths))


def classify_paths(paths: tuple[str, ...]) -> tuple[tuple[str, str], ...]:
    return tuple(
        (path, reason)
        for path in paths
        if (reason := reason_for_path(path)) is not None
    )


def card_worker_output_failures(paths: tuple[str, ...], *, open_grant: bool = False) -> tuple[tuple[str, str], ...]:
    normalized = tuple(path.replace("\\", "/") for path in paths)
    if not any(is_card_input(path) for path in normalized):
        return ()
    return tuple(
        (path, reason)
        for path in normalized
        if (reason := card_worker_forbidden_reason(path, open_grant=open_grant)) is not None
    )


def is_card_input(path: str) -> bool:
    return (
        path.startswith(CARD_INPUT_PREFIXES)
        or re.match(r"fixtures/card-support/[A-Z0-9]{3}/cards/", path) is not None
        or re.fullmatch(
            r"fixtures/cardpacks/(?:unlimited-playtest|sets/[A-Z0-9]{3}-playtest)\.evidence",
            path,
        ) is not None
    )


def card_worker_forbidden_reason(path: str, *, open_grant: bool = False) -> str | None:
    exact = CARD_WORKER_FORBIDDEN.get(path) or (None if open_grant else CARD_WORKER_CENTRAL_SOURCES.get(path))
    if exact is not None:
        return exact
    patterns = (
        (r"compliance/coverage/sets/[A-Z0-9]{3}\.conf", "generated set coverage"),
        (r"compliance/suites/sets/[A-Z0-9]{3}\.conf", "suite selection policy"),
        (r"design/early-expansions/[A-Z0-9]{3}-tracker\.md", "generated tracker"),
        (r"fixtures/cards/sets/[A-Z0-9]{3}/audit\.json", "generated compiler audit"),
        (r"fixtures/cards/sets/[A-Z0-9]{3}/candidates\.jsonl", "aggregate candidate source"),
        (r"fixtures/cards/sets/[A-Z0-9]{3}/playtest\.jsonl", "aggregate playtest source"),
        (r"fixtures/cardpacks/sets/[A-Z0-9]{3}-playtest\.(?:vzc|manifest\.json)", "set publication artifact"),
        (r"fixtures/cardpacks/supported-playtest/.+", "published supported cardpack"),
    )
    for pattern, reason in patterns:
        if re.fullmatch(pattern, path):
            return reason
    return None


def main() -> int:
    try:
        paths = changed_paths()
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"cannot classify increment scope: {error}", file=sys.stderr)
        return 2
    if sys.argv[1:] in (["--check-worker-output"], ["--check-worker-output", "--open-grant"]):
        failures = card_worker_output_failures(paths, open_grant="--open-grant" in sys.argv)
        for path, reason in failures:
            print(f"card worker must not edit {path}: {reason}", file=sys.stderr)
        return int(bool(failures))
    if len(sys.argv) != 1:
        print("usage: scripts/classify-unlimited-increment.py [--check-worker-output [--open-grant]]", file=sys.stderr)
        return 2
    matches = classify_paths(paths)
    if not matches:
        return 1
    print("Systemic increment detected from changed paths:")
    for path, reason in matches:
        print(f"  {path}: {reason}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
