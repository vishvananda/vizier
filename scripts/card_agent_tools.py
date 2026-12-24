#!/usr/bin/env python3
"""Bounded inspection and validation tools for one isolated card job."""

from __future__ import annotations

from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
from contextlib import ExitStack, contextmanager, nullcontext
from datetime import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import card_agent_draft as draft

import card_agent_contract as contract
import card_agent_serialized_admission as serialized
import card_agent_check_status as check_status
import card_agent_canonical_sources as canonical_sources
import card_derived
import supported_pack
from card_agent_case_evidence import check_assigned_cases
import card_agent_foundation_evidence as foundation_evidence
import card_agent_foundation_family as foundation_family
import card_agent_foundation_template as foundation_template
import card_agent_foundation_selection as foundation_selection
from card_agent_context import build_implementation_context
from card_agent_evidence import check_exact_rust_tests, run_package_tests
import card_agent_gate_bench_keys as gate_bench_keys
import card_agent_gate_characterization as gate_characterization
from card_agent_process import (OperationalFailure, OPERATIONAL_EXIT, bounded_run, stage_timeout, stop_requested,
                                stop_signals)
from card_agent_paths import ROOT
from card_agent_resources import build_environment, check_environment, exclusive_check_lock


MAX_OUTPUT_LINES = 180
MAX_AGENT_CHECKS = 3
MAX_FOCUSED_TESTS = 8
# Exit gates never spend a candidate check. They have their own ceiling.
MAX_GATE_RUNS = 6
# An open-grant editor builds engine support, so gate findings routinely need
# another round; three checks parked both first capability packets unfinished.
# Case runs had shared the focused-test budget: two reviews on 2026-09-20 spent it iterating on their cases and
# returned needs_review with Rust tests still to rerun. Running a case is the cheapest check there is.
MAX_CASE_RUNS = 8
# Measured over 30 reviews on 2026-09-20/21: checks peaked at 10 of 12 and never ran out, while gate runs and
# case runs both hit their ceiling and ended attempts that had finished the work.
OPEN_BUDGETS = {"candidate_checks": 12, "focused_tests": 24, "case_runs": 28, "gate_runs": 20}
MAX_OPEN_TEST_FILTERS = 24
# A frozen integration batch holds at most 128 packets (card_agent_optimistic.MAX_BATCH_PACKETS, 16 until the
# whole-backlog batches of 2026-10-21). Every packet receives the complete pending-case prefix, so the grouped
# packet-union check can validate cross-set ownership, and the promotions of every packet planned under its set.
# A native class packet may hold 16 cards and 96 set cases (card_agent_contract.CLASS_*), so a batch of them
# bounds both; until 2026-09-24, when class packets grew from four cards, these were 64 cases and 32 cards.
BATCH_PACKETS = 128
MAX_COHORT_PENDING_SET_CASES = BATCH_PACKETS * contract.CLASS_SET_CASES
MAX_COHORT_PROMOTIONS = BATCH_PACKETS * contract.CLASS_CARDS
# The independent validator's clippy scope for each job kind: the lane
# validator lints the compiler crates for a compiler cluster, and a typed
# foundation's fast gate lints the whole workspace. Every other package the
# diff touches is linted in the same form, whatever the job kind or grant.
VALIDATOR_LINT = {
    "compiler-cluster": ("vizier-content-magic", "vizier-content-magic-compiler"),
    "typed-foundation": "workspace",
}
WORKSPACE_CONFIG = frozenset({
    "Cargo.toml", "Cargo.lock", "clippy.toml", "rust-toolchain.toml", "rustfmt.toml", ".cargo/config.toml",
})
LINT_TARGET = "verify-checks"
# Adapter processes a check or case-run shares its cases over; the packet union runs four too. Each case runs
# alone on its own process clock, so this changes wall time only.
CASE_JOBS = 4
# The runner's per-case timeout is a liveness guard, not a performance budget: the CPU budget is the
# runner's own (CASE_TARGET_SECONDS in its cli). At load 90 to 120 on alpha on 2026-10-17, debug-adapter
# cases that finish in well under two CPU seconds outlasted the runner's 30 s default even on its one-shot
# rerun, and each timeout spent one of a conversion packet's three attempts. Three minutes still reports
# a hang. The increment gate reads the same variable and default.
CASE_TIMEOUT_VARIABLE = "VIZIER_CARD_CASE_TIMEOUT_SECONDS"
DEFAULT_CASE_TIMEOUT_SECONDS = 180
MAX_CASE_TIMEOUT_SECONDS = 7200
# The corpus run is one stage whose length grows with the corpus, so the generic 1800 s stage deadline does not fit
# it. On 2026-10-29 the editor's check of migration-template-unit-4e3233c1 ran all 16,940 cases within it, and the
# native review of the same candidate, at load 35 to 50 on alpha, did not, so the review failed on no fault. The
# per-case timeout above still reports a hung case.
CORPUS_STAGE_SECONDS = 3600
INCREMENT_GATE = Path(__file__).resolve().with_name("check-card-increment.sh")
NEW_FILE_WHITESPACE = Path(__file__).resolve().with_name("card_agent_new_file_whitespace.py")
STALE_MIDDLE_TIER_FAILURE = (
    "architecture debt: middle-tier census is stale; run "
    "scripts/check-card-scale-architecture.py refresh-census"
)
UNKNOWN_CENSUS_VARIANT = "architecture debt: middle-tier census: census names unknown "
READ_ROOTS = ("compliance", "crates", "design", "fixtures", "scripts")
OWNER_ROOTS = (
    "crates/vizier-content-magic-compiler/src",
    "crates/vizier-content-magic/src/artifact.rs",
    "crates/vizier-content-magic/src/artifact",
    "crates/vizier-content-magic/src/hash_program_ir.rs",
    "crates/vizier-content-magic/src/rules_text",
    "crates/vizier-magic/src",
    "crates/vizier-rules/src",
    "compliance/cases/foundation",
)


def main() -> int:
    raw = sys.argv[1:]
    if not raw:
        print_help()
        return 0
    job_path = None
    if raw[0] == "--job":
        if len(raw) < 3:
            raise ValueError("--job requires JOB and COMMAND")
        job_path = raw[1]
        raw = raw[2:]
    command, *arguments = raw
    if command in {"--help", "-h", "help"}:
        print_help()
        return 0
    check_status.require_attempt_state()
    commands = {
        "task": lambda: show_task(job),
        "context": lambda: show_context(root, job, arguments),
        "map": lambda: show_map(job, arguments),
        "owners": lambda: show_owners(root, job, arguments),
        "result-template": lambda: guarded_result_template(root, job, arguments),
        "result-check": lambda: result_check(root, job, arguments),
        "read": lambda: read_file(root, job, arguments),
        "search": lambda: search_files(root, job, arguments),
        "locate": lambda: locate_files(root, job, arguments),
        "case-check": lambda: case_check_job(root, job, arguments),
        "foundation-cases": lambda: print(json.dumps(foundation_selection.select(root,job,arguments),indent=2)),
        "format": lambda: format_job(root, job, arguments),
        "test": lambda: test_job(root, job, arguments),
        "case-run": lambda: case_run_job(root, job, arguments),
        "discovery-replay": lambda: discovery_replay_job(root, job, arguments),
        "migration-context": lambda: migration_context_job(root, job, arguments),
        "migration-check": lambda: migration_check_job(root, job, arguments),
        "template-check": lambda: template_check_job(root, job, arguments),
        "check": lambda: check_job(root, job, arguments),
        "gates": lambda: gates_job(root, job, arguments),
        "check-status": lambda: show_check_status(root, job, arguments),
        "audit": lambda: audit_job(root, job, arguments),
        "candidate-audit": lambda: candidate_audit_job(root, job, arguments),
        "abandon": lambda: abandon_job(root, job, arguments),
        "clean": lambda: clean_job(root, job, arguments),
        "draft-notes": lambda: show_draft_notes(job, arguments),
    }
    action = commands.get(command)
    if action is None:
        raise ValueError(f"unknown command {command!r}; run with --help")
    if arguments in (["--help"], ["-h"]):
        print_help()
        return 0
    root = repository_root()
    job = load_job(job_path)
    action()
    return 0


def print_help() -> None:
    print(
        """Vizier isolated card-agent tools

Run commands serially from the assigned worktree.
Use --help or -h alone, or COMMAND --help. Help never runs a command or spends a check.

  task
      Print the exact assignment, Oracle facts, path grant, case IDs, and this
      attempt's own check, test and gate budget with what remains.
  context
      Print bounded granted-owner excerpts and deterministically chosen case examples.
  map [TERM]
      Print the job's bounded semantic cluster, claims, and named examples.
  owners
      Locate likely compiler, typed, runtime, rules-text, codec, and test owners.
  result-template DECISION
      Print a job-specific terminal JSON skeleton to fill and return.
      completed requires a current passing scoped check, not merely an audit.
  result-check FILE
      Validate your filled terminal JSON exactly as the runner will, before
      returning it: clip only an overlong summary or reason, check the result
      contract, and for completed require a current passing check and gates
      and a passing audit; for any other decision require a clean worktree.
      Write FILE outside the worktree (for example under /tmp), or pass - for
      standard input. Prints the exact JSON object to return.
  read FILE START [LINES]
      Read up to 160 numbered lines; larger requests are clamped.
  search REGEX PATH...
      Search up to eight approved files or directories and print bounded context.
  locate [REGEX] [PATH...]
      Find relevant names and contents under approved read paths. With no
      arguments, derive terms from the assigned cluster.
  case-check
      Parse the corpus and require each assigned case to instantiate its catalog card.
  foundation-cases ORACLE_ID CASE_ID [CASE_ID...]
      Select existing paired foundation proof for one assigned card. Changes only
      foundation_cases in its granted support shard; grants and status stay fixed.
      This is not test approval. check runs the links and generates promotion evidence.
  format
      Format only edited, granted Rust files with the correct Cargo edition.
      Does not spend a check; check also runs this editor preflight automatically.
  discovery-replay
      A discovery fix only: build this worktree's PlayerView discovery runner and
      replay every frozen occurrence in the job's manifest. Prints each case's
      verdict; run it before and after the repair. Spends no check.
  migration-context
      A migration only: print its unit, its exemplars as printed, and their
      hand-written cases with the rules each covers; for a text form, the
      clauses the form reads and the files that name it; for a definition,
      the group's variants with their signatures, consumers and the files
      naming them, the generic owner and the proof's scope. Spends no check.
  migration-check
      A migration only: run its acceptance without spending a check. A text
      form compiles the whole supported pack with this tree and requires the
      base pack's identical catalog and no clause still read with the form;
      a template unit runs template-check's acceptance; a definition runs
      its fold predictor (the moved variants are gone, nothing names them,
      no serialized-boundary path or case changed), the supported pack's
      identical catalog and per-card evidence hashes, and the paired
      full-state proof of its consumers' cases, natively and through
      PlayerView, against the base tree.
  case-run [EXACT_CASE_ID...]
      Execute the assigned card cases, or 1-8 exact declared cases, against the
      engine. At most eight runs (twenty-eight on an open grant), including
      failed runs. Earns no check
      credit and promotes nothing; use it to fix case failures before check.
  template-check
      Family foundation of a keyword a class template can express: run each
      template of the family as written (it must pass), without the keyword
      on its generic subject (it must fail) and with each keyword its
      contract claims compatible on that subject (it must pass), every
      other template that claims your keyword compatible with it on its
      subject (it must pass), and every exemplar the class covers in the
      template's place (it must pass). check runs the same exit condition;
      this spends a case run, not a check. On a template-unit migration it
      runs the migration's acceptance: the template is registered, every
      exemplar is covered, the exit condition above passes with the exemplars,
      and their hand cases' rules are covered by their generated cases.
  test [PACKAGE::EXACT_TEST...]
      Run all declared Rust tests, or an exact declared subset, while editing.
      An open-grant job may also name tests it wrote (PACKAGE::module::test).
      At most eight passes (twenty-four on an open grant); reports all test
      failures without consuming check.
      Does not generate shards or establish candidate/production approval.
  check
      Run only the declared route-aware tests, cases, rendering, and shards.
      Every card needs relevant foundation case IDs in its support shard;
      these existing cases are run too. If none fits, write the foundation
      case when your grant allows it; otherwise return needs_foundation.
      A tree that changes a serialized format (the MTG wire crate, proto/,
      the state codec, the compatibility ledgers) the job does not claim is
      refused before a check is spent: return needs_foundation naming the
      family the refusal names. A tree under a claimed boundary must move
      the version constants the claim implies by one, each with an appended
      policy/version-migrations.json record, and move no other; `task`
      prints the obligations.
      At most three checks (twelve on an open grant); `task` prints what
      this attempt has left.
  gates [--lint]
      Run the validator's exit gates on the current tree: the Rust structure
      check, clippy in the validator's form for this job and every Rust
      package the diff touches, and those packages' tests with the accepted
      test inventory and the gate's per-test time limit. Formats edited Rust
      first. Never spends a check (at most six runs, twenty on an open grant).
      Every stage runs, so one pass reports every finding. Completed needs a
      pass. Run it before check, because a later fix makes check stale, and
      again after the last check, because check regenerates evidence.
      A cold build can take many minutes; give the command a long timeout.
      `--lint` runs only the structure check and clippy, which answer in about
      a minute because they compile no test target. It spends no gate run and
      records no pass: iterate with it, and spend a full run once the tests
      can pass.
  check-status
      Read the last check's and gates' pass/fail/running status, stage and
      bounded error tail without spending anything. Any later edit makes a pass stale.
  audit
      Check the base, path/claim grant, required layers and diff, the
      characterization proof-source fence, and whitespace in new files too.
  candidate-audit
      Repeat the authority audit after the executor has created a candidate.
  abandon
      Retain an unverified draft when safe, then restore only granted edits
      in this disposable attempt before returning a non-completed result.
  clean
      Confirm a non-completed attempt restored its exact base and has no edits.
  draft-notes
      Read bounded prior failure notes for an authorized, unverified draft.
      The notes are the parent attempt's; the budget printed beside them is
      yours, and a budget the parent exhausted does not bind you.
"""
    )


