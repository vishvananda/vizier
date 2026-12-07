"""Exact source-catalog scope and bounded evidence; never a card acceptance."""

import copy
import json
from pathlib import Path
import re
import subprocess

import card_agent_contract as contract
import card_agent_catalog_prerequisite as prerequisite
from card_agent_lane_admission import SOURCE as sources
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_test_inventory as inventory
from card_agent_rust_test import parse

CONTRACT = "card-catalog-publication-v1"
ENTITY = "catalog-publication"
ENQUEUED = "catalog-review-enqueued"
ACCEPTED = "catalog-accepted"
PUBLISHED = "catalog-published"
SETTLED = "catalog-settled"
METADATA_TEST = "vizier-content-magic-compiler::scryfall_tests::etched_marketplace_id_does_not_change_compiled_semantics"
ADAPTER = "crates/vizier-content-magic-compiler/src/scryfall.rs"
ADAPTER_TESTS = "crates/vizier-content-magic-compiler/src/scryfall_tests.rs"
REGISTRIES = {"compliance/corpus.conf", "compliance/coverage/sets.conf", "compliance/suites/sets/index.conf"}


def blob(repo, commit, path):
    return subprocess.check_output(("git", "show", f"{commit}:{path}"), cwd=repo,
                                  env=publisher.environment(), stderr=subprocess.PIPE, timeout=60)


def tree(repo, commit):
    raw = subprocess.check_output(("git", "ls-tree", "-rz", commit), cwd=repo,
                                  env=publisher.environment(), timeout=60)
    result = {}
    for entry in raw.split(b"\0"):
        if entry:
            head, path = entry.split(b"\t", 1)
            mode, kind, checksum = head.decode().split()
            result[path.decode()] = {"mode": mode, "kind": kind, "blob": checksum}
    return result


def expected_inventory(previous, specifications):
    names = previous.get("selected_tests")
    if (not isinstance(names, list) or any(not isinstance(n, str) for n in names)
            or sorted(set(names)) != names or previous.get("schema_version") != 1
            or previous.get("canonical_stage") != "workspace-tests"
            or previous.get("selected_test_count") != len(names)
            or previous.get("selected_tests_sha256") != inventory.digest(names)
            or not isinstance(previous.get("required"), list) or not set(previous["required"]) <= set(names)):
        raise ValueError("catalog predecessor test inventory is inconsistent")
    selected = sorted(set(names) | {parse(spec).selection_name for spec in specifications})
    return {**copy.deepcopy(previous), "selected_tests": selected, "selected_test_count": len(selected),
            "selected_tests_sha256": inventory.digest(selected)}


def patch(repo, base, target, sets, *, extra=None, characterization=None):
    if (not isinstance(sets, list) or not 1 <= len(sets) <= 2 or sets != sorted(set(sets))
            or any(not isinstance(code, str) or not contract.SET_CODE.fullmatch(code) for code in sets)):
        raise ValueError("catalog publication requires one or two exact additive sets")
    publisher.exact_commit(repo, base)
    target_tree = publisher.exact_commit(repo, target)
    if base == target or publisher.git(repo, "merge-base", base, target) != base:
        raise ValueError("catalog must descend from its accepted predecessor")
    before, after = tree(repo, base), tree(repo, target)
    paths = sorted(path for path in before.keys() | after.keys() if before.get(path) != after.get(path))
    if not paths or len(paths) > 2000:
        raise ValueError("catalog change exceeds its bounded file inventory")
    for code in sets:
        if f"fixtures/card-support/{code}/collection.json" in before:
            raise ValueError("catalog set already exists in the accepted predecessor")
    specs = [METADATA_TEST] if ADAPTER in paths else []
    allowed = REGISTRIES | {inventory.POLICY} | ({ADAPTER, ADAPTER_TESTS} if specs else set())
    checked_characterization = None
    if characterization is not None:
        import card_agent_catalog_characterization as catalog_characterization
        checked_characterization = catalog_characterization.check(repo, base, target, characterization)
        allowed.add("policy/card-scale-behavior.json")
    extra_specs, extra_paths = prerequisite.check(extra, base, before, after)
    allowed |= extra_paths
    for path in paths:
        new = after.get(path)
        if not new or new["mode"] != "100644" or new["kind"] != "blob":
            raise ValueError("catalog cannot delete files or add executable/symlink entries")
        scoped = any(
            path.startswith((f"fixtures/card-support/{code}/", f"fixtures/cardpacks/sets/{code}-"))
            or path in {
                f"fixtures/cards/sets/{code}/audit.json",
                f"fixtures/cards/sets/{code}/candidates.jsonl",
                f"compliance/suites/sets/{code}.conf",
            }
            for code in sets
        )
        if path not in allowed and not scoped:
            raise ValueError("catalog changes a noncatalog owner: " + path)
        if path.startswith("fixtures/card-support/") and "/cards/" in path:
            value = json.loads(blob(repo, target, path))
            if value.get("verification_status") == "verified":
                raise ValueError("source catalog cannot manufacture verified card evidence")
    if specs:
        old = blob(repo, base, ADAPTER)
        anchor = b'    "tcgplayer_id",\n'
        if (old.count(anchor) != 1 or b'"tcgplayer_etched_id"' in old or ADAPTER_TESTS not in paths
                or blob(repo, target, ADAPTER) != old.replace(anchor, b'    "tcgplayer_etched_id",\n' + anchor)):
            raise ValueError("catalog prerequisite is limited to the exact printing metadata classification")
    specs += extra_specs
    previous = json.loads(blob(repo, base, inventory.POLICY))
    expected = expected_inventory(previous, specs)
    if json.loads(blob(repo, target, inventory.POLICY)) != expected:
        raise ValueError("catalog inventory must preserve predecessor tests plus exact declared additions")
    result = {"base": base, "target": target, "tree": target_tree, "sets": sets, "required_tests": specs,
            "files": {path: {"before": before.get(path), "after": after[path]} for path in paths},
            "inventory_sha256": review.digest(expected)}
    if extra is not None:
        result["prerequisite"] = copy.deepcopy(extra)
    if checked_characterization is not None:
        result["characterization"] = checked_characterization["binding"]
    return result


