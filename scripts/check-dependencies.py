#!/usr/bin/env python3
"""Check locked Cargo dependency sources and declared licenses."""

from __future__ import annotations

import json
import pathlib
import re
import subprocess
import sys
import tomllib
from typing import Any


ROOT = pathlib.Path(__file__).resolve().parents[1]
POLICY = ROOT / "policy/dependencies.json"
LOCKFILE = ROOT / "Cargo.lock"
OPERATORS = {"AND", "OR", "WITH"}


def load_json(path: pathlib.Path) -> dict[str, Any]:
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError(f"{path}: expected a JSON object")
    return value


def license_identifiers(expression: str) -> set[str]:
    normalized = expression.replace("/", " OR ")
    tokens = set(re.findall(r"[A-Za-z0-9][A-Za-z0-9.+-]*", normalized))
    return tokens - OPERATORS


def metadata() -> dict[str, Any]:
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1"],
        check=True,
        cwd=ROOT,
        stdout=subprocess.PIPE,
        text=True,
    )
    return json.loads(result.stdout)


def runtime_compiler_edge_failures(
    tree: str, *, root: str = "vizier-compliance",
) -> list[str]:
    """Check the adapter's normal graph, not workspace/dev feature unification."""
    required_by_root = {
        "vizier-compliance": {
            "vizier-compliance", "vizier-content-magic-compiler", "vizier-magic",
            "vizier-magic-evaluator", "vizier-magic-state", "vizier-magic-wire",
        },
    }
    if root not in required_by_root:
        raise ValueError(f"unknown adapter root: {root}")
    ancestors: list[str] = []
    seen: set[str] = set()
    failures: list[str] = []
    runtime_packages = {"vizier-content-magic", "vizier-magic", "vizier-magic-evaluator", "vizier-magic-state", "vizier-magic-wire"}
    compiler_packages = {"vizier-content-magic-compiler"}
    for line in tree.splitlines():
        match = re.fullmatch(r"(\d+)(\S+) v\S+(?: .*)?", line)
        if match is None:
            raise ValueError(f"invalid Cargo depth tree row: {line!r}")
        depth, package = int(match[1]), match[2]
        if depth > len(ancestors) or (depth == 0 and seen):
            raise ValueError("invalid Cargo depth tree ancestry")
        if depth == 0 and package != root:
            raise ValueError(f"Cargo depth tree must start at {root}")
        del ancestors[depth:]
        if package in compiler_packages and runtime_packages.intersection(ancestors):
            failures.append(
                "adapter runtime depends on the source compiler: "
                + " -> ".join([*ancestors, package])
            )
        ancestors.append(package)
        seen.add(package)
    if missing := required_by_root[root] - seen:
        raise ValueError(f"adapter Cargo graph is missing required packages: {sorted(missing)}")
    return failures


def adapter_runtime_dependencies() -> list[str]:
    failures = []
    for root in ["vizier-compliance"]:
        result = subprocess.run(
            [
                "cargo", "tree", "--locked", "-p", root,
                "--edges", "normal", "--prefix", "depth", "--no-dedupe",
                "--format", "{p}",
            ],
            check=True,
            cwd=ROOT,
            stdout=subprocess.PIPE,
            text=True,
        )
        failures.extend(runtime_compiler_edge_failures(result.stdout, root=root))
    return failures


# The shared kernel and text crates every game runs on. They build without a game (below) and name no Magic
# concept (kernel_identifier_failures): design/agents/card-worker.md, "Shared owners".
KERNEL_PACKAGES = frozenset({"vizier-core", "vizier-engine", "vizier-engine-testkit",
                             "vizier-compliance-core", "vizier-search", "vizier-content-text"})
# Magic's own types and modules, as whole identifiers. A kernel procedure that needs one of these has not been
# made generic; the game's hook or vocabulary table is where the name belongs. `GameKind::Magic` and the word
# in a comment are not matched: the list names Magic's types, not the game.
MAGIC_IDENTIFIERS = re.compile(
    r"\b(?:Magic[A-Z]\w*|Mtg[A-Z]\w*|vizier_magic\w*|ZoneKind|PhaseKind|StepKind|Mana[A-Z]\w*|CombatState"
    r"|ContinuousLayer|Planeswalker\w*|Battlefield|Graveyard|Oracle[A-Z]\w*|Scryfall\w*)\b")