def repository_root() -> Path:
    result = run(("git", "rev-parse", "--show-toplevel"), Path.cwd())
    return Path(result.stdout.strip()).resolve()


def load_job(explicit: str | None = None) -> dict:
    path = explicit or os.environ.get("VIZIER_CARD_AGENT_JOB", "")
    if not path:
        raise ValueError("VIZIER_CARD_AGENT_JOB is required")
    value = json.loads(Path(path).read_text(encoding="utf-8"))
    if value.get("schema_version") != 1 or value.get("job_kind") not in contract.JOB_KINDS:
        raise ValueError("card-agent-tools requires a supported card-edit job")
    if value.get("contract") not in {None, contract.JOB_CONTRACT}:
        raise ValueError("card-agent-tools received an unsupported job contract")
    return value


def show_task(job: dict) -> None:
    keys = (
        "job_id",
        "base_commit",
        "set_code",
        "job_kind",
        "route",
        "delivery_scope",
        "cluster",
        "capability_id",
        "contract_spec",
        "claims",
        "cards",
        "allowed_paths",
        "allowed_roots",
        "evidence",
        "dependencies",
        "discovery",
    )
    selected = {key: job[key] for key in keys if key in job}
    sets = job_sets(job)
    if len(sets) > 1:
        # A corpus-wide packet: each card's case, support shard and playtest evidence are in its own set.
        selected["card_sets"] = sets
    selected["budget"] = budget_report(job)
    print(json.dumps(selected, indent=2, ensure_ascii=False))
    if obligations := serialized.describe(job):
        print("Serialized boundary obligations (policy/serialized-boundaries.json):\n" + obligations)
    if job["job_kind"] != "investigation":
        print("Publication requires per-card foundation proof. Use foundation-cases ORACLE_ID CASE_ID... to select relevant existing cases before check, even when the assignment foundation_cases list is empty. If no existing case fits, write the missing foundation case when your grant allows it; otherwise missing proof means needs_foundation. A missing shard grant means needs_review. Result case_ids still lists the assignment's declared cases; the shard and check log record additional existing proof.")


