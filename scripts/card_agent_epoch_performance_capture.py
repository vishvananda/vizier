"""Trusted metered ptap capture; exact source, fresh build, immutable artifacts."""
from contextlib import ExitStack, closing
import json
import importlib.util
import math
from pathlib import Path
import platform
import re
import secrets
import shutil
import subprocess
import sys

import card_agent_epoch_performance as flow
import card_agent_fleet_resources as fleet
import card_agent_reports as reports
import card_agent_store as store
from card_agent_cache_cleanup import record_slot_use
from card_agent_process import bounded_run, observe_groups, OperationalFailure
from card_agent_resources import exclusive_check_lock, require_capacity, verification_environment
from card_agent_semantic_gate import git
from card_agent_review import digest
import supported_pack

CONTRACT = "card-epoch-performance-capture-v1"
SCRIPTS = Path(__file__).resolve().parent
TOOLS = ("card_agent_epoch_performance_capture.py", "card_agent_epoch_performance.py", "runtime_performance.py", "check-card-scale-architecture.py")
# The one file that commits to every row of the supported pack.
PACK_INPUT = (f"{supported_pack.DIRECTORY}/{supported_pack.DESCRIPTOR}" if supported_pack.is_release()
              else supported_pack.ARTIFACT)
INPUTS = ("Cargo.lock", "policy/compatibility-versions.json", PACK_INPUT,
          "crates/vizier-magic/src/performance/payment_tap.rs", "crates/vizier-magic/src/performance/p32.rs")
BUILD = ["cargo", "build", "--locked", "--release", "-p", "vizier-magic", "--features", "runtime-profiling", "--bin", "runtime_perf"]