# Shared crates that name the rules vocabulary, and so are not kernel packages, but still build without a game.
GAME_NEUTRAL_PACKAGES = KERNEL_PACKAGES | {"vizier-content-codec"}


def kernel_game_dependency_failures(graph: dict[str, Any]) -> list[str]:
    """Shared crates (including their own tests) must build without a game."""
    kernels = GAME_NEUTRAL_PACKAGES
    game_packages = {"vizier-magic", "vizier-magic-evaluator", "vizier-magic-state", "vizier-magic-wire", "vizier-content-magic",
                     "vizier-content-magic-compiler", "vizier-compliance"}
    names = {package["id"]: package["name"] for package in graph["packages"]}
    nodes = {node["id"]: node for node in graph["resolve"]["nodes"]}
    failures = []
    for root, name in names.items():
        if name not in kernels:
            continue
        pending = [(root, [name])]
        seen = set()
        while pending:
            identity, path = pending.pop()
            if identity in seen:
                continue
            seen.add(identity)
            if names[identity] in game_packages:
                failures.append("shared kernel depends on a game: " + " -> ".join(path))
                continue
            for dependency in nodes[identity]["deps"]:
                # A dependency's dev dependencies are not built by this root.
                # The root's own tests and build scripts must stay neutral too.
                if identity != root and all(
                    kind["kind"] == "dev" for kind in dependency["dep_kinds"]
                ):
                    continue
                target = dependency["pkg"]
                pending.append((target, [*path, names[target]]))
    return sorted(failures)


def kernel_identifier_failures(root: pathlib.Path) -> list[str]:
    """Rust sources of the kernel crates name no Magic type: the split into an engine repository stays an
    extraction while this holds. Comments are not read; `GameKind::Magic` is not a Magic type."""
    failures = []
    for name in sorted(KERNEL_PACKAGES):
        crate = root / "crates" / name
        if not crate.is_dir():
            continue
        for path in sorted(crate.rglob("*.rs")):
            if "target" in path.relative_to(crate).parts:
                continue
            for number, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                code = line.split("//", 1)[0]
                for match in MAGIC_IDENTIFIERS.finditer(code):
                    failures.append(f"kernel crate names a Magic type: {path.relative_to(root).as_posix()}:{number}: "
                                    f"{match.group(0)}")
    return failures


# The shared text crate parses shapes with the rows a game's dialect passes it and declares no phrase of its own
# (design/rules-text-grammar.md). A word literal used as a parsing operand there is a game's phrase in base: an
# argument to a matching method, a match pattern, an equality operand or a declared row. Tests may spell words.
TEXT_PHRASE_PACKAGE = "vizier-content-text"
WORD = r'"(?:[^"\\]|\\.)*[A-Za-z](?:[^"\\]|\\.)*"'
TEXT_PHRASE_OPERANDS = re.compile(
    r"\.(?:take|take_until|strip_prefix|strip_suffix|split_once|rsplit_once|starts_with|ends_with|find|rfind"
    r"|contains|split|eq_ignore_ascii_case|replace)\(\s*(" + WORD + r")"
    r"|(" + WORD + r")(?=\s*(?:=>|\|))"
    r"|\|\s*(" + WORD + r")"
    r"|==\s*(" + WORD + r")|(" + WORD + r")\s*=="
    r"|Row::new\(\s*(" + WORD + r")"
    r"|(?<![!\w])\(\s*(" + WORD + r")\s*,")


def text_phrase_failures(root: pathlib.Path) -> list[str]:
    """Non-test sources of the shared text crate use no word literal as a parsing operand. A top-level inline
    `#[cfg(test)] mod` is skipped to its closing brace; `*_tests.rs` and `tests.rs` are not read."""
    crate = root / "crates" / TEXT_PHRASE_PACKAGE / "src"
    failures = []
    if not crate.is_dir():
        return failures
    for path in sorted(crate.rglob("*.rs")):
        if path.name == "tests.rs" or path.name.endswith("_tests.rs"):
            continue
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        checked, in_tests = [], False
        for number, line in enumerate(lines, 1):
            following = next((later for later in lines[number:] if later.strip()), "")
            if line == "#[cfg(test)]" and following.startswith("mod ") and following.endswith("{"):
                in_tests = True
            if in_tests:
                in_tests = line != "}"
                line = ""
            checked.append(line.split("//", 1)[0])
        # Rows rustfmt splits over lines match too: search the file, then report the phrase's line.
        code = "\n".join(checked)
        for match in TEXT_PHRASE_OPERANDS.finditer(code):
            group = next(index for index, value in enumerate(match.groups(), 1) if value)
            number = code.count("\n", 0, match.start(group)) + 1
            failures.append(f"shared text crate declares a phrase: {path.relative_to(root).as_posix()}:{number}: "
                            f"{match.group(group)}")
    return failures


