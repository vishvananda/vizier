"""Native old-state equivalence for one host-approved codec header transition.

This is diagnostic normalization, not an upcaster: no saved checkpoint is
decoded by the new engine and no gameplay field, command or event is ignored.
"""
from __future__ import annotations

from contextlib import contextmanager
import json
from pathlib import Path
import re
import subprocess
import tempfile

import card_agent_characterization as legacy
import card_agent_codec_transition_sources as sources
import card_agent_reports as reports
from card_agent_process import bounded_run
from card_agent_resources import exclusive_check_lock, verification_environment

CONTRACT = "card-characterization-codec-transition-refresh-v1"
PROOF_CONTRACT = "card-characterization-codec-transition-proof-v1"
PROBE_CONTRACT = "card-codec-transition-probe-v1"
SCRIPTS = Path(__file__).resolve().parent
TEMPLATE = SCRIPTS / "card-agent-codec-transition-probe.rs"
TOOLS = ("card_agent_codec_transition.py", "card_agent_codec_transition_sources.py",
         "card-agent-codec-transition-probe.rs", "card_agent_characterization_dispatch.py",
         "card_agent_characterization_authority.py", "card_agent_characterization.py",
         "card_agent_reconciliation_patch_proof.py")
BASELINE = legacy.BASELINE


def normalization(binding):
    return {"cardpack_hash": "zero256", "state_codec_version": {
        "base": binding["old_state_codec"], "source": binding["new_state_codec"],
        "common": binding["old_state_codec"]}}


def require_binding(authority, root, base, source):
    import card_agent_characterization_authority as host
    binding = host.require_authority(authority, root, base, source)
    if (binding["base_commit"] != base or binding["source_commit"] != source
            or type(binding["old_state_codec"]) is not int or binding["old_state_codec"] < 1
            or type(binding["new_state_codec"]) is not int
            or binding["new_state_codec"] != binding["old_state_codec"] + 1):
        raise ValueError("codec proof requires the exact approved single header advance")
    return binding


def key(root, base, source, binding, workflow=None):
    tooling = SCRIPTS.parent
    workflow = workflow or legacy.git(tooling, "rev-parse", "HEAD")
    if not re.fullmatch(r"[0-9a-f]{40}", workflow):
        raise ValueError("codec proof requires an immutable workflow")
    legacy.git(tooling, "merge-base", "--is-ancestor", workflow, "HEAD")
    tools = {}
    for name in TOOLS:
        path = SCRIPTS / name
        data = path.read_bytes()
        if (path.is_symlink() or sources.regular(tooling, workflow, "scripts/" + name) != data):
            raise ValueError("codec proof requires exact committed tooling: " + name)
        tools["scripts/" + name] = legacy.digest(data)
    return {"contract": PROOF_CONTRACT, "base_tree": legacy.git(root, "rev-parse", base + "^{tree}"),
            "source_tree": legacy.git(root, "rev-parse", source + "^{tree}"),
            "baseline_sha256": legacy.digest(legacy.blob(root, base, BASELINE)),
            "workflow_commit": workflow, "workflow_tree": legacy.git(tooling, "rev-parse", workflow + "^{tree}"),
            "tools": tools, "authority_digest": binding["authority_digest"],
            "normalization": normalization(binding)}


def boundary(root, base, source, binding):
    baseline = legacy.baseline_value(legacy.blob(root, base, BASELINE))
    current = legacy.baseline_value(sources.regular(root, source, BASELINE))
    if current != baseline:
        raise ValueError("codec source changed retained characterization commands, events or identities")
    case_paths = [path for case in baseline["cases"] for path in
                  (case["case"], str(Path(case["case"]).with_suffix(".check")))]
    sources.require_sources(root, base, source, case_paths, binding)
    return baseline, current