def version_tuple(root):
    spec = importlib.util.spec_from_file_location("performance_version_inventory", SCRIPTS / "check-card-scale-architecture.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    declarations = {(value["path"], value["constant"]): value["value"] for value in module.version_inventory(root)}
    boundaries = json.loads((root / "policy/compatibility-versions.json").read_text())["boundaries"]
    return {entry["id"]: {"path": entry["path"], "constant": entry["constant"],
        "value": declarations[(entry["path"], entry["constant"])],
        "source_sha256": store.sha256(root / entry["path"])} for entry in boundaries}


def read_descriptor(value):
    path = Path(value["path"])
    if reports.describe(path) != value:
        raise ValueError("retained performance artifact changed")
    return path


def verify(record):
    if record.get("contract") != CONTRACT:
        raise ValueError("unsupported performance capture")
    classification = record["classification"]
    report = json.loads(read_descriptor(record["artifacts"]["report"]).read_text())
    for descriptor in record["artifacts"].values():
        read_descriptor(descriptor)
    source = {"revision": classification["target"], "dirty": False}
    if (record["source"] != {**source, "tree": classification["tree"]}
            or report.get("source") != source or report.get("schema") != 1
            or report.get("artifact", {}).get("executable_sha256") != record["artifacts"]["executable"]["sha256"]
            or report["artifact"].get("executable") != record["artifacts"]["executable"]["path"]
            or report["artifact"].get("profile") != "release"
            or report["artifact"].get("instrumentation") != "runtime-profiling"
            or report.get("measurement_driver_sha256") != record["tools"]["runtime_performance.py"]
            or record["build_argv"] != BUILD or record["fresh_target"] is not True
            or record["workload"] != "ptap" or not record["machine"]["rustc"]):
        raise ValueError("performance report is not the exact clean freshly built integrated target")
    if set(record["inputs"]) != set(INPUTS) or not record.get("version_tuple"):
        raise ValueError("performance input/version provenance is incomplete")
    measured = report.get("workloads", {}).get("payment_tap", {})
    if (measured.get("checked_production_equivalent") is not True
            or any(type(measured.get(k)) is not int or measured[k] <= 0
                   for k in ("sources", "selected_sources", "expired_tap_effects", "irrelevant_effects", "samples"))
            or measured.get("transition", {}).get("samples") != measured["samples"]
            or not measured.get("counters") or not report.get("process_counters")
            or not report.get("machine", {}).get("rustc")):
        raise ValueError("performance report lacks input counts, samples, counters or checked-production equivalence")
    summary = measured["transition"]
    durations = ("minimum_ns", "p50_ns", "p95_ns", "p99_ns", "maximum_ns")
    if (any(type(summary.get(key)) is not int or summary[key] < 0
            for key in (*durations, "median_absolute_deviation_ns"))
            or [summary[key] for key in durations] != sorted(summary[key] for key in durations)):
        raise ValueError("performance report lacks its complete ordered timing summary")
    counters = measured["counters"]
    if any(type(counters.get(key)) is not int or counters[key] < 0 for key in
           ("payment_searches", "payment_sources", "payment_limit_exhaustions", "proposal_queries",
            "proposal_tap_state_queries", "proposal_index_builds", "proposal_index_effects_scanned",
            "proposal_index_candidates", "proposal_full_scan_effects")):
        raise ValueError("performance report lacks native payment/tap counters")
    process = report["process_counters"]
    if (process.get("schema") != 1 or not process.get("tool") or any(
            type(process.get(key)) not in (int, float) or not math.isfinite(process[key]) or process[key] < 0
            for key in ("real_seconds", "user_seconds", "system_seconds", "maximum_resident_set_size_bytes"))):
        raise ValueError("performance report lacks complete process counters")
    return report


def tooling(workflow):
    if (not isinstance(workflow, str) or not re.fullmatch(r"[0-9a-f]{40}", workflow)
            or git(SCRIPTS.parent, "rev-parse", "HEAD") != workflow):
        raise ValueError("capture requires its exact current executor HEAD")
    if git(SCRIPTS.parent, "status", "--porcelain", "--untracked-files=no", "--", "scripts"):
        raise ValueError("capture requires clean tracked executor scripts and shared helpers")
    result = {}
    for name in TOOLS:
        path = SCRIPTS / name
        blob = subprocess.check_output(["git", "show", workflow + ":scripts/" + name], cwd=SCRIPTS.parent)
        if path.is_symlink() or path.read_bytes() != blob:
            raise ValueError("capture requires exact committed trusted tooling: " + name)
        result[name] = store.sha256(path)
    return result


def measure(repo, output, classification, *, workflow, tools, boundary_digest, reservation, observations):
    """Private shared core; caller must own its checked validator/integration lock."""
    output.mkdir(parents=True, exist_ok=False)
    worktree, target = output / "source", output / "build-target"
    with ExitStack() as stack:
        require_capacity(repo, output)
        bounded_run(["git", "worktree", "add", "--detach", str(worktree), classification["target"]], cwd=repo, check=True)
        target.mkdir()  # Fresh: no shared stale executable can acquire this source label.
        stack.enter_context(exclusive_check_lock(target / ".card-agent-check.lock"))
        environment = verification_environment()
        # No caller-provided compiler wrapper, flags, fixture override or Cargo configuration.
        environment = {k: v for k, v in environment.items() if k in
            {"PATH", "HOME", "TMPDIR", "CARGO_HOME", "RUSTUP_HOME", "CARGO_BUILD_JOBS", "CARGO_INCREMENTAL"}}
        environment.update(CARGO_TARGET_DIR=str(target), PYTHONDONTWRITEBYTECODE="1")
        source = {"revision": git(worktree, "rev-parse", "HEAD"), "tree": git(worktree, "rev-parse", "HEAD^{tree}"),
                  "dirty": bool(git(worktree, "status", "--porcelain"))}
        if source != {"revision": classification["target"], "tree": classification["tree"], "dirty": False}:
            raise ValueError("capture source differs from frozen target")
        inputs = {name: store.sha256(worktree / name) for name in INPUTS}
        versions = version_tuple(worktree)
        with (output / "build.log").open("x") as log:
            bounded_run(BUILD, cwd=worktree, env=environment, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=7200)
        executable = output / "runtime_perf"
        shutil.copy2(target / "release/runtime_perf", executable)
        executable.chmod(0o555)
        executable_before = reports.describe(executable)
        command = [sys.executable, str(SCRIPTS / "runtime_performance.py"), "--source-root", str(worktree),
            "--binary", str(executable), "--quick", "--enforce-budgets", "--workload", "ptap",
            "--output", str(output / "performance-ptap.json")]
        with (output / "measurement.log").open("x") as log:
            bounded_run(command, cwd=worktree, env=environment, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=1800)
        if (reports.describe(executable) != executable_before or git(worktree, "status", "--porcelain")
                or git(worktree, "rev-parse", "HEAD") != classification["target"]
                or tooling(workflow) != tools):
            raise ValueError("performance source, tooling or executable changed during measurement")
        artifacts = {"executable": executable_before, "build_log": reports.describe(output / "build.log"),
            "measurement_log": reports.describe(output / "measurement.log"),
            "report": reports.describe(output / "performance-ptap.json")}
        measured = json.loads((output / "performance-ptap.json").read_text())
        record = {"contract": CONTRACT, "classification": classification, "boundary_digest": boundary_digest,
            "source": source, "inputs": inputs, "version_tuple": versions, "tools": tools, "workflow": workflow,
            "build_argv": BUILD, "measurement_argv": command, "build_environment": environment,
            "fresh_target": True, "machine": measured["machine"], "artifacts": artifacts, "workload": "ptap",
            "reservation": reservation}
        verify(record)
        path = output / "capture.json"
        with path.open("x") as stream:
            stream.write(store.canonical_json(record))
    # All build/cache locks have drained; only these freshly created,
    # exact owned directories may be removed. Retained binary is outside.
    if any(o.get("stopped") is not True for o in observations):
        raise ValueError("capture cleanup requires stopped bounded child groups")
    if worktree.is_symlink() or target.is_symlink() or worktree.parent != output or target.parent != output:
        raise ValueError("capture cleanup lost exact temporary directory ownership")
    bounded_run(["git", "worktree", "remove", str(worktree)], cwd=repo, check=True)
    shutil.rmtree(target)
    return record, path


def capture(database, epoch_id, review_id, repo, output, classification, *, authority, lane_id,
            generation, workflow, slot):
    """Capture only. A subsequent checked authorization issues the one new review."""
    repo, output, slot = Path(repo).resolve(), Path(output).resolve(), Path(slot).resolve()
    if not slot.is_dir() or output.exists() or output.is_relative_to(repo) or output.is_relative_to(slot):
        raise ValueError("capture needs an existing validator slot and fresh retained directory outside source/cache")
    tools = tooling(workflow)
    scope = {"authority": authority, "lane_id": lane_id, "generation": generation}
    token = "epoch-performance-" + secrets.token_hex(16)
    owner = {"stage": "epoch-performance:" + epoch_id, "attempt": token, "host": platform.node(), "executor": workflow}
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        state = flow.boundary(db, epoch_id, review_id, scope, paused=True)
        flow.classify(classification, state)
        if flow.ticket(db, epoch_id):
            raise ValueError("performance review allowance already issued")
        fleet.reserve(db, token, owner, {"validator": 1}, authority=authority)
        store.record_event(db, "epoch", epoch_id, "epoch-performance-capture-started",
            {"token": token, "owner": owner, "classification_digest": digest(classification),
             "boundary_digest": state["boundary_digest"], "output": str(output)})
    error = None
    with observe_groups() as observations:
        try:
            with ExitStack() as stack:
                stack.enter_context(exclusive_check_lock(slot / "slot.lock"))
                stack.enter_context(record_slot_use(slot))
                require_capacity(repo, output, slot)
                record, path = measure(repo, output, classification, workflow=workflow, tools=tools,
                    boundary_digest=state["boundary_digest"], reservation={"token": token, "owner": owner},
                    observations=observations)
            with closing(store.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                if flow.boundary(db, epoch_id, review_id, scope, paused=True) != state:
                    raise ValueError("performance boundary changed during capture")
                reports.register(db, list(record["artifacts"].values()))
                checksum = store.register_artifact(db, path, "application/json")
                store.record_event(db, "epoch", epoch_id, flow.CAPTURE,
                    {"digest": checksum, "classification_digest": digest(classification), "boundary_digest": state["boundary_digest"]})
                store.record_event(db, "epoch", epoch_id, "epoch-performance-temporary-cleaned",
                    {"token": token, "worktree": str(output / "source"), "target": str(output / "build-target"),
                     "capture_digest": checksum})
            return {"status": "captured", "capture_digest": checksum, "path": str(path)}
        except BaseException as caught:
            error = caught
            raise
        finally:
            uncertain = (isinstance(error, (OperationalFailure, OSError, KeyboardInterrupt, SystemExit))
                         or any(o.get("stopped") is not True for o in observations))
            proof = {"stopped": not uncertain, "evidence": store.canonical_json(
                {"groups": observations, "no_bounded_child_started": not observations, "error": str(error) if error else None})}
            with closing(store.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                if not uncertain:
                    fleet.release(db, token, owner, proof)
                store.record_event(db, "epoch", epoch_id, "epoch-performance-resource-retained" if uncertain else
                    "epoch-performance-resource-released", {"token": token, "owner": owner, "quiescence": proof})
                if error:
                    store.record_event(db, "epoch", epoch_id, "epoch-performance-cleanup-pending",
                        {"token": token, "output": str(output), "error": str(error)[:1500],
                         "scope": "Retain artifacts; inspect exact source/build-target ownership and quiescence before cleanup."})