def show_draft_notes(job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("draft-notes takes no arguments")
    job_path = os.environ.get("VIZIER_CARD_AGENT_JOB")
    if not job_path:
        raise ValueError("VIZIER_CARD_AGENT_JOB is required")
    path = Path(job_path).with_name("draft-notes.json")
    if not path.exists():
        print("No draft continuation in this attempt.")
        return
    value = json.loads(draft.read_bounded(path))
    notes = {key: entry["text"][-4096:] for key, entry in value["notes"].items()
             if key in {"result", "tool_state", "log"} and entry is not None}
    # The tails record why the parent stopped, which for an exhausted parent is
    # a spent counter and an instruction to stand down. Both read as current to
    # a forked session, so this attempt's own budget is reported beside them.
    print(json.dumps({"verification": "unverified", "parent_attempt_id": value["parent_attempt_id"],
                      "note_tails_are_the_parent_attempt": True,
                      "parent_budget_does_not_bind_this_attempt": True,
                      "this_attempt_budget": budget_report(job),
                      "note_tails": notes}, indent=2))


def show_context(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("context takes no arguments")
    if job["job_kind"] == "investigation":
        raise ValueError("read-only investigations receive context in their dossier")
    print(build_implementation_context(root, job), end="")


def show_map(job: dict, arguments: list[str]) -> None:
    if len(arguments) > 1:
        raise ValueError("map accepts at most one TERM")
    term = arguments[0].lower() if arguments else ""
    rows = [*job.get("semantic_hints", []), *job.get("examples", [])]
    cluster = job.get("cluster", {})
    rows.extend(cluster.get("semantic_fragments", []))
    rows.extend(cluster.get("likely_primitives", []))
    claims = job.get("claims", {})
    rows.extend(claims.get("semantic", []))
    rows.extend(claims.get("source_domains", []))
    selected = [row for row in rows if not term or term in row.lower()]
    if not selected:
        selected = rows
    write_bounded("\n".join(selected), 80)


def show_owners(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("owners takes no arguments")
    terms = discovery_terms(job)
    pattern = "|".join(re.escape(term) for term in terms)
    paths = [safe_path(root, job, value) for value in OWNER_ROOTS if (root / value).exists()]
    content = run(
        ("rg", "-l", "-i", "--", pattern, *(str(path) for path in paths)),
        root,
        (0, 1),
    ).stdout.splitlines()
    names = [
        str(path.relative_to(root))
        for base in paths
        for path in ([base] if base.is_file() else base.rglob("*"))
        if path.is_file() and any(term.lower() in path.name.lower() for term in terms)
    ]
    likely = sorted(
        set(names + [str(Path(value).resolve().relative_to(root)) for value in content]),
        key=lambda value: owner_path_rank(value, terms),
    )
    print("Likely owners for: " + ", ".join(terms))
    write_bounded("\n".join(likely), 48)
    print("\nIf the typed representation changes, inspect and own all of:")
    print("crates/vizier-content-magic/src/hash_program_ir.rs")
    print("crates/vizier-content-magic/src/artifact.rs and crates/vizier-content-magic/src/artifact/")
    print("crates/vizier-content-magic/src/rules_text/ (render and decode)")
    print("crates/vizier-rules/src/ruleset.rs")
    print("policy/compatibility-versions.json")
    print("policy/version-migrations.json")


def guarded_result_template(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments == ["completed"] and job["job_kind"] != "investigation":
        check_status.require_passed(root, job)
    show_result_template(job, arguments)


def show_check_status(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("check-status takes no arguments")
    result = check_status.status(root, job)
    gates = check_status.status(root, job, "gates")
    result["gates"] = {key: gates[key] for key in
                       ("status", "stage", "diagnostic", "stage_tail", "current_tree", "finished_at") if key in gates}
    print(json.dumps(result, indent=2, ensure_ascii=False))


MAX_RESULT_BYTES = 256 * 1024


def result_check(root: Path, job: dict, arguments: list[str]) -> None:
    """The runner's post-return result rules, run by the editor before it returns."""
    if len(arguments) != 1:
        raise ValueError("result-check requires FILE, or - for standard input")
    if arguments[0] == "-":
        data = sys.stdin.buffer.read(MAX_RESULT_BYTES + 1)
        if len(data) > MAX_RESULT_BYTES:
            raise ValueError("terminal result exceeds its size bound")
    else:
        path = Path(arguments[0]).expanduser()
        path = (path if path.is_absolute() else Path.cwd() / path).resolve()
        if path.is_relative_to(root.resolve()):
            raise ValueError("write the draft result outside the worktree, for example under /tmp; "
                             "a file inside the worktree is an edit the audit rejects")
        data = draft.read_bounded(path, MAX_RESULT_BYTES)
    value, clipped = contract.clip_narrative(json.loads(data), job)
    result = contract.parse_result(value, job)
    if job["job_kind"] == "investigation":
        audit_job(root, job, [])
    elif result["decision"] == "completed":
        unmet = check_status.exit_criteria(root, job)
        if unmet:
            raise ValueError("completed is not ready: " + "; ".join(unmet)
                             + ". Run check, then gates again, until both pass for the current tree; "
                               "otherwise abandon and return a blocked decision.")
        audit_job(root, job, [])
    else:
        clean_job(root, job, [])
    if clipped:
        print("result-check clipped " + ", ".join(sorted(clipped)) + " to the contract bound")
    if result["decision"] == "completed":
        # The run is rejected after it ends if a completed result leaves the
        # goal active, and the attempt is parked with no candidate however well
        # it went. This is the last thing the editor reads before returning, so
        # the reminder belongs here rather than in the assignment it read hours
        # ago. The helper cannot verify the goal itself: the editor's tool PATH
        # has no node, and the two backends track goals differently.
        print("result-check passed. If your harness gives you a goal to mark, mark it complete "
              "BEFORE you return: a completed result that leaves such a goal active is rejected "
              "once the run ends, and the attempt is parked without a candidate. Then return "
              "exactly this JSON object and nothing else:")
    else:
        print("result-check passed. Return exactly this JSON object and nothing else:")
    print(json.dumps(result, indent=2, ensure_ascii=False))


def show_result_template(job: dict, arguments: list[str]) -> None:
    if len(arguments) != 1:
        raise ValueError("result-template requires one DECISION")
    decision = arguments[0].replace("-", "_")
    common = {
        "contract": contract.RESULT_CONTRACT,
        "schema_version": 1,
        "job_id": job["job_id"],
        "decision": decision,
        "summary": "",
    }
    if job["job_kind"] == "investigation":
        if decision not in {"completed", "needs_review", "refused"}:
            raise ValueError("invalid investigation decision")
        value = {
            **common,
            "route": job["route"],
            "capability_id": "",
            "implementation_kind": "review-only"
            if decision != "completed"
            else "compiler-cluster"
            if job["route"] == "A"
            else "typed-foundation",
            "contract_spec": "",
            "existing_owner_paths": [],
            "source_domains": [f"review.{job['job_id'].replace('-', '.')}"],
            "proposed_changed_paths": [],
            "serialization": {key: False for key in sorted(contract.SERIALIZATION_KEYS)},
            "evidence": {
                "compiler_tests": [],
                "foundation_cases": [],
                "set_cases": [card["case_id"] for card in job["cards"]]
                if decision == "completed"
                else [],
                "roundtrip_tests": [],
                "runtime_tests": [],
                "performance_workloads": [],
            },
            "dependencies": [],
            "remaining_clauses": [],
            "reason": "",
        }
    else:
        if decision not in {"completed", "needs_foundation", "needs_review", "refused"}:
            raise ValueError("invalid implementation decision")
        completed = decision == "completed"
        value = {
            **common,
            "case_ids": job["evidence"]["foundation_cases"] + job["evidence"]["set_cases"]
            if completed
            else [],
            "test_filters": (
                job["evidence"]["compiler_tests"]
                + job["evidence"]["roundtrip_tests"]
                + job["evidence"]["runtime_tests"]
            )
            if completed
            else [],
            "changed_semantics": job["claims"]["semantic"] if completed else [],
            "changed_serialization": job["claims"]["serialized_boundaries"]
            if completed
            else [],
            "remaining_clauses": [],
            "commit_message": "Implement assigned Oracle cluster" if completed else "",
            "reason": "",
        }
    print(json.dumps(value, indent=2, ensure_ascii=False))


def read_file(root: Path, job: dict, arguments: list[str]) -> None:
    if len(arguments) not in {2, 3}:
        raise ValueError("read requires FILE START [LINES]")
    path = safe_file(root, job, arguments[0])
    start = bounded_int(arguments[1], 1, 1_000_000, "START")
    requested = bounded_int(arguments[2] if len(arguments) == 3 else "120", 1, 1_000_000, "LINES")
    # A tool call costs about 33 seconds of review wall clock whatever it returns, and the structure gate holds a
    # Rust file to 1500 lines, so a whole file is one call. At 160 lines reviewers paged the same file up to 41
    # times in one review.
    count = min(requested, 1600)
    lines = path.read_text(encoding="utf-8").splitlines()
    selected = lines[start - 1 : start - 1 + count]
    print("\n".join(f"{start + index}: {line}" for index, line in enumerate(selected)))


def search_files(root: Path, job: dict, arguments: list[str]) -> None:
    if not 2 <= len(arguments) <= 9:
        raise ValueError("search requires REGEX and one to eight files")
    pattern = checked_regex(arguments[0])
    paths = [safe_path(root, job, value) for value in arguments[1:]]
    result = run(("rg", "-n", "-C", "2", "--", pattern, *(str(p) for p in paths)), root, (0, 1))
    write_bounded(result.stdout, 96)


def locate_files(root: Path, job: dict, arguments: list[str]) -> None:
    if len(arguments) > 6:
        raise ValueError("locate accepts an optional REGEX and up to five paths")
    if arguments:
        pattern = checked_regex(arguments[0])
        requested = arguments[1:] or list(READ_ROOTS)
    else:
        pattern = "|".join(re.escape(term) for term in discovery_terms(job))
        requested = list(READ_ROOTS)
    paths = [safe_path(root, job, value) for value in requested]
    content = run(
        ("rg", "-l", "-i", "--", pattern, *(str(path) for path in paths)),
        root,
        (0, 1),
    ).stdout.splitlines()
    name_pattern = re.compile(pattern, re.IGNORECASE)
    names = [
        str(path.relative_to(root))
        for base in paths
        for path in ([base] if base.is_file() else base.rglob("*"))
        if path.is_file() and name_pattern.search(path.name)
    ]
    write_bounded("\n".join(sorted(set(names + content))), 32)


def check_job(root: Path, job: dict, arguments: list[str]) -> None:
    with check_status.track(root, job):
        check_job_with_lock(root, job, arguments)


def check_job_with_lock(root: Path, job: dict, arguments: list[str]) -> None:
    target = Path(check_environment(root).get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") != "1":
                format_job(root, job, arguments)
            check_job_locked(root, job, arguments)
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error


def format_job(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("format takes no arguments")
    from card_agent_format import format_changed
    check_status.note_stage("format edited Rust files")
    count = format_changed(root, job, changed_paths(root, job["base_commit"]))
    print(f"Formatted {count} edited Rust files; candidate-check budget unchanged")


def test_job(root: Path, job: dict, arguments: list[str]) -> None:
    if job.get("contract") != contract.JOB_CONTRACT or job["job_kind"] not in {
        "parsed-consumer", "compiler-cluster", "typed-foundation", *contract.CARDLESS_KINDS,
    }:
        raise ValueError("test requires a card implementation assignment")
    declared = declared_rust_tests(job)
    selected = list(dict.fromkeys(arguments or declared))
    if job.get("allowed_roots") and arguments:
        # An open-grant editor runs the tests it wrote beside the code it changed.
        from card_agent_rust_test import parse
        if len(selected) > MAX_OPEN_TEST_FILTERS:
            raise ValueError(f"test takes at most {MAX_OPEN_TEST_FILTERS} filters")
        for value in selected:
            parse(value)
        declared = declared + [value for value in selected if value not in declared]
    if not selected or not set(selected) <= set(declared):
        raise ValueError("test requires nonempty exact declared Rust evidence")
    environment = check_environment(root)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            claim_agent_budget("focused_tests", MAX_FOCUSED_TESTS, job)
            check_exact_rust_tests(root, selected, environment)
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error


CASE_ID = re.compile(r"(?:set\.[A-Z0-9]{3}|foundation)\.[a-z0-9_.-]+")


def discovery_replay_job(root: Path, job: dict, arguments: list[str]) -> None:
    """Replay a discovery fix's frozen occurrences through a runner built from this worktree.

    The runner is source-bound: it records HEAD, so its verdict names the commit it was built at even while
    the editor's repair is uncommitted. The frozen manifest and its cases live in the discovery intake on this
    host; each case keeps the pack it was found with."""
    if job["job_kind"] != contract.DISCOVERY_KIND:
        raise ValueError("discovery-replay belongs to a discovery fix assignment")
    if arguments:
        raise ValueError("discovery-replay takes no arguments")
    import card_agent_discovery_intake as discovery_intake
    import card_agent_discovery_run as discovery_run
    manifest = json.loads(discovery_intake.regular(Path(job["discovery"]["manifest"])).read_text())
    unsigned = {key: value for key, value in manifest.items() if key != "digest"}
    if (manifest.get("contract") != discovery_intake.CONTRACT or manifest.get("batch_id") != job["job_id"]
            or discovery_intake.digest(unsigned) != manifest.get("digest")):
        raise ValueError("the job's frozen discovery manifest is missing or changed")
    environment = check_environment(root)
    head = subprocess.check_output(("git", "-C", str(root), "rev-parse", "HEAD"), text=True).strip()
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    with exclusive_check_lock(target / ".card-agent-check.lock"):
        checked(("cargo", "build", "--locked", "-p", "vizier-magic", "--features", "compiler,performance-harness",
                 "--example", "player_view_discovery"), root, {**environment, "VIZIER_DISCOVERY_SOURCE": head})
    runner = target / "debug" / "examples" / "player_view_discovery"
    output = Path(tempfile.mkdtemp(prefix="discovery-replay-"))
    results = []
    for issue in manifest["issues"]:
        for case in issue["cases"]:
            passed, result = discovery_run.replay_one(runner, Path(case["pack"]), case, output / case["case_id"], head)
            verdict = result.get("verdict") or {}
            results.append({"case_id": case["case_id"][:12], "family": issue["family"], "passed": passed,
                            "status": verdict.get("status") or result.get("status"),
                            "error": verdict.get("error") or result.get("error"),
                            "native_stage": verdict.get("native_stage"), "log": result.get("log")})
    print(json.dumps({"verdict": discovery_intake.replay_verdict(results),
                      "passed": sum(item["passed"] for item in results), "total": len(results),
                      "inconclusive": sum(not item["passed"] and item["status"] in discovery_intake.INCONCLUSIVE
                                          for item in results),
                      "source_commit": head, "output": str(output), "results": results}, indent=2))


def case_run_job(root: Path, job: dict, arguments: list[str]) -> None:
    """Run declared cases the way check does, without its other stages.

    case-check never executes the engine and check is scarce, so an editor had
    no cheap way to learn that a case fails before spending a check on it."""
    if job.get("contract") != contract.JOB_CONTRACT or job["job_kind"] not in {
        "parsed-consumer", "compiler-cluster", "typed-foundation", *contract.CARDLESS_KINDS,
    }:
        raise ValueError("case-run requires a card implementation assignment")
    assigned = [card["case_id"] for card in job["cards"]]
    if job["job_kind"] == contract.MIGRATION_KIND:
        # A template unit writes its own foundation case and reads its exemplars' hand cases.
        assigned = [case for case in arguments if case.startswith("foundation.")
                    or contract.case_set(case) in {card["set"] for card in job["migration"]["exemplars"]}]
    # A discovery fix has no card; its declared case is the one it adds.
    selected = list(arguments or assigned or declared_cases(job))
    if (not 1 <= len(selected) <= 8 or len(set(selected)) != len(selected)
            or any(CASE_ID.fullmatch(case) is None for case in selected)
            or not set(selected) <= set(assigned + declared_cases(job))):
        raise ValueError("case-run requires 1-8 distinct exact declared case IDs")
    check_assigned_cases(root, {**job, "cards": [card for card in job["cards"] if card["case_id"] in selected]})
    pending = unindexed_set_cases(root, job, selected)
    timeout = case_timeout_seconds()
    environment = check_environment(root)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            claim_agent_budget("case_runs", MAX_CASE_RUNS, job)
            compliance = prepare_compliance(root, pending, environment)
            with ExitStack() as prepared:
                for code, cards in contract.cards_by_set(job).items():
                    prepared.enter_context(canonical_sources.prepared(
                        root, code, [card["oracle_id"] for card in cards], environment, checked))
                checked(("cargo", "build", "--locked", "--manifest-path", str(root / "Cargo.toml"),
                         "-p", "vizier-compliance", "--bin", "vizier-compliance-adapter"), root, environment)
                command = [*compliance, "test", "all", "--adapter", str(target / "debug" / "vizier-compliance-adapter"),
                           "--transport", "batch", "--jobs", str(CASE_JOBS), "--timeout", str(timeout)]
                for case in selected:
                    command.extend(("--case", case))
                checked(command, root, environment)
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error
    print("Selected cases passed. This earns no check credit: run check for final verification.")


def migration_check_job(root: Path, job: dict, arguments: list[str]) -> None:
    """A migration's acceptance without spending a check."""
    if job["job_kind"] != contract.MIGRATION_KIND:
        raise ValueError("migration-check belongs to a migration assignment")
    if arguments:
        raise ValueError("migration-check takes no arguments")
    kind = job["migration"]["kind"]
    if kind == "text-form":
        print(json.dumps(text_form_check(root, job), indent=2))
    elif kind == "template-unit":
        migration_template_check(root, job)
    elif kind == "definition":
        print(json.dumps(definition_check(root, job), indent=2))
    else:
        raise ValueError(f"a {kind} migration has no editor acceptance to run")


def text_form_check(root: Path, job: dict) -> dict:
    """Compile the whole supported pack with this tree; require the base pack's catalog and the form unused.

    Takes the shared check lock itself (`migration-check`). Inside `check`, which already holds that lock,
    `check_job_locked` calls `text_form_check_locked`: the lock is not reentrant, and the first text-form review
    (migration-text-form-bbe13c15, 2026-10-16) waited out its 1800-second timeout on the lock it already held.
    """
    environment = check_environment(root)
    target = check_target(root, environment)
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            return text_form_check_locked(root, job, environment, target)
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error


def check_target(root: Path, environment: dict) -> Path:
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    return target if target.is_absolute() else root / target


def supported_catalog_identity(root: Path, environment: dict, target: Path, output: Path) -> None:
    import card_agent_migration_acceptance as acceptance

    faces = environment.get("VIZIER_ORACLE_FACES") or root / "research/snapshots/oracle-faces.jsonl.gz"
    checked(("cargo", "build", "--locked", "--manifest-path", str(root / "Cargo.toml"),
             "-p", "vizier-content-magic-compiler", "--features", "oracle-grammar", "--bin", "cardpack"),
            root, environment)
    checked((str(target / "debug" / "cardpack"), "catalog-identity", "--published-faces", str(faces),
             str(root / supported_pack.pack_path(root)), str(root / acceptance.SUPPORTED_SOURCE),
             str(output)), root, environment)


def text_form_check_locked(root: Path, job: dict, environment: dict, target: Path) -> dict:
    """The text-form acceptance with the shared check lock already held by the caller."""
    import card_agent_migration_acceptance as acceptance
    check_status.note_stage("supported catalog identity")
    with tempfile.TemporaryDirectory(prefix="text-form-") as directory:
        output = Path(directory) / "identity.json"
        supported_catalog_identity(root, environment, target, output)
        identity = json.loads(output.read_text())
        evidence = json.loads(output.with_suffix(".evidence").read_text())
    return acceptance.text_form_verdict(job, identity, evidence)


def definition_check(root: Path, job: dict) -> dict:
    """A definition migration's acceptance, taking the shared check lock itself (`migration-check`). Inside
    `check`, which holds that lock, `check_job_locked` calls `definition_check_locked`: the lock is not
    reentrant (the text-form lesson of 2026-10-16)."""
    import card_agent_migration_acceptance as acceptance
    # The predictor needs no build and no lock: a tree that has not folded its group fails here in seconds.
    acceptance.definition_predict(root, job, changed_paths(root, job["base_commit"]))
    environment = check_environment(root)
    target = check_target(root, environment)
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            return definition_check_locked(root, job, environment, target)
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error


def definition_check_locked(root: Path, job: dict, environment: dict, target: Path) -> dict:
    """The definition acceptance with the shared check lock already held: the fold predictor, the supported
    pack's identical catalog and per-card evidence hashes, then the paired full-state proof of every case the
    group's consumers touch, natively and through PlayerView, against the base tree
    (card_agent_definition_proof)."""
    import card_agent_definition_proof as proof
    import card_agent_migration_acceptance as acceptance
    check_status.note_stage("definition fold predictor")
    predicted = acceptance.definition_predict(root, job, changed_paths(root, job["base_commit"]))
    output = Path(tempfile.mkdtemp(prefix="definition-"))
    check_status.note_stage("supported catalog identity")
    identity_path = output / "identity.json"
    supported_catalog_identity(root, environment, target, identity_path)
    identity = json.loads(identity_path.read_text())
    drafted = json.loads(identity_path.with_suffix(".evidence").read_text())
    committed = json.loads((root / supported_pack.evidence_path(root)).read_text())
    hashes = acceptance.definition_identity_verdict(job, identity, drafted, committed)
    check_status.note_stage("paired full-state proof of the consumers' cases")
    scope = acceptance.definition_scope(root, acceptance.definition_group(job))
    cases = acceptance.materialize(root, scope, output)
    verdict = proof.prove(root, job["base_commit"], cases, output, environment, target)
    return {"predictor": predicted, "identity": hashes,
            "scope": {"cards": len(scope["cards"]), "cases": len(cases), "unresolved": scope["unresolved"]},
            "proof": verdict}


def definition_context(root: Path, job: dict) -> dict:
    """The group as the editor needs to read it: each variant's signature, consumers and the files naming it,
    the generic owner, the grant and the proof's scope."""
    import card_agent_migration_acceptance as acceptance
    import card_agent_migration_reports as reports
    group = job["migration"]["group"]
    kind = group["kind"]
    signatures = reports.effect_signatures(root) if kind == "effect_spec" else {}
    census = json.loads((root / acceptance.CENSUS).read_text())
    index = reports.variant_index(root)[kind]
    variants = [row["variant"] for row in group["moved"]] + [group["target"]]
    consumers = {variant: sorted(card["name"] for card in census["cards"] if variant in (card.get(kind) or ()))
                 for variant in variants}

    def described(variant):
        return {"variant": variant, "signature": signatures.get(variant, "?"), "consumer_count": len(consumers[variant]),
                "consumers": consumers[variant][:12], "named_in": sorted(index.get(variant, ()))}
    scope = acceptance.definition_scope(root, group, census)
    return {"kind": "definition", "unit": job["migration"]["unit"], "enum": contract.DEFINITION_ENUMS[kind],
            "source": contract.DEFINITION_SOURCES[kind],
            "moved": [described(row["variant"]) for row in group["moved"]], "target": described(group["target"]),
            "owners": reports.owner_kinds(group["owners"]), "grant": job["path_grant"]["exact"],
            "required": job["path_grant"]["required"], "exemplars": job["migration"]["exemplars"],
            "proof_scope": {"cards": len(scope["cards"]),
                            "cases": len(scope["cases"]) + len(scope["templates"]) + len(scope["instances"]),
                            "unresolved": scope["unresolved"]},
            "representation_only": group["representation_only"]}


def migration_context_job(root: Path, job: dict, arguments: list[str]) -> None:
    """A migration's unit, its exemplars as printed and their hand-written cases with the rules they cover."""
    if job["job_kind"] != contract.MIGRATION_KIND:
        raise ValueError("migration-context belongs to a migration assignment")
    if arguments:
        raise ValueError("migration-context takes no arguments")
    import card_agent_migration_acceptance as acceptance
    if job["migration"]["kind"] == "definition":
        print(json.dumps(definition_context(root, job), indent=2))
        return
    if job["migration"]["kind"] == "text-form":
        evidence = json.loads((root / supported_pack.evidence_path(root)).read_text())
        clauses = acceptance.form_clauses(evidence, job["migration"]["unit"])
        print(json.dumps({"kind": "text-form", "form": job["migration"]["unit"],
                          "clauses": [{"oracle_id": oracle, "clause": text} for oracle, text in clauses][:64],
                          "clause_count": len(clauses), "owners": job["path_grant"]["required"],
                          "grant": job["path_grant"]["exact"]}, indent=2))
        return
    rows = foundation_template.exemplar_rows(root, acceptance.view(job, []))
    printed = [{key: row.get(key) for key in ("name", "type_line", "mana_cost", "oracle_text", "power", "toughness")}
               for code_rows in rows.values() for row in code_rows]
    cases = []
    for path in job["migration"]["exemplar_cases"]:
        source = root / path
        cases.append({"path": path, "covers": sorted(acceptance.covers(source.read_text(encoding="utf-8")))
                      if source.is_file() else None})
    print(json.dumps({"kind": job["migration"]["kind"], "unit": job["migration"]["unit"], "exemplars": printed,
                      "hand_cases": cases, "registry": foundation_family.REGISTRY,
                      "class_generator": list(foundation_template.PATHS)}, indent=2))


def template_check_job(root: Path, job: dict, arguments: list[str]) -> None:
    """The class template exit condition of a keyword family foundation, without spending a check."""
    if arguments:
        raise ValueError("template-check takes no arguments")
    if job["job_kind"] == contract.MIGRATION_KIND:
        if job["migration"]["kind"] != "template-unit":
            raise ValueError(f"template-check belongs to a template-unit migration; a {job['migration']['kind']} "
                             "migration's acceptance is migration-check")
        migration_template_check(root, job)
        return
    if not foundation_family.applies(job):
        raise ValueError("template-check requires a family foundation assignment")
    templated = foundation_template.worktree_templates(root, job)
    if not templated:
        print("No class template is required for " + ", ".join(foundation_family.families(job)) + ".")
        return
    environment = check_environment(root)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    _, _, pending = implementation_cases(root, job, foundation_family.worktree_proof(root, job))
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            claim_agent_budget("case_runs", MAX_CASE_RUNS, job)
            # A foundation's exemplars may come from several sets; each set's sources are prepared.
            with ExitStack() as prepared:
                for code, cards in contract.cards_by_set(job).items():
                    prepared.enter_context(canonical_sources.prepared(
                        root, code, [card["oracle_id"] for card in cards], environment, checked))
                checked(("cargo", "build", "--locked", "--manifest-path", str(root / "Cargo.toml"),
                         "-p", "vizier-compliance", "--bin", "vizier-compliance-adapter"), root, environment)
                verdicts = foundation_template.exit_check(root, job, target / "debug" / "vizier-compliance-adapter",
                                                          pending)
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error
    for case_id, evidence in verdicts["evidence"].items():
        print(f"mutant {case_id} fails: {evidence}")
    for case_id, (template, keyword) in verdicts.get("claims", {}).items():
        print(f"compatibility {template} with {keyword} passes")
    for case_id, (template, guest, must_pass) in verdicts.get("pair_of", {}).items():
        print(f"pair {template} {'with' if must_pass else 'without its unit, with'} {guest} holds ({case_id})")
    for case_id in verdicts["generated"]:
        print(f"generated {case_id} passes")
    print("Class templates passed. This earns no check credit: run check for final verification.")


LINT_STAGES = ("structure", "clippy", "kernel")
# The shared kernel and text crates every game runs on (design/agents/card-worker.md, "Shared owners"). A diff
# that touches one runs the tree's scripts/check-kernel.sh: rung 1 proves the kernel against its own tests and
# the contract kit in seconds, without building a game, and rung 2 type-checks Magic's game module against it.
KERNEL_PATHS = ("crates/vizier-core/", "crates/vizier-engine/", "crates/vizier-engine-testkit/",
                "crates/vizier-content-text/", "crates/vizier-compliance-core/", "crates/vizier-search/")


def kernel_scope(changed: list[str]) -> bool:
    """Whether the diff touches a shared kernel crate, so the kernel rungs run."""
    return any(path.startswith(KERNEL_PATHS) for path in changed)


def gates_job(root: Path, job: dict, arguments: list[str]) -> None:
    """The exit gates, or with `--lint` only the two that answer in under a minute.

    A full gates run spends most of its time compiling and running the touched
    packages' whole test suite: 215 s of a measured 275 s. Reviewers ran it 5.8
    times each on 2026-09-20/21 and needed the tests in two of those, so the
    other runs bought a lint answer for four minutes apiece. `--lint` runs the
    structure check and clippy, spends no gate run and records no pass, so it
    can shorten an iteration but never end an attempt.
    """
    lint_only = arguments == ["--lint"]
    if arguments and not lint_only:
        raise ValueError("gates takes no arguments, or --lint")
    if job["job_kind"] == "investigation":
        raise ValueError("read-only investigation jobs do not run exit gates")
    environment = check_environment(root)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    if lint_only:
        try:
            with exclusive_check_lock(target / ".card-agent-check.lock"):
                run_gates(root, job, environment, target, only=LINT_STAGES)
        except OSError as error:
            raise OperationalFailure("build-target", (str(target),), str(error)) from error
        print("gates --lint passed; it records no pass. A completed result still needs a full gates run.")
        return
    with check_status.track(root, job, "gates"):
        try:
            with exclusive_check_lock(target / ".card-agent-check.lock"):
                try:
                    claim_agent_budget("gate_runs", MAX_GATE_RUNS, job)
                except ValueError as exhausted:
                    if "budget exhausted" not in str(exhausted) or not claim_closing_gate_run(root, job):
                        raise
                if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") != "1":
                    format_job(root, job, [])
                run_gates(root, job, environment, target)
        except OSError as error:
            raise OperationalFailure("build-target", (str(target),), str(error)) from error


def run_gates(root: Path, job: dict, environment: dict, target: Path, only: tuple = ()) -> None:
    """The validator's post-return Rust gates, run in the same form on this tree.

    Every stage runs, then the failures are reported together: one finding per
    run would spend a gate run, and a rebuild, on each separate repair.
    """
    manifest = str(root / "Cargo.toml")
    changed = changed_paths(root, job["base_commit"])
    lint, packages = gate_scope(root, job, changed)
    def structure():
        # verify.py's structure stage: code size limits, error policy and
        # design-document status. The scoped check does not run it.
        checked(("cargo", "check", "--locked", "--manifest-path", manifest, "-p", "vizier-structure"), root, environment)

    def clippy():
        if lint is None:
            print("clippy: this diff changes no Rust package, and the validator lints none for this job")
            return
        selection = ("--workspace",) if lint == "workspace" else tuple(
            argument for package in lint for argument in ("-p", package))
        checked(("cargo", "clippy", "--locked", "--manifest-path", manifest, *selection,
                 "--all-targets", "--all-features", "--", "-D", "warnings"),
                root, {**environment, "CARGO_TARGET_DIR": str(target / LINT_TARGET)})

    def kernel():
        if any(path.endswith("Cargo.toml") for path in changed) or kernel_scope(changed):
            # verify.py's dependency-policy stage, in the turn: a kernel crate never depends on a game crate,
            # and a new dependency edge is the one kernel defect rung 1 compiles happily. Under a second.
            checked(("python3", str(root / "scripts" / "check-dependencies.py")), root, environment)
        if not kernel_scope(changed):
            print("kernel rungs: this diff changes no shared kernel crate")
            return
        script = root / "scripts" / "check-kernel.sh"
        if not script.is_file():
            raise ValueError("this tree changes a shared kernel crate but has no scripts/check-kernel.sh")
        # `--lint` answers in under a minute, so it runs rung 1 alone; a full run adds rung 2, the type-check
        # of every game module, which is the one check a Magic packet's own package tests never make.
        fast = ("--fast",) if only else ()
        checked(("bash", str(script), *fast), root, {**environment, "CARGO_TARGET_DIR": str(target / LINT_TARGET)})

    def tests():
        if not packages:
            print("package tests: this diff changes no Rust package")
            return
        check_status.note_stage("package tests: " + ", ".join(packages))
        # A Rust change can move a retained characterization hash, and the compliance shards would
        # then fail against the base's baseline although the integrator re-records event chains.
        # A codec or hash-profile bump moves every bench board key the same way, and the integrator
        # re-records those too.
        with gate_characterization.rerecorded(root, environment) as note, \
                gate_bench_keys.rerecorded(root, environment, packages) as bench_note:
            for line in (note, bench_note):
                if line:
                    print(line)
            run_package_tests(root, packages, environment, declared_evidence(job))

    failures = []
    for name, stage in (("structure", structure), ("clippy", clippy), ("kernel", kernel), ("package tests", tests)):
        if only and name not in only:
            continue
        try:
            stage()
        except (ValueError, subprocess.CalledProcessError) as error:
            print(f"gate failed: {name}: {error}")
            failures.append(f"{name}: {error}")
    if failures:
        raise ValueError("exit gates failed; fix every finding, then run gates again:\n"
                         + "\n".join(f"- {failure}" for failure in failures))


def gate_scope(root: Path, job: dict, changed: list[str]) -> tuple[object, list[str]]:
    """Clippy scope and package tests from the job kind and the touched packages.

    An open grant may change engine or compiler code even in a parsed batch,
    so the diff, not the job kind, chooses what else to lint and test.
    """
    packages = touched_packages(root, changed)
    baseline = VALIDATOR_LINT.get(job["job_kind"], ())
    if baseline == "workspace" or any(path in WORKSPACE_CONFIG for path in changed):
        return "workspace", packages
    lint = sorted(set(baseline) | set(packages))
    return (lint or None), packages


def touched_packages(root: Path, changed: list[str]) -> list[str]:
    """Local Cargo packages whose directory holds a changed path."""
    if not changed:
        return []
    metadata = json.loads(run(("cargo", "metadata", "--offline", "--locked", "--no-deps",
                               "--format-version", "1"), root).stdout)
    base = root.resolve()
    owners = []
    for package in metadata["packages"]:
        directory = Path(package["manifest_path"]).resolve().parent
        if package.get("source") is None and directory != base and directory.is_relative_to(base):
            owners.append((directory.relative_to(base).as_posix(), package["name"]))
    owners.sort(key=lambda owner: -len(owner[0]))
    touched = {next((name for directory, name in owners if path.startswith(directory + "/")), None)
               for path in changed}
    return sorted(name for name in touched if name)


def declared_evidence(job: dict) -> list[str]:
    evidence = job.get("evidence", {})
    return list(dict.fromkeys(evidence.get("compiler_tests", []) + evidence.get("roundtrip_tests", [])
                              + evidence.get("runtime_tests", [])))


def declared_rust_tests(job: dict) -> list[str]:
    return list(dict.fromkeys(job["evidence"]["compiler_tests"]
                             + job["evidence"]["roundtrip_tests"] + job["evidence"]["runtime_tests"]))


def declared_cases(job: dict) -> list[str]:
    return list(dict.fromkeys(job.get("evidence", {}).get("foundation_cases", [])
                             + job.get("evidence", {}).get("set_cases", [])))


def migration_template_check(root: Path, job: dict) -> None:
    """A template-unit migration's acceptance (card_agent_migration_acceptance), without spending a check."""
    import card_agent_migration_acceptance as acceptance
    acceptance.templates(root, job)
    environment = check_environment(root)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    try:
        with exclusive_check_lock(target / ".card-agent-check.lock"):
            claim_agent_budget("case_runs", MAX_CASE_RUNS, job)
            # The exemplars are supported cards: their sources are already in the tree.
            checked(("cargo", "build", "--locked", "--manifest-path", str(root / "Cargo.toml"),
                     "-p", "vizier-compliance", "--bin", "vizier-compliance-adapter"), root, environment)
            evidence = acceptance.check(root, job, target / "debug" / "vizier-compliance-adapter")
    except OSError as error:
        raise OperationalFailure("build-target", (str(target),), str(error)) from error
    print(json.dumps({key: evidence[key] for key in ("families", "templates", "exemplars", "generated_cases")},
                     indent=2))


def check_job_locked(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("check takes no arguments")
    if job["job_kind"] == "investigation":
        raise ValueError("read-only investigation jobs do not run candidate checks")
    # An open-grant packet makes cards compile that didn't before. Only the
    # implementation check prepares canonical sources for newly compiled cards;
    # the parsed increment gate assumes every assigned card already compiles.
    if uses_implementation_check(job):
        # A family foundation is done when its registry entry cites proof, and
        # a keyword family also declares its class template; say so before
        # spending a check, then run that proof and the template in the check.
        registered = foundation_family.worktree_proof(root, job)
        templated = foundation_template.worktree_templates(root, job)
        after_cases = ((lambda adapter, pending: foundation_template.exit_check(root, job, adapter, pending))
                       if templated else None)
        if job["job_kind"] == contract.MIGRATION_KIND:
            # A migration is done when its acceptance passes on this tree (card_agent_migration_acceptance);
            # its cheap part runs before a check is spent.
            import card_agent_migration_acceptance as acceptance
            if job["migration"]["kind"] == "definition":
                # The caller holds the shared check lock, so the acceptance must not take it again.
                acceptance.definition_predict(root, job, changed_paths(root, job["base_commit"]))
                environment = check_environment(root)
                after_cases = lambda adapter, pending: definition_check_locked(  # noqa: E731
                    root, job, environment, check_target(root, environment))
            else:
                acceptance.templates(root, job)
                after_cases = lambda adapter, pending: acceptance.check(root, job, adapter, pending)  # noqa: E731
        check_serialized_boundaries(root, job)
        claim_agent_check(job)
        check_implementation_job(root, job, registered, after_cases=after_cases)
        return
    promotions = promotion_specs(job, root)
    check_assigned_cases(root, job)
    pending = pending_cohort_cases(root, job)
    environment = check_environment(root)
    check_serialized_boundaries(root, job)
    claim_agent_check(job)
    rust_tests = declared_rust_tests(job) if job.get("contract") == contract.JOB_CONTRACT else []
    check_parsed_obligations(root, job["set_code"], promotions, declared_cases(job),
                             pending, rust_tests, environment)
    if job["job_kind"] == contract.MIGRATION_KIND and job["migration"]["kind"] == "text-form":
        # A text form changes no program: the whole supported pack must compile to the base's catalog. The
        # caller (check_job_with_lock) holds the shared check lock, so the acceptance must not take it again.
        text_form_check_locked(root, job, environment, check_target(root, environment))


def promotions_by_set(set_code: str, promotions: list) -> dict[str, list]:
    """Promotions under the set their set cases name, so each set's support and evidence update once.

    A corpus-wide packet promotes cards of several sets. A promotion that names no single set stays with
    `set_code`, whose promotion refuses it as before; so does an empty list.
    """
    grouped: dict[str, list] = {}
    for oracle_id, cases in promotions:
        codes = {contract.case_set(case) for case in cases} - {None}
        grouped.setdefault(codes.pop() if len(codes) == 1 else set_code, []).append((oracle_id, cases))
    return {code: grouped[code] for code in sorted(grouped)} or {set_code: []}


def job_sets(job: dict) -> list[str]:
    """The sets a job's cards update (`contract.card_set`); a card recording none is in the job's set."""
    import card_agent_migration_conversion as conversion
    if conversion.applies(job):
        return conversion.sets(job)   # a card-less conversion updates its printings' sets
    return sorted({(card.get("source") or {}).get("set") or job["set_code"] for card in job["cards"]})


def unindexed_set_cases(root: Path, job: dict, cases) -> list[str]:
    """Set cases of the job's own sets that no support record of their set indexes yet: they are pending."""
    sets = set(job_sets(job))
    return sorted(case for case in cases if contract.case_set(case) in sets
                  and not case_is_indexed(root, contract.case_set(case), case))


def uses_implementation_check(job: dict) -> bool:
    return job.get("contract") == contract.JOB_CONTRACT and (job["job_kind"] in {
        "compiler-cluster", "typed-foundation",
    } or bool(job.get("allowed_roots")))


def check_parsed_obligations(root, set_code, promotions, case_ids, pending, rust_tests, environment):
    if rust_tests:
        check_status.note_stage("declared exact Rust evidence")
        check_exact_rust_tests(root, rust_tests, environment)
    for code, members, command in parsed_gate_runs(root, set_code, promotions, case_ids, pending):
        checked(command, root, environment)
        check_assigned_cardpack(root, code, members, environment)


def parsed_gate_runs(root, set_code, promotions, case_ids, pending):
    """A parsed check's increment-gate runs, in order: each set's code, its promotions and the gate command.

    The increment gate promotes and checks one set; a packet touching several runs it for each, with only
    that set's cards, in set order."""
    by_set = promotions_by_set(set_code, promotions)
    required = cases_by_set(by_set, case_ids)
    # The corpus check refuses a set case no record indexes unless it is declared pending, so each run also
    # declares the new cases of the sets whose runs follow it; an earlier run's promotion indexed its own.
    waiting = {code: sorted({case for _, names in members for case in names
                             if contract.case_set(case) == code and not case_is_indexed(root, code, case)})
               for code, members in by_set.items()} if len(by_set) > 1 else {}
    runs = []
    for index, (code, members) in enumerate(by_set.items()):
        if not members and not required[code]:
            # Nothing to promote and no case to require: the gate refuses an empty selection at its argument
            # guard. A text-form migration assigns neither; its own whole-pack check is its proof
            # (migration-text-form-bbe13c15, 2026-10-16).
            continue
        later = [case for other in list(by_set)[index + 1:] for case in waiting[other]]
        command = [
            str(INCREMENT_GATE),
            "--repository-root",
            str(root),
            "--candidate-only",
            "--set-code",
            code,
        ]
        for case_id in dict.fromkeys([*pending, *later]):
            command.extend(("--pending-set-case", case_id))
        for oracle_id, promotion_cases in members:
            command.extend(("--promote", f"{oracle_id}={','.join(promotion_cases)}"))
        # Required job checks need not be relevant promotion links for every card.
        for case_id in required[code]:
            command.extend(("--case", case_id))
        runs.append((code, members, command))
    return runs


def pending_digest(pending) -> str:
    """What `check-card-increment.sh --source-checks-passed` compares with its own pending set cases."""
    return hashlib.sha256("".join(case + "\n" for case in sorted(set(pending))).encode()).hexdigest()


def increment_gate_pending(root: Path, command: list[str], environment: dict) -> list[str]:
    """The pending set cases one increment-gate run declares, as the gate itself computes them."""
    result = bounded_run([command[0], "--print-pending", *command[1:]], cwd=root,
                         env=build_environment(environment), text=True, stdout=subprocess.PIPE)
    if result.returncode:
        raise subprocess.CalledProcessError(result.returncode, command)
    return [line for line in result.stdout.splitlines() if line]


def check_increment_sources(root: Path, pending_lists, environment: dict, directory: Path) -> dict | None:
    """Run the candidate increment gate's source checks once for this clean source.

    That is the scope classification, the build-cache and worker-output checks, formatting, the
    architecture check, and the corpus preparation and check for each distinct pending list, each into
    its own view under `directory`. Returns each list's digest and prepared view, which the gate's runs
    then only read; None when the source classifies as systemic, and each run must check itself."""
    scripts = root / "scripts"
    scope = bounded_run(("python3", str(scripts / "classify-unlimited-increment.py")), cwd=root,
                        env=build_environment(environment), text=True, stdout=subprocess.PIPE)
    if scope.returncode == 0:
        print(scope.stdout, end="", flush=True)
        return None
    if scope.returncode != 1:
        raise subprocess.CalledProcessError(scope.returncode, scope.args)
    checked(("python3", str(scripts / "check-build-cache.py")), root, environment)
    checked(("python3", str(scripts / "classify-unlimited-increment.py"), "--check-worker-output"), root, environment)
    prepared = {}
    for pending in pending_lists:
        digest = pending_digest(pending)
        if digest in prepared:
            continue
        output = directory / digest[:16]
        declared = [part for case in pending for part in ("--pending-set-case", case)]
        prepare = ("python3", str(scripts / "prepare-compliance-corpus.py"), "--output-root", str(output), *declared)
        result = bounded_run(prepare, cwd=root, env=build_environment(environment), stdout=subprocess.DEVNULL)
        if result.returncode:
            raise subprocess.CalledProcessError(result.returncode, prepare)
        if not prepared:
            checked(("cargo", "fmt", "--manifest-path", str(root / "Cargo.toml"), "--all", "--", "--check"),
                    root, environment)
        checked(("python3", str(root / "compliance/run.py"), "--root", str(output / "compliance"), *declared,
                 "check"), root, environment)
        if not prepared:
            # The integration writer refreshes the generated census at publication.
            checked(("python3", str(scripts / "check-card-scale-architecture.py"), "check",
                     "--defer-middle-tier-refresh"), root, environment)
        prepared[digest] = output
    return prepared


def cases_by_set(by_set: dict, case_ids: list[str]) -> dict[str, list[str]]:
    """Which increment-gate run requires each case: its own set's, when that set is promoted here.

    A foundation case goes to each run whose promotions cite it, and a case no run would take goes to the
    first, so every case still runs; with one set, every case goes to it, as before sets could mix.
    """
    codes = list(by_set)
    cited = {code: {case for _, names in members for case in names} for code, members in by_set.items()}
    required = {code: [] for code in codes}
    for case_id in case_ids:
        own = contract.case_set(case_id)
        runs = ([own] if own in required else [code for code in codes if case_id in cited[code]]) or codes[:1]
        for code in runs:
            required[code].append(case_id)
    return required


def implementation_cases(root: Path, job: dict, registered: dict | None = None):
    """An implementation check's promotions, the cases it runs and those no index lists yet."""
    promotions = promotion_specs(job, root)
    proof = [case for cases in (registered or {}).values() for case in cases]
    cohort_case_ids = list(
        dict.fromkeys([case_id for _, case_ids in promotions for case_id in case_ids] + declared_cases(job) + proof)
    )
    pending = sorted(set(pending_cohort_cases(root, job)) | set(unindexed_set_cases(root, job, cohort_case_ids)))
    return promotions, cohort_case_ids, pending


def check_implementation_job(root: Path, job: dict, registered: dict | None = None, after_cases=None) -> None:
    environment = check_environment(root)
    check_assigned_cases(root, job)
    promotions, cohort_case_ids, pending = implementation_cases(root, job, registered)
    check_implementation_obligations(root, job["set_code"], promotions, cohort_case_ids,
                                     pending, declared_rust_tests(job), environment, after_cases=after_cases)


def check_implementation_obligations(root, set_code, promotions, case_ids, pending, rust_tests, environment,
                                     after_cases=None, *, source_checks_passed=False, case_jobs=CASE_JOBS,
                                     set_workers=1):
    """`source_checks_passed` means a packet union already ran the formatting,
    corpus and architecture checks on this exact source and pending set.
    `case_jobs` adapter processes share the cases; each case still runs alone
    and is measured on its own process clock, so the count changes wall time
    only. Each case may take `case_timeout_seconds()` of wall time before the
    runner reports it hung.
    `after_cases` runs inside the prepared sources once the cases pass.
    `set_workers` sets promote and refresh their cardpack evidence at once;
    each writes only its own set's records and evidence."""
    timeout = case_timeout_seconds()
    if source_checks_passed:
        compliance = prepare_compliance(root, pending, environment)
    else:
        # The source-only predictors first: of 31 failed editor checks on 2026-10-09, 11 were the architecture
        # check and 6 formatting, each found two minutes in, after the corpus had been prepared and parsed.
        checked(("cargo", "fmt", "--manifest-path", str(root / "Cargo.toml"), "--all", "--", "--check"), root)
        check_candidate_architecture(root)
        compliance = prepare_compliance(root, pending, environment)
        checked((*compliance, "check"), root)
    check_status.note_stage("declared exact Rust evidence")
    check_exact_rust_tests(root, rust_tests, environment)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    adapter = target / "debug" / "vizier-compliance-adapter"
    # Each touched set's catalog is refreshed for its own cards; the cases then run once for all of them.
    # Only card-less packets promote nothing: a discovery fix proves its rule with its declared case alone, a
    # migration with its acceptance (after_cases).
    by_set = promotions_by_set(set_code, promotions) if promotions or set_code not in contract.CARDLESS_SETS else {}
    refreshed = {}
    if set_workers > 1:
        refreshed = dict(zip(by_set, run_ordered(
            [({code}, lambda code=code: canonical_sources.refreshed(root, code, environment, checked))
             for code in by_set], set_workers)))
    with ExitStack() as prepared:
        for code, members in by_set.items():
            prepared.enter_context(canonical_sources.prepared(
                root, code, [oracle for oracle, _ in members], environment, checked, refreshed=refreshed.get(code)))
        checked(
            (
                "cargo",
                "build",
                "--locked",
                "--manifest-path",
                str(root / "Cargo.toml"),
                "-p",
                "vizier-compliance",
                "--bin",
                "vizier-compliance-adapter",
            ),
            root,
            environment,
        )
        command = [*compliance, "test", "all", "--adapter", str(adapter), "--transport", "batch",
                   "--jobs", str(case_jobs), "--timeout", str(timeout)]
        for case_id in case_ids:
            command.extend(("--case", case_id))
        with stage_deadline(CORPUS_STAGE_SECONDS):
            checked(command, root, environment)
        if after_cases is not None:
            check_status.note_stage("class template exit check")
            after_cases(adapter, pending)
    def promote(code, members):
        promotion = ["python3", "scripts/card_promotion.py", "--set-code", code]
        for case_id in case_ids:
            promotion.extend(("--passed-case", case_id))
        for oracle_id, promotion_cases in members:
            promotion.extend(("--promote", f"{oracle_id}={','.join(promotion_cases)}"))
        checked(promotion, root, environment)
        # Refreshes the set's playtest evidence for its promoted cards.
        check_assigned_cardpack(root, code, members, environment)
    run_ordered([({code}, lambda code=code, members=members: promote(code, members))
                 for code, members in by_set.items()], set_workers)
    check_whitespace(root)


def case_timeout_seconds() -> int:
    """The per-case adapter timeout check, case-run and the increment gate pass to the runner."""
    value = int(os.environ.get(CASE_TIMEOUT_VARIABLE, DEFAULT_CASE_TIMEOUT_SECONDS))
    if not 1 <= value <= MAX_CASE_TIMEOUT_SECONDS:
        raise ValueError(f"{CASE_TIMEOUT_VARIABLE} must be from 1 through {MAX_CASE_TIMEOUT_SECONDS}")
    return value


def prepare_compliance(root: Path, pending: list[str], environment: dict | None = None) -> list[str]:
    """Materialize the generated corpus view before invoking its runner."""
    derived_root = card_derived.output_root(root)
    prepare = [
        "python3",
        str(ROOT / "scripts" / "prepare-compliance-corpus.py"),
        "--source-root",
        str(root),
        "--output-root",
        str(derived_root),
    ]
    command = [
        "python3",
        str(root / "compliance" / "run.py"),
        "--root",
        str(derived_root / "compliance"),
    ]
    for case_id in pending:
        prepare.extend(("--pending-set-case", case_id))
        command.extend(("--pending-set-case", case_id))
    checked(prepare, root, environment)
    return command


def check_assigned_cardpack(root: Path, set_code: str, promotions: list, environment: dict) -> None:
    checked(
        (
            "scripts/check-card-agent-cardpack.sh",
            set_code,
            *(oracle_id for oracle_id, _ in promotions),
        ),
        root,
        environment,
    )


def case_is_indexed(root: Path, set_code: str, case_id: str) -> bool:
    coverage = root / "compliance" / "coverage" / "sets" / f"{set_code}.conf"
    if coverage.is_file():
        return f'"{case_id}"' in coverage.read_text(encoding="utf-8")
    # Consolidated repositories derive per-set coverage outside the source
    # tree.  The committed card-support records are the canonical input for
    # that view, so packet validation can answer the same question without
    # depending on a generated file being copied into its build slot.
    import card_support
    records = card_support.load_records(
        root=root / "fixtures" / "card-support" / set_code / "cards"
    )
    return any(case_id in record["set_cases"] for record in records)


def pending_cohort_cases(root: Path, job: dict) -> list[str]:
    supplied = job.get("cohort_pending_set_cases")
    if supplied is None:
        return []
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") != "1":
        raise ValueError("cohort pending cases require the trusted executor")
    if (not isinstance(supplied, list) or not 1 <= len(supplied) <= MAX_COHORT_PENDING_SET_CASES
            or any(not isinstance(case, str) or re.fullmatch(r"set\.[A-Z0-9]{3}\.[a-z0-9_.-]+", case) is None for case in supplied)
            or len(set(supplied)) != len(supplied)):
        raise ValueError(
            f"cohort pending cases require one through {MAX_COHORT_PENDING_SET_CASES} distinct set case IDs"
        )
    # Trackers lag shard/case commits until publication. Only the exact applied
    # prefix may be pending, including its other sets; indexed cases cannot be.
    return [case for case in supplied if not case_is_indexed(root, case.split(".")[1], case)]


def promotion_specs(job: dict, root: Path | None = None) -> list[tuple[str, list[str]]]:
    supplied = job.get("cohort_promotions")
    import card_agent_migration_conversion as conversion
    if conversion.applies(job) and supplied in (None, []):
        # A conversion promotes each printing from its own marker. The epoch build gives a card-less job an empty
        # cohort list, and the packet union then ran its cases under the migration set XMG (batch 2b23a297,
        # 2026-10-15), where no card support exists; the printings' own sets are what it checks.
        if root is not None:
            conversion.check_outputs(root, job)
        return conversion.promotions(job)
    if supplied is None:
        if 'template_generation' in job:
            from card_agent_class_assignment import check_files, promotions
            if root is not None:
                check_files(root, job)
            return promotions(job)
        return [
            (card["oracle_id"], [*(foundation_evidence.card_cases(root, job, card) if root is not None
                else job.get("evidence", {}).get("foundation_cases", [])), card["case_id"]])
            for card in job["cards"]
        ]
    if supplied == [] and job.get("set_code") in contract.CARDLESS_SETS and not job.get("cards"):
        # A card-less discovery fix promotes nothing and proves its rule with its declared case alone; the epoch
        # build gives it an empty list. Batch 67786960 (2026-10-06) froze discovery-fix-83cdf6dd3446-ac0ef8066,
        # and publication preparation refused that list here.
        return []
    if not isinstance(supplied, list) or not 1 <= len(supplied) <= MAX_COHORT_PROMOTIONS:
        raise ValueError(f"cohort promotions require from one through {MAX_COHORT_PROMOTIONS} card entries")
    parsed: list[tuple[str, list[str]]] = []
    seen: set[str] = set()
    for entry in supplied:
        if not isinstance(entry, dict) or set(entry) != {"oracle_id", "case_ids"}:
            raise ValueError("cohort promotion entry has invalid keys")
        oracle_id = entry["oracle_id"]
        case_ids = entry["case_ids"]
        if (
            not isinstance(oracle_id, str)
            or contract.ORACLE_ID.fullmatch(oracle_id) is None
            or oracle_id in seen
            or not isinstance(case_ids, list)
            or not case_ids
            or any(not isinstance(case_id, str) or not case_id for case_id in case_ids)
        ):
            raise ValueError("cohort promotion entry is invalid")
        seen.add(oracle_id)
        if root is not None:
            foundation_evidence.validate_cases([case for case in case_ids if case.startswith("foundation.")], oracle_id)
        parsed.append((oracle_id, case_ids))
    return parsed


def claim_agent_check(job: dict | None = None) -> None:
    claim_agent_budget("candidate_checks", MAX_AGENT_CHECKS, job)


def budget_limit(key: str, limit: int, job: dict | None) -> int:
    return OPEN_BUDGETS[key] if job and job.get("allowed_roots") else limit


def budget_report(job: dict | None = None) -> dict:
    """Report what this attempt has spent, so no editor has to remember it.

    A continued attempt forks its parent's session and restores its notes, so
    the editor remembers the counters that stopped the parent and the message
    that told it to stand down. Those counters belong to the parent: this
    attempt's tool state starts empty. Only the spend recorded here is real, so
    it is printed wherever an editor orients itself.
    """
    limits = {key: budget_limit(key, default, job) for key, default in
              (("candidate_checks", MAX_AGENT_CHECKS), ("focused_tests", MAX_FOCUSED_TESTS),
               ("case_runs", MAX_CASE_RUNS), ("gate_runs", MAX_GATE_RUNS))}
    value = os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE", "")
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") == "1" or not value:
        return {key: {"limit": limit, "unmetered": True} for key, limit in limits.items()}
    state = check_status.read_state(Path(value))
    report = {}
    for key, limit in limits.items():
        used = state.get(key, 0)
        used = used if type(used) is int and used >= 0 else 0
        report[key] = {"used": used, "limit": limit, "remaining": max(limit - used, 0)}
    return report


def claim_closing_gate_run(root: Path, job: dict) -> bool:
    """One gates run past the budget, only to certify a tree whose check passed.

    A pass binds the whole tree, so the check that regenerates evidence makes
    the gates record before it stale: finishing always needs a gates run that
    postdates the last check. An editor that spends its final run before that
    check has done the work and cannot certify it, and abandons a complete
    draft. ice-cap-0fff4e51 was told `16 of 16 spent, 0 left; this was the last
    one`, then ran check and audit, both passing, and died needing exactly that
    one run; ice-cap-57168f36 did the same thing twice.

    This is not a larger budget and it cannot feed a loop: it is granted once
    per attempt, only while check is currently passed and gates is not, so the
    only thing it can buy is the run that ends the attempt.
    """
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") == "1":
        return False
    value = os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE", "")
    if not value:
        return False
    path = Path(value)
    state = check_status.read_state(path)
    if state.get("closing_gate_run"):
        return False
    if check_status.status(root, job, "check", path=path)["status"] != "passed":
        return False
    if check_status.status(root, job, "gates", path=path)["status"] == "passed":
        return False
    state["closing_gate_run"] = True
    check_status.write_state(path, state)
    print("gate_runs: budget spent, granting the one closing run this attempt, because check "
          "passed and gates must postdate it. Nothing follows it but your result.",
          file=sys.stderr, flush=True)
    return True


def claim_agent_budget(key: str, limit: int, job: dict | None = None) -> None:
    limit = budget_limit(key, limit, job)
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") == "1":
        return
    value = os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE", "")
    if not value:
        raise ValueError("VIZIER_CARD_AGENT_TOOL_STATE is required for agent checks")
    path = Path(value)
    state = check_status.read_state(path)
    attempts = state.get(key, 0)
    if type(attempts) is not int or attempts < 0:
        raise ValueError("invalid card-agent tool state")
    if attempts >= limit:
        raise ValueError(
            f"{key} budget exhausted. Keep your edits: run abandon (it retains them as a draft that the next attempt "
            "continues with fresh budgets), then clean, and return needs_review naming what is left to verify. "
            "This is not a foundation claim"
        )
    state[key] = attempts + 1
    check_status.write_state(path, state)
    # Say what is left at the moment it is spent. An editor that had passed its
    # check spent eleven successful gate runs exploring, then had none for the
    # final verification and abandoned a finished 69-path draft; its only
    # signal was the refusal itself. `task` reports the same counts, but an
    # editor reads that once, hours earlier.
    remaining = limit - state[key]
    print(f"{key}: {state[key]} of {limit} spent, {remaining} left"
          + ("; this was the last one" if remaining == 0 else ""), file=sys.stderr, flush=True)


def check_candidate_architecture(root: Path) -> None:
    """Defer only publication-owned census drift, including on an older base."""
    check_status.note_stage("candidate architecture")
    command = ("python3", "scripts/check-card-scale-architecture.py", "check")
    result = subprocess.run(
        command,
        cwd=root,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    failures = [
        line.strip()
        for line in result.stderr.replace("\r", "").splitlines()
        if line.startswith("architecture debt:")
    ]
    # A candidate that folds an IR variant away (a `definition` migration) leaves the generated census naming it, so
    # the stale census also reports "names unknown ... variant"; publication regenerates both. The first definition
    # packet (2026-10-17) passed its paired proof and stopped here. An unknown variant beside a current census is
    # still a real failure.
    if STALE_MIDDLE_TIER_FAILURE in failures:
        failures = [failure for failure in failures if not failure.startswith(UNKNOWN_CENSUS_VARIANT)]
    if result.returncode == 1 and failures == [STALE_MIDDLE_TIER_FAILURE]:
        write_bounded(result.stdout, MAX_OUTPUT_LINES)
        print("Deferred generated middle-tier census refresh to cohort publication")
        return
    if result.returncode != 0:
        write_bounded(result.stdout + result.stderr, MAX_OUTPUT_LINES)
        if STALE_MIDDLE_TIER_FAILURE in failures:
            # The stale-census line tells the reader to run refresh-census, and
            # that regenerates policy/, which no card grant covers. Alone it is
            # deferred above and never reaches a reader; alongside other debt it
            # does, and following it costs an attempt and ends in an audit
            # rejection. Say who owns it, so the reader fixes the debt that is
            # actually theirs.
            print("Ignore the stale middle-tier census line above: that census is"
                  " generated output refreshed at publication, outside every card"
                  " path grant. It clears itself once the other architecture debt"
                  " below is resolved. Do not run refresh-census.", file=sys.stderr)
        raise subprocess.CalledProcessError(result.returncode, command)
    write_bounded(result.stdout, MAX_OUTPUT_LINES)


def case_check_job(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("case-check takes no arguments")
    if job["job_kind"] == "investigation":
        raise ValueError("read-only investigation jobs do not have candidate cases")
    check_assigned_cases(root, job)
    case_ids = (
        job["evidence"]["set_cases"]
        if job.get("contract") == contract.JOB_CONTRACT
        else [card["case_id"] for card in job["cards"]]
    )
    pending = [case_id for case_id in case_ids
               if not case_is_indexed(root, contract.case_set(case_id) or job["set_code"], case_id)]
    command = prepare_compliance(root, pending)
    command.append("check")
    checked(command, root, os.environ.copy())
    check_whitespace(root)


def require_check_finished(root: Path, job: dict) -> None:
    if os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE") and os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") != "1":
        kind = check_status.running(root, job)
        if kind == "check":
            raise ValueError("Scoped check is still running; wait for check-status to finish before audit or abandon. Temporary catalogs are check-owned, not missing editor grants.")
        if kind == "gates":
            raise ValueError("Exit gates are still running; wait for check-status to show them finished before audit or abandon.")


def check_serialized_boundaries(root: Path, job: dict) -> None:
    """Refuse a tree that changes serialized-boundary paths the job does not claim, before a check is spent.

    Harvest packet corpus-ev-7c96db31 (2026-09-26) shipped new wire enum kinds under empty claims through
    check, review and audit, and its integrator bumped the protocol version inside a card batch. The same rule
    (`card_agent_contract.require_declared_boundaries`) runs here for the editor and the packet reviewer, in
    `audit` and `candidate-audit` at packaging, and in the handoff proof.
    """
    if job["job_kind"] == "investigation":
        return
    # The worktree's HEAD is the assignment base; `audit` refuses a worktree whose history moved.
    changed = changed_paths(root, "HEAD")
    contract.require_declared_boundaries(changed, job)
    # And a claimed boundary's obligations: its version constants move by one with a migration record,
    # nothing else moves, and its protos stay additive (policy/serialized-boundaries.json).
    serialized.require_obligations(changed, job, serialized.TreeReader(root, "HEAD"))
    check_boundary_registration(root, job, changed)


def check_boundary_registration(root: Path, job: dict, changed, commit: str | None = None) -> None:
    """Refuse an open-authority foundation's boundary change its families' registry entries do not list.

    Such an editor (`card_agent_serialized_admission.open_authority`) may change a boundary nothing claimed,
    and registers it for the family whose rule needs it so the planner claims it for that family's later
    packets. Read from the worktree, or from `commit` at packaging.
    """
    if not set(serialized.effective(job, changed)) - set(serialized.claims(job)):
        return
    entries = (foundation_family.committed_entries(root, commit, job["base_ref"]) if commit
               else foundation_family.worktree_entries(root, job["base_ref"]))
    serialized.require_registered(changed, job, entries)


def grant_failure(prefix: str, forbidden: list[str]) -> ValueError:
    """Name the ungranted paths, and say what to do about one that publication owns.

    Two reviewers refreshed the middle-tier census because the architecture
    check told them to, met this refusal, and returned needs_foundation on a
    finished packet. The census is generated at publication and `check`
    already defers its staleness, so the only fix is to put it back.
    """
    import card_agent_validation_publication as publication
    generated = [path for path in forbidden
                 if any(re.fullmatch(pattern, path) for pattern in publication.GENERATED_PATHS)]
    message = f"{prefix}: {', '.join(forbidden)}"
    if generated:
        message += ("\nPublication generates " + ", ".join(generated) + "; a packet never carries it and `check` "
                    "defers a stale one. Restore it with `git checkout BASE -- PATH` (or delete it if it is new) "
                    "and rerun. This is not a needs_foundation or needs_review result.")
    if gate_characterization.BASELINE in forbidden:
        message += (f"\n`gates` recomputes {gate_characterization.BASELINE} while its package tests run and "
                    "restores it; an interrupted run leaves the recomputed copy. Restore it with `git checkout "
                    f"BASE -- {gate_characterization.BASELINE}` and rerun. This is not a needs_foundation or "
                    "needs_review result.")
    if gate_bench_keys.FIXTURE in forbidden:
        message += (f"\n`gates` measures {gate_bench_keys.FIXTURE} while its package tests run and restores it; "
                    "the integrator re-records the bench board keys. Restore it with `git checkout BASE -- "
                    f"{gate_bench_keys.FIXTURE}` and rerun. This is not a needs_foundation or needs_review result.")
    return ValueError(message)


def granted(job: dict, path: str) -> bool:
    """The job's exact paths, plus anything under its open-grant roots."""
    return contract.grant_allows({"exact": job.get("allowed_paths", []), "roots": job.get("allowed_roots", [])}, path)


def check_worker_output(changed: list[str], *, open_grant: bool) -> None:
    """Apply this runtime's card-worker output policy to the candidate's paths.

    The policy used to run as the worktree's own copy of the classifier, which
    is the packet's base commit: an older base neither knows a newer flag nor
    carries a newer rule, so the executor's policy changed with the candidate.
    An open grant exists so the packet can build its own foundation, which can
    mean new typed IR in a central source owner; generated and published
    outputs stay fenced for every card worker."""
    import importlib.util
    spec = importlib.util.spec_from_file_location(
        "vizier_increment_scope", ROOT / "scripts" / "classify-unlimited-increment.py")
    scope = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(scope)
    failures = scope.card_worker_output_failures(tuple(changed), open_grant=open_grant)
    if failures:
        raise ValueError("; ".join(f"card worker must not edit {path}: {reason}" for path, reason in failures))


def audit_job(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("audit takes no arguments")
    require_check_finished(root, job)
    head = run(("git", "rev-parse", "HEAD"), root).stdout.strip()
    if head != job["base_commit"]:
        raise ValueError(f"worker changed history: {head} != {job['base_commit']}")
    changed = changed_paths(root, job["base_commit"])
    if job["job_kind"] == "investigation":
        if changed:
            raise ValueError(f"read-only investigation changed paths: {', '.join(changed)}")
        print("read-only investigation audit passed")
        return
    forbidden = [path for path in changed if not granted(job, path)]
    if forbidden:
        raise grant_failure("paths exceed the job grant", forbidden)
    contract.require_declared_boundaries(changed, job)
    serialized.require_obligations(changed, job, serialized.TreeReader(root, job["base_commit"]))
    check_boundary_registration(root, job, changed)
    if job.get("contract") == contract.JOB_CONTRACT:
        required = job["path_grant"]["required"]
        maximum = job["path_grant"]["max_changed_files"]
        if len(changed) > maximum:
            raise ValueError(f"changed-path count {len(changed)} exceeds grant limit {maximum}")
    else:
        required = []
        for card in job["cards"]:
            required.extend((card["case_path"], str(Path(card["case_path"]).with_suffix(".check"))))
    missing = [path for path in required if path not in changed]
    if missing:
        raise ValueError(f"assigned case sources are missing: {', '.join(missing)}")
    check_changed_design_documents(root, changed)
    check_characterization_sources(root, job)
    if 'template_generation' in job:
        from card_agent_class_assignment import check_files
        check_files(root, job)
    import card_agent_migration_conversion as conversion
    if conversion.applies(job):
        conversion.check_outputs(root, job)
    if job["job_kind"] == "parsed-consumer" or foundation_family.applies(job):
        check_worker_output(changed, open_grant=bool(job.get("allowed_roots")))
    registered = foundation_family.worktree_proof(root, job)
    templated = foundation_template.worktree_templates(root, job)
    check_whitespace(root)
    print(f"authority audit passed for {len(changed)} changed paths")
    for family, cases in registered.items():
        print(f"registered {family}: {', '.join(cases)}")
    for family, cases in templated.items():
        print(f"class template for {family}: {', '.join(cases)}")
    for path in changed:
        print(path)


def candidate_audit_job(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("candidate-audit takes no arguments")
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") != "1":
        raise ValueError("candidate-audit is executor-only")
    head = run(("git", "rev-parse", "HEAD"), root).stdout.strip()
    parent = run(("git", "rev-parse", "HEAD^"), root).stdout.strip()
    if parent != job["base_commit"]:
        raise ValueError(f"candidate parent differs from its base: {parent}")
    changed = changed_paths(root, job["base_commit"])
    forbidden = [path for path in changed if not granted(job, path)]
    if forbidden:
        raise grant_failure("candidate paths exceed the job grant", forbidden)
    contract.require_declared_boundaries(changed, job)
    serialized.require_obligations(changed, job, serialized.TreeReader(root, job["base_commit"], head))
    check_boundary_registration(root, job, changed, head)
    required = job.get("path_grant", {}).get("required", [])
    missing = [path for path in required if path not in changed]
    if missing:
        raise ValueError(f"candidate omits required paths: {', '.join(missing)}")
    maximum = job.get("path_grant", {}).get("max_changed_files", len(job["allowed_paths"]))
    if len(changed) > maximum:
        raise ValueError(f"candidate path count {len(changed)} exceeds limit {maximum}")
    check_changed_design_documents(root, changed)
    if 'template_generation' in job:
        from card_agent_class_assignment import check_files
        check_files(root, job)
    import card_agent_migration_conversion as conversion
    if conversion.applies(job):
        conversion.check_outputs(root, job)
    checked(("git", "diff", "--check", f"{job['base_commit']}..{head}"), root)
    print(f"candidate authority audit passed for {len(changed)} changed paths")


def check_whitespace(root: Path) -> None:
    """git diff --check, extended to the untracked files the candidate will add.

    The validator's candidate audit checks the committed candidate, where new
    files are ordinary additions; plain git diff --check HEAD never sees them.
    """
    checked(("git", "diff", "--check", "HEAD"), root)
    checked(("python3", str(NEW_FILE_WHITESPACE)), root)


def check_characterization_sources(root: Path, job: dict) -> None:
    """Publication's characterization proof-source fence, on the uncommitted tree.

    A job that claims a serialized boundary is judged later by its host codec
    authority instead, which may admit exactly the approved protected changes.
    Open-grant packets discover their engine and serialization owners during
    implementation, so their frozen batch's integration proof-source authority
    judges those changes. That authority permits production engine repairs but
    still rejects changed instrumentation and retained characterization cases.
    """
    if job.get("path_grant", {}).get("roots"):
        print("characterization sources: judged by the integration proof-source authority at validation")
        return
    if job.get("claims", {}).get("serialized_boundaries"):
        print("characterization sources: judged by the serialized-boundary codec authority at validation")
        return
    import card_agent_characterization as characterization
    if characterization.require_worktree_proof_sources(root, job["base_commit"]):
        print("characterization proof sources unchanged")


def check_changed_design_documents(root: Path, changed: list[str]) -> None:
    if any(path.startswith("design/") and path.endswith(".md") for path in changed):
        # The repository checker owns document status/link policy. Catch it in
        # the cheap author audit, before transporting a candidate to a gate.
        checked(("cargo", "check", "--locked", "-p", "vizier-structure"), root,
                check_environment(root, os.environ.copy()))


def clean_job(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("clean takes no arguments")
    head = run(("git", "rev-parse", "HEAD"), root).stdout.strip()
    if head != job["base_commit"]:
        raise ValueError(f"worker changed history: {head} != {job['base_commit']}")
    changed = changed_paths(root, job["base_commit"])
    if changed:
        raise ValueError(f"non-completed attempt has edits: {', '.join(changed)}")
    print("clean base worktree confirmed")


def unspent_closing_gates_run(root: Path, job: dict) -> str | None:
    """Name the gates run that would end the attempt, if the editor still has it.

    An editor counts its own budget, so nothing contradicts it when it counts
    wrong. ice-cap-b6084e29 read `gate_runs: 15 of 16 spent, 1 left`, wrote
    "the gate budget is now exhausted", spent its last half hour on read-only
    diagnostics, passed its check at 09:22 and abandoned 83 retained paths at
    09:25 with that run still in hand and sixteen minutes left.

    This fires only while a fresh gates run could end the attempt: check has
    passed for this tree and the last gates run predates it, so the recorded
    gates result is stale rather than a verdict on what the editor now has.
    One run clears that, whether it passes or fails, so this cannot hold an
    editor that has already answered the question.
    """
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") == "1":
        return None
    value = os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE", "")
    if not value:
        return None
    if check_status.status(root, job, "check")["status"] != "passed":
        return None
    if check_status.status(root, job, "gates")["status"] == "passed":
        return None
    state = check_status.read_state(Path(value))
    finished = [(state.get(key) or {}).get("finished_at") for key in ("last_check", "last_gates")]
    if not all(isinstance(stamp, str) for stamp in finished):
        return None
    try:
        checked, gated = (datetime.fromisoformat(stamp) for stamp in finished)
    except ValueError:
        return None
    if gated > checked:
        return None
    remaining = budget_report(job)["gate_runs"].get("remaining")
    if remaining is None:
        return None
    if remaining < 1 and state.get("closing_gate_run"):
        return None
    return (f"{remaining} gates run(s) left" if remaining else "the closing gates run")


def abandon_job(root: Path, job: dict, arguments: list[str]) -> None:
    if arguments:
        raise ValueError("abandon takes no arguments")
    require_check_finished(root, job)
    if job["job_kind"] == "investigation":
        raise ValueError("read-only investigation jobs have nothing to abandon")
    available = unspent_closing_gates_run(root, job)
    if available:
        raise ValueError(
            f"abandon refused: check has passed for this tree, the recorded gates result "
            f"predates it, and you have {available}. Run gates now. It either finishes the "
            f"attempt or replaces a stale failure with a finding worth reporting; either way "
            f"abandon is accepted afterwards. Recount before you stand down."
        )
    changed = changed_paths(root, job["base_commit"])
    forbidden = [path for path in changed if not granted(job, path)]
    if forbidden:
        raise ValueError("cannot abandon paths outside the grant: " + ", ".join(forbidden))
    try:
        draft.capture_before_abandon(root, job)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        # Retention is optional; a rejected draft never prevents normal cleanup.
        print(f"unverified draft not retained: {error}", file=sys.stderr)
    tracked = run(
        ("git", "diff", "--name-only", "--diff-filter=ACMRD", job["base_commit"]), root
    ).stdout.splitlines()
    if tracked:
        # Git restore locks its index even for worktree-only updates. Keep the
        # managed shared index read-only and use a disposable copy for cleanup.
        index = Path(run(("git", "rev-parse", "--git-path", "index"), root).stdout.strip())
        if not index.is_absolute():
            index = root / index
        with tempfile.TemporaryDirectory(prefix="vizier-card-abandon-") as directory:
            temporary_index = Path(directory) / "index"
            shutil.copyfile(index, temporary_index)
            run(("git", "restore", "--source", job["base_commit"], "--worktree", "--", *tracked),
                root, environment={**os.environ, "GIT_INDEX_FILE": str(temporary_index)})
    untracked = run(("git", "ls-files", "--others", "--exclude-standard"), root).stdout.splitlines()
    for relative in untracked:
        path = root / relative
        if not granted(job, relative) or not (path.is_file() or path.is_symlink()):
            raise ValueError(f"cannot abandon ungranted or non-file path: {relative}")
        path.unlink()
    clean_job(root, job, [])


def changed_paths(root: Path, base: str) -> list[str]:
    tracked = run(("git", "diff", "--name-only", "--diff-filter=ACMRD", base), root).stdout
    untracked = run(("git", "ls-files", "--others", "--exclude-standard"), root).stdout
    return sorted(set(filter(None, (*tracked.splitlines(), *untracked.splitlines()))))


def safe_path(root: Path, job: dict, value: str) -> Path:
    if not value or value.startswith("-") or "\0" in value:
        raise ValueError("invalid file path")
    path = (root / value).resolve()
    if not path.is_relative_to(root) or not path.exists():
        raise ValueError(f"path is outside the worktree or missing: {value}")
    relative = path.relative_to(root).as_posix()
    if relative not in job.get("allowed_paths", []) and not any(
        relative == prefix or relative.startswith(f"{prefix}/") for prefix in READ_ROOTS
    ):
        raise ValueError(f"path is outside approved read roots: {value}")
    return path


def safe_file(root: Path, job: dict, value: str) -> Path:
    path = safe_path(root, job, value)
    if not path.is_file():
        raise ValueError(f"path is not a file: {value}")
    return path


def discovery_terms(job: dict) -> list[str]:
    values = [
        *job.get("cluster", {}).get("likely_primitives", []),
        *job.get("cluster", {}).get("semantic_fragments", []),
    ]
    values.extend(
        word
        for card in job.get("cards", [])
        for word in re.findall(r"[A-Za-z]{5,}", card.get("source", {}).get("oracle_text", ""))
    )
    ignored = {
        "ability", "action", "activated", "attached", "cards", "control", "creature",
        "destroy", "object", "oracle", "permanent", "player", "proposal", "selection",
        "source", "target", "until", "zone-move",
    }
    terms: list[str] = []
    for value in values:
        for candidate in (value, value.rsplit("::", 1)[-1], value.rsplit(":", 1)[-1]):
            candidate = candidate.strip()
            if len(candidate) < 4 or candidate.lower() in ignored or candidate in terms:
                continue
            terms.append(candidate)
    return terms[:12] or ["TargetSpec", "EffectSpec", "AbilityAst"]


def owner_path_rank(value: str, terms: list[str]) -> tuple[int, int, str]:
    prefixes = (
        "crates/vizier-content-magic-compiler/src/",
        "crates/vizier-rules/src/",
        "crates/vizier-content-magic/src/",
        "crates/vizier-magic/src/",
        "compliance/cases/foundation/",
    )
    filename = Path(value).stem.lower()
    tokens = {
        word[:5]
        for term in terms
        for word in re.findall(r"[A-Z]?[a-z]+|[A-Z]+(?![a-z])", term.replace("-", " "))
        if len(word) >= 5
    }
    matches = sum(token in filename for token in tokens)
    prefix_rank = next(
        (index for index, prefix in enumerate(prefixes) if value.startswith(prefix)), 9
    )
    return (-matches, prefix_rank, value)


def checked_regex(value: str) -> str:
    if not 1 <= len(value) <= 500 or value.startswith("-"):
        raise ValueError("REGEX is outside its bounds")
    re.compile(value)
    return value


def bounded_int(value: str, minimum: int, maximum: int, label: str) -> int:
    parsed = int(value)
    if not minimum <= parsed <= maximum:
        raise ValueError(f"{label} must be from {minimum} through {maximum}")
    return parsed


_OUTPUT = threading.local()
_DEADLINE = threading.local()


@contextmanager
def output_to(stream):
    """Send the output of this thread's `checked` commands to `stream`, a binary file."""
    previous = getattr(_OUTPUT, "stream", None)
    _OUTPUT.stream = stream
    try:
        yield
    finally:
        _OUTPUT.stream = previous


@contextmanager
def stage_deadline(seconds: int):
    """Give this thread's `checked` commands `seconds`, or the configured stage deadline when that is longer."""
    previous = getattr(_DEADLINE, "seconds", None)
    _DEADLINE.seconds = max(seconds, stage_timeout())
    try:
        yield
    finally:
        _DEADLINE.seconds = previous


def say(text: str) -> None:
    """Print, or add to this thread's held output when `output_to` holds it."""
    stream = getattr(_OUTPUT, "stream", None)
    if stream is None:
        print(text, flush=True)
    else:
        stream.write((text + "\n").encode())
        stream.flush()


def run_ordered(tasks, workers: int) -> list:
    """Run `(footprint, action)` tasks on up to `workers` threads and report them as a serial loop would.

    A footprint names what a task writes, such as its sets; tasks whose footprints meet never run at
    once. A task starts, in order, whenever a thread is free and nothing running shares its footprint.
    Each task's command output is held and printed in task order. After a failure no later task starts,
    every earlier one still runs, and the earliest failure is raised: the one a serial loop, which stops
    at its first failure, raises. A stop request starts nothing more. One worker is the serial loop.
    """
    if type(workers) is not int or workers < 1:
        raise ValueError("ordered checks need at least one worker")
    if workers == 1 or len(tasks) < 2:
        return [action() for _, action in tasks]
    results, failures, outputs, skipped = {}, {}, {}, set()
    printed = 0

    def run(index, action):
        with tempfile.TemporaryFile() as stream, output_to(stream):
            try:
                results[index] = action()
            except Exception as error:   # retained, and raised in task order below
                failures[index] = error
            finally:
                stream.seek(0)
                outputs[index] = stream.read()

    def flush():
        nonlocal printed
        while printed < len(tasks) and (printed in outputs or printed in skipped):
            if printed in outputs:
                sys.stdout.write(outputs.pop(printed).decode("utf-8", errors="replace"))
                sys.stdout.flush()
            printed += 1

    signals = stop_signals() if threading.current_thread() is threading.main_thread() else nullcontext()
    waiting, running = list(range(len(tasks))), {}
    try:
        with signals, ThreadPoolExecutor(max_workers=workers) as pool:
            while waiting or running:
                first_failure = min(failures, default=len(tasks))
                busy = set().union(*(tasks[index][0] for index in running.values()))
                for index in list(waiting):
                    if stop_requested() or index > first_failure:
                        waiting.remove(index)
                        skipped.add(index)
                    elif len(running) < workers and not tasks[index][0] & busy:
                        waiting.remove(index)
                        busy |= tasks[index][0]
                        running[pool.submit(run, index, tasks[index][1])] = index
                if not running:
                    break
                done, _ = wait(running, return_when=FIRST_COMPLETED)
                for future in done:
                    running.pop(future)
                    future.result()
                flush()
    finally:
        skipped.update(index for index in range(len(tasks)) if index not in outputs)
        flush()
    if failures:
        raise failures[min(failures)]
    if len(results) != len(tasks):
        raise OperationalFailure("interrupted", ("run_ordered",), "a stop was requested before every check started")
    return [results[index] for index in range(len(tasks))]


def checked(command: tuple[str, ...] | list[str], cwd: Path, environment: dict | None = None) -> None:
    if stop_requested():
        raise OperationalFailure("interrupted", command, "a stop was requested before this command started")
    with check_status.capture_stage(command) as output:
        stream = getattr(_OUTPUT, "stream", None)
        if not output and stream is not None:
            output = {"stdout": stream, "stderr": subprocess.STDOUT}
        result = bounded_run(command, cwd=cwd, env=build_environment(environment), text=True,
                             timeout=getattr(_DEADLINE, "seconds", None), **output)
        if result.returncode != 0:
            raise subprocess.CalledProcessError(result.returncode, command)


def run(command: tuple[str, ...], cwd: Path, accepted: tuple[int, ...] = (0,),
        *, environment: dict | None = None) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(command, cwd=cwd, env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode not in accepted:
        write_bounded(result.stdout + result.stderr, MAX_OUTPUT_LINES)
        raise subprocess.CalledProcessError(result.returncode, command)
    return result


def write_bounded(value: str, maximum: int) -> None:
    lines = [line for line in value.replace("\r", "").splitlines() if line]
    print("\n".join(lines[:maximum]))
    if len(lines) > maximum:
        print(f"[output bounded: {len(lines) - maximum} lines omitted]")


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card agent check paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (OSError, ValueError, KeyError, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f"card agent tool failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