def prove(baseline, base, source, binding):
    """Pure recheck of all old native hashes and complete normalized snapshots."""
    legacy.baseline_value(legacy.encoded(baseline))
    for probe in (base, source):
        if (set(probe) != {"contract", "schema", "normalization", "hash_domains", "cases"}
                or probe["contract"] != PROBE_CONTRACT or type(probe["schema"]) is not int or probe["schema"] != 1
                or probe["normalization"] != {"cardpack_hash": "zero256", "state_codec_version": binding["old_state_codec"]}
                or probe["hash_domains"] != baseline["hash_domains"] or len(probe["cases"]) != 24):
            raise ValueError("codec probe changed schema, normalization, domains or case count")
    refreshed = json.loads(json.dumps(baseline))
    hashes = (*legacy.HASHES, "state_hash", "cardpack_hash", "ruleset_hash", "engine_build", "format_hash",
              "normalized_state_hash", "normalized_wire_state_sha256")
    fields = {*legacy.IDENTITY, *hashes, "normalized_wire_state_hex", "state_codec_version",
              "event_codec_version", "state_hash_profile"}
    for expected, old, new, result in zip(baseline["cases"], base["cases"], source["cases"], refreshed["cases"], strict=True):
        if {k: old.get(k) for k in legacy.CASE_KEYS} != expected:
            raise ValueError("accepted base does not reproduce retained baseline: " + expected["case"])
        for probe, codec in ((old, binding["old_state_codec"]), (new, binding["new_state_codec"])):
            if (set(probe) != fields or type(probe["state_codec_version"]) is not int
                    or probe["state_codec_version"] != codec
                    or type(probe["event_codec_version"]) is not int or probe["event_codec_version"] != binding["event_codec"]
                    or type(probe["state_hash_profile"]) is not int or probe["state_hash_profile"] != binding["hash_profile"]):
                raise ValueError("native codec/header tuple differs from retained authority")
            if any(not isinstance(probe[k], str) or not re.fullmatch(r"[0-9a-f]{64}", probe[k]) for k in hashes):
                raise ValueError("noncanonical native codec probe hash")
            wire = probe["normalized_wire_state_hex"]
            if (not isinstance(wire, str) or not re.fullmatch(r"(?:[0-9a-f]{2})+", wire)
                    or legacy.digest(bytes.fromhex(wire)) != probe["normalized_wire_state_sha256"]):
                raise ValueError("complete normalized snapshot bytes differ from their digest")
        for field in (*legacy.IDENTITY, "command_trace_hash", "event_chain_hash", "ruleset_hash", "engine_build",
                      "format_hash", "normalized_state_hash", "normalized_wire_state_hex"):
            if old[field] != new[field]:
                raise ValueError("codec transition changed old-state semantics in " + field + ": " + expected["case"])
    return refreshed


def changed_native_state_hashes(proof):
    return sum(
        old["state_hash"] != new["state_hash"]
        for old, new in zip(proof["base"]["cases"], proof["source"]["cases"], strict=True)
    )


@contextmanager
def diagnostic_tree(root, commit, output):
    parent = Path(tempfile.mkdtemp(prefix="codec-diagnostic-", dir=output))
    tree = parent / "worktree"
    legacy.git(root, "worktree", "add", "--detach", str(tree), commit)
    path = tree / legacy.CHARACTERIZATION
    original = path.read_bytes()
    instrumented = original + b"\n" + TEMPLATE.read_bytes()
    try:
        path.write_bytes(instrumented)
        yield tree
    finally:
        if path.is_symlink() or path.read_bytes() != instrumented:
            raise ValueError("codec diagnostic changed its trusted source; retained: " + str(tree))
        path.write_bytes(original)
        if legacy.git(tree, "status", "--porcelain"):
            raise ValueError("codec diagnostic changed unexpected paths; retained: " + str(tree))
        legacy.git(root, "worktree", "remove", str(tree))
        parent.rmdir()


def probe(root, commit, output, label, binding):
    destination = output / f"{label}-probe.json"
    environment = verification_environment()
    environment.pop("VIZIER_UPDATE_CARD_SCALE_BEHAVIOR", None)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    environment["CARGO_TARGET_DIR"] = str((target if target.is_absolute() else root / target).resolve())
    environment.update(VIZIER_CARD_CODEC_PROBE_OUTPUT=str(destination.resolve()),
                       VIZIER_CARD_CODEC_COMMON=str(binding["old_state_codec"]),
                       VIZIER_CARD_CODEC_EXPECTED=str(binding["old_state_codec" if label == "base" else "new_state_codec"]))
    with diagnostic_tree(root, commit, output) as tree:
        with (output / f"{label}-probe.log").open("xb") as log:
            bounded_run(("cargo", "test", "--locked", "-p", "vizier-compliance", "--all-features", "--lib",
                         "characterization_tests::card_agent_codec_transition_probe", "--", "--exact"),
                        cwd=tree, env=environment, check=True, stdout=log, stderr=subprocess.STDOUT)
    if destination.is_symlink() or not destination.is_file():
        raise ValueError("codec diagnostic output is not a regular file")
    return json.loads(destination.read_bytes())