def review_job(subject):
    """Keep every exact filename/blob in existing <=32KiB evidence items."""
    proof = subject["patch"]
    summary = {key: value for key, value in subject.items() if key not in {"patch", "checks"}}
    summary["patch"] = {key: value for key, value in proof.items() if key != "files"}
    if "characterization" in proof:
        import card_agent_catalog_characterization as catalog_characterization
        summary["patch"]["characterization"] = {
            "identity": catalog_characterization.identity(proof["characterization"]),
            "binding_sha256": review.digest(proof["characterization"])}
    items = [("catalog-boundary", summary)]
    chunk = {}
    for path, value in proof["files"].items():
        proposed = {**chunk, path: value}
        if len(review.canonical_bytes(proposed)) > 30000:
            items.append((f"catalog-files-{len(items)}", chunk))
            chunk = {}
        chunk[path] = value
    if chunk:
        items.append((f"catalog-files-{len(items)}", chunk))
    if "checks" in subject:
        summary["checks_sha256"] = review.digest(subject["checks"])
        items.append(("catalog-prerequisite-execution", subject["checks"]))
    evidence = [{"label": label, "content": review.canonical_bytes(value).decode(),
                 "sha256": review.digest(value)} for label, value in items]
    if "characterization" in proof:
        import card_agent_catalog_characterization as catalog_characterization
        evidence.extend(catalog_characterization.review_items(proof["characterization"]))
    if len(evidence) > 16:
        raise ValueError("catalog exact evidence exceeds existing review item bounds")
    identity = review.digest(subject)
    questions = ["Verify the exact pinned source catalogs, membership, generated registrations and unchanged existing card semantics. No card is implemented or accepted by this change.",
                 "Check the complete file inventory and any printing-only prerequisite against the accepted predecessor. Refuse unsupported authority, source drift or missing executable evidence."]
    if proof.get("prerequisite") is not None:
        questions.append("Check the explicit rules-text prerequisite: decode existing typed operands, reject malformed shapes and preserve canonical/effective rendering without card-name cases or runtime/IR/schema/hash changes. The printing-only allowance does not cover this separately approved scope.")
    if "characterization" in proof:
        questions.append("Audit the catalog identity correspondence and native full-state/event equivalence proof before accepting its exact characterization baseline refresh. The bounded summaries and committed tooling describe trusted execution; the complete raw exports remain registered artifacts, not model-delivered attachments. Refuse lost behavior, broad ID/hash exemptions, or unrelated baseline changes.")
    return review.parse_job({"contract": review.CONTRACT, "job_id": "catalog-review-" + identity[:32],
        "base_ref": proof["target"], "execution_profile": "astra-review", "job_kind": "semantic-review",
        "subject": "Publish exact source catalogs: " + ", ".join(proof["sets"]),
        "scope": sorted({path.split('/')[0] for path in proof["files"]}),
        "questions": questions,
        "evidence": evidence,
        "lineage_id": "catalog-" + review.digest([subject["authority"], proof["base"], proof["sets"]])[:32],
        "failure_fingerprint": "catalog-" + identity})