def runtime_authoring_edge_failures(graph: dict[str, Any]) -> list[str]:
    """Forbid the optional authoring package on normal game dependency paths."""
    packages = {package["id"]: package["name"] for package in graph["packages"]}
    nodes = {node["id"]: node for node in graph["resolve"]["nodes"]}
    roots = {"vizier-core", "vizier-rules", "vizier-engine", "vizier-content-magic",
             "vizier-magic", "vizier-magic-state", "vizier-magic-wire", "vizier-client-core"}
    failures = []
    for root, name in packages.items():
        if name not in roots:
            continue
        pending = [(root, [name])]
        seen = set()
        while pending:
            current, path = pending.pop()
            if current in seen:
                continue
            seen.add(current)
            if packages[current] == "vizier-card-authoring":
                failures.append("runtime depends on card authoring: " + " -> ".join(path))
                continue
            for dependency in nodes[current]["deps"]:
                if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                    target = dependency["pkg"]
                    pending.append((target, [*path, packages[target]]))
    return failures


# A Git source names its commit twice: the revision the manifest asks for and the one that Cargo locked.
PINNED_GIT_SOURCE = re.compile(r"git\+https://[^?#]+\?rev=(?P<commit>[0-9a-f]{40})#(?P=commit)")


def package_failures(graph: dict[str, Any], policy: dict[str, Any]) -> list[str]:
    """Every package comes from a source and under a license that the policy names. A Git source is allowed
    only as the whole locked string, so another commit fails until the policy names it."""
    allowed_licenses = set(policy["allowed_license_identifiers"])
    git_sources = policy.get("allowed_git_sources", [])
    allowed_sources = {*policy["allowed_registry_sources"], *git_sources}
    exceptions = policy.get("license_exceptions", {})
    workspace = set(graph["workspace_members"])
    failures = [
        f"allowed Git source {source!r} is not pinned to a full commit"
        for source in git_sources if PINNED_GIT_SOURCE.fullmatch(source) is None
    ]
    for package in graph["packages"]:
        identity = f"{package['name']}@{package['version']}"
        source = package.get("source")
        if package["id"] in workspace:
            if package.get("license") != "Apache-2.0":
                failures.append(f"{identity}: workspace license must be Apache-2.0")
            continue
        if source not in allowed_sources:
            failures.append(f"{identity}: source {source!r} is not allowed")
        expression = package.get("license")
        if not expression:
            failures.append(f"{identity}: dependency has no declared license")
            continue
        disallowed = license_identifiers(expression) - allowed_licenses
        if disallowed and exceptions.get(identity) != expression:
            failures.append(
                f"{identity}: disallowed license identifiers {sorted(disallowed)}"
            )
    return failures


def main() -> int:
    policy = load_json(POLICY)
    graph = metadata()
    failures: list[str] = adapter_runtime_dependencies()
    failures.extend(runtime_authoring_edge_failures(graph))
    failures.extend(kernel_game_dependency_failures(graph))
    failures.extend(kernel_identifier_failures(ROOT))
    failures.extend(text_phrase_failures(ROOT))

    failures.extend(package_failures(graph, policy))

    lock = tomllib.loads(LOCKFILE.read_text(encoding="utf-8"))
    for package in lock.get("package", []):
        source = package.get("source", "")
        if source.startswith("registry+") and not package.get("checksum"):
            failures.append(
                f"{package['name']}@{package['version']}: registry package lacks checksum"
            )

    if failures:
        print("dependency policy failed:\n- " + "\n- ".join(failures), file=sys.stderr)
        return 1
    print(f"dependency policy passed for {len(graph['packages'])} packages")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