def refresh(root, output, *, base_commit, authority, source_commit=None, cache_root=None):
    root, output = root.resolve(), output.resolve()
    base = legacy.git(root, "rev-parse", base_commit + "^{commit}")
    source = legacy.git(root, "rev-parse", (source_commit or "HEAD") + "^{commit}")
    binding = require_binding(authority, root, base, source)
    if legacy.git(root, "rev-parse", "HEAD") != source or legacy.git(root, "status", "--porcelain"):
        raise ValueError("codec proof requires a clean exact source commit")
    baseline, current = boundary(root, base, source, binding)
    proof_key = key(root, base, source, binding)
    cache_key = legacy.digest(legacy.encoded(proof_key))
    if cache_root is None:
        cache_root = Path(legacy.git(root, "rev-parse", "--path-format=absolute", "--git-common-dir")) / "card-codec-transition-proof-cache"
    cache_root.mkdir(parents=True, exist_ok=True)
    output.mkdir(parents=True, exist_ok=False)
    cache = cache_root / (cache_key + ".json")
    with exclusive_check_lock(cache_root / (cache_key + ".lock")):
        cached = cache.exists()
        if cached:
            if cache.is_symlink() or not cache.is_file():
                raise ValueError("codec proof cache is not a regular file")
            proof = json.loads(cache.read_bytes())
            if proof.get("key") != proof_key:
                raise ValueError("codec cache identity differs")
        else:
            proof = {"key": proof_key, "base": probe(root, base, output, "base", binding),
                     "source": probe(root, source, output, "source", binding)}
        refreshed = prove(baseline, proof["base"], proof["source"], binding)
        if current != baseline:
            raise ValueError("codec source changed the retained behavior baseline")
        if not cached:
            with cache.open("xb") as handle:
                handle.write(legacy.encoded(proof))
    for label in ("base", "source"):
        path = output / f"{label}-probe.json"
        if not path.exists():
            path.write_bytes(legacy.encoded(proof[label]))
    proof_path = output / "paired-proof.json"
    proof_path.write_bytes(legacy.encoded(proof))
    if (require_binding(authority, root, base, source) != binding
            or legacy.git(root, "rev-parse", "HEAD") != source or legacy.git(root, "status", "--porcelain")):
        raise ValueError("codec authority/source changed during native proof")
    path = root / BASELINE
    if path.is_symlink() or path.stat().st_mode & 0o111:
        raise ValueError("codec baseline must be a non-executable regular file")
    changed = changed_native_state_hashes(proof)
    record = {"contract": CONTRACT, "status": "proven", "base_commit": base, "source_commit": source,
              "cache_key": cache_key, "cache_hit": cached, "changed_state_hashes": changed,
              "authority": binding, "normalization": normalization(binding), "proof": reports.describe(proof_path),
              "base_probe": reports.describe(output / "base-probe.json"), "source_probe": reports.describe(output / "source-probe.json"),
              "baseline_sha256": legacy.digest(path.read_bytes())}
    record_path = output / "characterization-refresh.json"
    record_path.write_bytes(legacy.encoded(record))
    return {**record, "record": reports.describe(record_path)}


def require_refresh(root, record, *, authority=None):
    if not record or record.get("contract") != CONTRACT or record.get("status") != "proven":
        raise ValueError("codec baseline refresh requires its explicit proof contract")
    base, source = record["base_commit"], record["source_commit"]
    binding = require_binding(authority, root, base, source)
    if record.get("authority") != binding or record.get("normalization") != normalization(binding):
        raise ValueError("codec refresh authority or normalization changed")
    values = {}
    for role in ("proof", "base_probe", "source_probe"):
        artifact = record[role]
        if reports.describe(Path(artifact["path"])) != artifact:
            raise ValueError("retained codec proof evidence changed")
        values[role] = json.loads(Path(artifact["path"]).read_bytes())
    proof = values["proof"]
    if (proof["key"] != key(root, base, source, binding, proof["key"]["workflow_commit"])
            or legacy.digest(legacy.encoded(proof["key"])) != record["cache_key"]
            or proof["base"] != values["base_probe"] or proof["source"] != values["source_probe"]):
        raise ValueError("codec proof does not match its exact source, authority and exporter")
    baseline, current = boundary(root, base, source, binding)
    expected = prove(baseline, proof["base"], proof["source"], binding)
    changed = changed_native_state_hashes(proof)
    if type(record.get("cache_hit")) is not bool or type(record.get("changed_state_hashes")) is not int or record["changed_state_hashes"] != changed:
        raise ValueError("codec refresh changed its native result accounting")
    paths = set()
    for args in (("diff", "--name-only", source, "HEAD", "--"), ("diff", "--name-only", source, "--"),
                 ("diff", "--cached", "--name-only", source, "--"), ("ls-files", "--others", "--exclude-standard")):
        paths.update(legacy.git(root, *args).splitlines())
    if paths - {BASELINE}:
        raise ValueError("codec characterization proof is stale for the current source tree")
    path = root / BASELINE
    if (path.is_symlink() or path.stat().st_mode & 0o111 or json.loads(path.read_bytes()) != expected
            or legacy.digest(path.read_bytes()) != record["baseline_sha256"]):
        raise ValueError("publisher changed the proven codec characterization refresh")


retained_artifacts = legacy.retained_artifacts
