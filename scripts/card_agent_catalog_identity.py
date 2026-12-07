"""Prove additive catalog identity remapping without refreshing any baseline.

The producer owns one existing validator slot for its paired probes and native
common replay. Retained verification is pure artifact/Git checking, just like
the unchanged header-only characterization proof; it runs no compiler/replay.
"""
from __future__ import annotations

import argparse
import base64
from contextlib import ExitStack, contextmanager
import hashlib
import json
from pathlib import Path
import re
import subprocess

import card_agent_characterization as legacy
import card_agent_catalog_identity_compare as compare
import card_agent_catalog_correspondence as correspondence
import card_agent_reports as reports
from card_agent_cache_cleanup import record_slot_use
from card_agent_resources import exclusive_check_lock, require_capacity, verification_environment
import card_agent_store as store
from card_agent_store import sha256_bytes as digest

CONTRACT = "card-catalog-identity-proof-v1"
SCRIPTS = Path(__file__).resolve().parent
TOOLS = (
    "card_agent_catalog_identity.py", "card_agent_catalog_identity_compare.py",
    "card_agent_catalog_correspondence.py", "card-agent-catalog-correspondence-probe.rs",
    "card-agent-catalog-identity-probe.rs", "card-agent-catalog-identity-replay.rs",
    "card_agent_characterization.py",
)
ROLES = ("base_probe", "source_probe", "common_input", "common_result", "base_log", "source_log", "common_log")
COMMAND = ("cargo", "test", "--locked", "-p", "vizier-compliance", "--all-features", "--lib")
TESTS = {"base": "catalog_identity_publication_probe", "source": "catalog_identity_publication_probe",
         "common": "catalog_common_namespace_replay"}


def encoded(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def key(repo, base, source, workflow):
    tooling_repo = SCRIPTS.parent
    if not re.fullmatch(r"[0-9a-f]{40}", workflow):
        raise ValueError("catalog proof requires an immutable workflow commit")
    legacy.git(tooling_repo, "merge-base", "--is-ancestor", workflow, "HEAD")
    tools = {}
    for name in TOOLS:
        path = "scripts/" + name
        data = (SCRIPTS / name).read_bytes()
        if ((SCRIPTS / name).is_symlink()
                or not legacy.git(tooling_repo, "ls-tree", workflow, "--", path).startswith("100644 blob ")
                or legacy.blob(tooling_repo, workflow, path) != data):
            raise ValueError("catalog proof requires exact committed trusted tooling: " + path)
        tools[path] = store.sha256_bytes(data)
    return {"base_tree": legacy.git(repo, "rev-parse", base + "^{tree}"),
            "source_tree": legacy.git(repo, "rev-parse", source + "^{tree}"),
            "baseline_sha256": store.sha256_bytes(legacy.blob(repo, base, legacy.BASELINE)),
            "workflow_commit": workflow, "tools": tools}


def boundary(repo, base, source):
    if any(not re.fullmatch(r"[0-9a-f]{40}", value) for value in (base, source)):
        raise ValueError("catalog proof requires full immutable commit IDs")
    original = legacy.blob(repo, base, legacy.BASELINE)
    if legacy.blob(repo, source, legacy.BASELINE) != original:
        raise ValueError("catalog source must retain the accepted characterization baseline verbatim")
    baseline = legacy.baseline_value(original)
    paths = [path for case in baseline["cases"] for path in
             (case["case"], str(Path(case["case"]).with_suffix(".check")))]
    legacy.require_proof_sources(repo, base, source, paths)
    compare.pinned(repo, base, source)
    return baseline


def hash_value(message):
    if not isinstance(message, dict) or set(message) != {"value"}:
        raise ValueError("noncanonical native hash wrapper")
    raw = base64.b64decode(message["value"], validate=True)
    if len(raw) != 32:
        raise ValueError("native hash must contain 32 bytes")
    return raw.hex()


def native_ledger(common):
    ledger = []
    batches = 0
    for case in common["cases"]:
        states = case["base"]["boundaries"]
        if len(states) != len(case["base"]["batches"]) + 1:
            raise ValueError("incomplete native replay boundaries")
        ledger.append({"case": case["case"], "boundaries": [
            {"state_hash": hash_value(state["stateHash"]), "event_chain_hash": hash_value(state["eventChainHash"])}
            for state in states]})
        batches += len(states) - 1
    return {"contract": "card-catalog-common-replay-v1", "status": "passed", "cases": len(ledger),
            "boundaries": batches + len(ledger), "batches": batches, "ledger": ledger}


def prove(baseline, before, after, common, native, base, source, *, base_sources=None, source_sources=None):
    expected = compare.prepare(baseline, before, after, base, source, base_sources=base_sources, source_sources=source_sources)
    if encoded(common) != encoded(expected):
        raise ValueError("retained common replay input differs from exact full-record remapping")
    if native != native_ledger(expected):
        raise ValueError("native common replay did not reproduce every retained state/chain hash")
    refreshed = json.loads(json.dumps(baseline))
    proofs = {}
    case_proofs = []
    for old, new, result in zip(before["cases"], after["cases"], refreshed["cases"], strict=True):
        for value in (old, new):
            states, batches = value["boundaries"], value["batches"]
            if len(states) != len(batches) + 1:
                raise ValueError("raw replay is missing a state boundary")
            for batch, state in zip(batches, states[1:], strict=True):
                if any(batch[field] != state[field] for field in ("stateHash", "eventChainHash")):
                    raise ValueError("raw replay batch hashes differ from complete boundary")
            for field, wire in (("event_chain_hash", "eventChainHash"),):
                if value[field] != hash_value(states[-1][wire]):
                    raise ValueError("raw characterization hash differs from complete final state")
        result["event_chain_hash"] = new["event_chain_hash"]
        proof = correspondence.compare(old["catalog"], new["catalog"], base_sources=base_sources, source_sources=source_sources)
        proof_id = store.sha256_bytes(encoded(proof))
        # Raw complete definitions/references remain registered inputs. The
        # reviewer receives exact full-domain coverage/digests and every
        # explicitly allowed presentation change, not repeated ID inventories.
        proofs[proof_id] = {"summary": proof["summary"], "printing_changes": proof["printing_changes"],
                            "mapping_sha256": store.sha256_bytes(encoded(proof["mapping"])),
                            "correspondence_sha256": store.sha256_bytes(encoded(proof["correspondence"]))}
        case_proofs.append({"case": old["case"], "correspondence_digest": proof_id})
    summary = {"cases": len(refreshed["cases"]), "boundaries": native["boundaries"], "batches": native["batches"],
               "opaque_contexts": sum(len(case["opaque_contexts"]) for case in common["cases"]),
               "unchanged_command_traces": len(refreshed["cases"]),
               "changed_event_hashes": sum(old["event_chain_hash"] != new["event_chain_hash"]
                    for old, new in zip(baseline["cases"], refreshed["cases"], strict=True)),
               "changed_state_hashes": sum(
                    hash_value(old["boundaries"][-1]["stateHash"])
                    != hash_value(new["boundaries"][-1]["stateHash"])
                    for old, new in zip(before["cases"], after["cases"], strict=True))}
    summary["case_hashes"] = [{"case": old["case"],
        "base": {field: old[field] for field in legacy.HASHES},
        "source": {field: new[field] for field in legacy.HASHES}}
        for old, new in zip(baseline["cases"], refreshed["cases"], strict=True)]
    summary["native_ledger"] = native["ledger"]
    return {"expected_baseline": refreshed, "summary": summary,
            "correspondence": {"cases": case_proofs, "proofs": proofs}}


def verify(repo: Path, record: dict) -> dict:
    """Recheck every retained byte and mapping without executing native code."""
    if not isinstance(record, dict) or set(record) != {"contract", "base_commit", "source_commit", "key", "artifacts", "invocations"}:
        raise ValueError("noncanonical catalog identity proof record")
    if record["contract"] != CONTRACT or set(record["artifacts"]) != set(ROLES):
        raise ValueError("catalog identity proof contract or retained artifacts changed")
    base, source = record["base_commit"], record["source_commit"]
    baseline = boundary(repo, base, source)
    if record["key"] != key(repo, base, source, record["key"]["workflow_commit"]):
        raise ValueError("catalog proof tooling or immutable tree identity changed")
    values = {}
    for role, artifact in record["artifacts"].items():
        path = Path(artifact["path"])
        if reports.describe(path) != artifact:
            raise ValueError("catalog identity artifact changed: " + role)
        if role.endswith("_log"):
            phase = role.removesuffix("_log")
            log = path.read_text(encoding="utf-8")
            if (f"test characterization_tests::{TESTS[phase]} ... ok" not in log
                    or "test result: ok. 1 passed; 0 failed; 0 ignored;" not in log):
                raise ValueError("catalog retained native execution did not run its exact single test")
        else:
            values[role] = json.loads(path.read_bytes())
    expected_invocations = [{"phase": label, "commit": base if label != "source" else source,
        "command": list((*COMMAND, "characterization_tests::" + TESTS[label], "--", "--exact")), "exit_code": 0,
        "input_sha256": record["artifacts"]["common_input"]["sha256"] if label == "common" else None,
        "output_sha256": record["artifacts"]["common_result" if label == "common" else label + "_probe"]["sha256"]}
        for label in ("base", "source", "common")]
    if record["invocations"] != expected_invocations:
        raise ValueError("catalog native execution receipt differs from exact commands/inputs/outputs")
    return prove(baseline, values["base_probe"], values["source_probe"], values["common_input"],
                 values["common_result"], base, source,
                 base_sources=correspondence.selected_printings(repo, base),
                 source_sources=correspondence.selected_printings(repo, source))


@contextmanager
def template(path):
    previous = legacy.TEMPLATE
    legacy.TEMPLATE = path
    try:
        yield
    finally:
        legacy.TEMPLATE = previous


def execute(repo, commit, output, label, environment, template_path):
    command = (*COMMAND, "characterization_tests::" + TESTS[label], "--", "--exact")
    output_path = output / ("common-result.json" if label == "common" else label + "-probe.json")
    variable = "VIZIER_CATALOG_COMMON_OUTPUT" if label == "common" else "VIZIER_CATALOG_IDENTITY_PROBE_OUTPUT"
    environment = {**environment, variable: str(output_path)}
    with template(template_path), legacy.diagnostic_tree(repo, commit, output) as tree:
        with (output / (label + ".log")).open("xb") as log:
            result = legacy.bounded_run(command, cwd=tree, env=environment, stdout=log,
                                        stderr=subprocess.STDOUT, timeout=600, check=True)
    value = json.loads(output_path.read_bytes())
    receipt = {"phase": label, "commit": commit, "command": list(command), "exit_code": result.returncode,
               "input_sha256": store.sha256_bytes((output / "common-input.json").read_bytes()) if label == "common" else None,
               "output_sha256": store.sha256_bytes(output_path.read_bytes())}
    return value, receipt


def run(repo: Path, base: str, source: str, output: Path, *, workflow: str, slot: Path) -> dict:
    repo, output, slot = repo.resolve(), output.resolve(), slot.resolve()
    target = slot / "worktree/target"
    if not slot.is_dir() or not target.is_dir():
        raise ValueError("catalog proof requires an existing validator slot and build target")
    if output.is_relative_to(repo) or output.is_relative_to(target.resolve()):
        raise ValueError("catalog proof evidence must remain outside the immutable source and build cache")
    if legacy.git(repo, "rev-parse", "HEAD") != source or legacy.git(repo, "status", "--porcelain"):
        raise ValueError("catalog identity proof requires a clean immutable source worktree")
    baseline = boundary(repo, base, source)
    base_sources = correspondence.selected_printings(repo, base)
    source_sources = correspondence.selected_printings(repo, source)
    proof_key = key(repo, base, source, workflow)
    output.mkdir(parents=True, exist_ok=False)
    probe = output / "trusted-probe.rs"
    probe.write_bytes((SCRIPTS / "card-agent-catalog-identity-probe.rs").read_bytes() + b"\n" +
                      (SCRIPTS / "card-agent-catalog-correspondence-probe.rs").read_bytes())
    environment = verification_environment()
    environment.pop("VIZIER_UPDATE_CARD_SCALE_BEHAVIOR", None)
    environment.pop("CI", None)
    environment.update(CARGO_TARGET_DIR=str(target), PYTHONDONTWRITEBYTECODE="1",
                       VIZIER_CATALOG_COMMON_INPUT=str(output / "common-input.json"))
    with ExitStack() as stack:
        stack.enter_context(exclusive_check_lock(slot / "slot.lock"))
        stack.enter_context(record_slot_use(slot))
        stack.enter_context(exclusive_check_lock(target / ".card-agent-check.lock"))
        require_capacity(repo, output, target)
        before, first = execute(repo, base, output, "base", environment, probe)
        after, second = execute(repo, source, output, "source", environment, probe)
        common = compare.prepare(baseline, before, after, base, source, base_sources=base_sources, source_sources=source_sources)
        (output / "common-input.json").write_bytes(encoded(common))
        native, third = execute(repo, base, output, "common", environment,
                                SCRIPTS / "card-agent-catalog-identity-replay.rs")
        prove(baseline, before, after, common, native, base, source, base_sources=base_sources, source_sources=source_sources)
    if legacy.git(repo, "rev-parse", "HEAD") != source or legacy.git(repo, "status", "--porcelain"):
        raise ValueError("source changed during catalog identity proof")
    names = ("base-probe.json", "source-probe.json", "common-input.json", "common-result.json", "base.log", "source.log", "common.log")
    record = {"contract": CONTRACT, "base_commit": base, "source_commit": source, "key": proof_key,
              "artifacts": {role: reports.describe(output / name) for role, name in zip(ROLES, names, strict=True)},
              "invocations": [first, second, third]}
    checked = verify(repo, record)
    (output / "proof.json").write_bytes(encoded(record))
    return {"record": reports.describe(output / "proof.json"), "summary": checked["summary"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    produce = commands.add_parser("run")
    for name in ("repo", "directory", "slot"):
        produce.add_argument("--" + name, type=Path, required=True)
    for name in ("base", "source", "workflow"):
        produce.add_argument("--" + name, required=True)
    check = commands.add_parser("verify")
    check.add_argument("--repo", type=Path, required=True)
    check.add_argument("--record", type=Path, required=True)
    args = parser.parse_args()
    result = (run(args.repo, args.base, args.source, args.directory, workflow=args.workflow, slot=args.slot)
              if args.command == "run" else verify(args.repo, json.loads(args.record.read_bytes()))["summary"])
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
