#!/usr/bin/env python3
"""Pin and validate the trusted card-agent execution surface."""

from __future__ import annotations

import hashlib
from pathlib import Path
import re
import subprocess
from card_agent_process import git
import card_agent_store as store


# An open-grant implementation job uses one capability prompt whatever its kind,
# except a family foundation (card_agent_foundation_family), which builds and
# registers one shared rule rather than its cards.
OPEN = "open"
FAMILY = "family-foundation"
PROMPTS = {
    "investigation": "card-agent-investigation-prompt-v1.txt",
    "parsed-consumer": "card-agent-consumer-prompt-v1.txt",
    "compiler-cluster": "card-agent-compiler-prompt-v1.txt",
    "typed-foundation": "card-agent-foundation-prompt-v1.txt",
    OPEN: "card-agent-open-prompt-v1.txt",
    FAMILY: "card-agent-family-foundation-prompt-v1.txt",
    "discovery-repair": "card-agent-discovery-repair-prompt-v1.txt",
    "migration": "card-agent-migration-prompt-v1.txt",
}
GOALS = {
    "investigation": "card-agent-investigation-goal-v1.txt",
    "parsed-consumer": "card-agent-goal-v1.txt",
    "compiler-cluster": "card-agent-compiler-goal-v1.txt",
    "typed-foundation": "card-agent-foundation-goal-v1.txt",
    OPEN: "card-agent-open-goal-v1.txt",
    FAMILY: "card-agent-family-foundation-goal-v1.txt",
    "discovery-repair": "card-agent-discovery-repair-goal-v1.txt",
    "migration": "card-agent-migration-goal-v1.txt",
}


def prompt_kind(job: dict) -> str:
    """The prompt and goal a job runs with: its kind, or the open-grant prompt."""
    # A discovery fix holds an open grant but assigns no card, so the card-centred open prompt does not fit it.
    # So does a migration: it changes representation, and its prompt is the lane's (design/migration-lane.md).
    if job["job_kind"] in {"discovery-repair", "migration"}:
        return job["job_kind"]
    if job["job_kind"] != "investigation" and job.get("path_grant", {}).get("roots"):
        from card_agent_foundation_family import applies
        return FAMILY if applies(job) else OPEN
    return job["job_kind"]
ADDITIONAL_HELPERS = {
    "profiles_sha256": "card_agent_profiles.py",
    "astra_implement_prompt_sha256": "card-agent-astra-implement-prompt-v1.txt",
    "astra_optimize_prompt_sha256": "card-agent-astra-optimize-prompt-v1.txt",
    "evidence_sha256": "card_agent_evidence.py",
    "rust_test_identity_sha256": "card_agent_rust_test.py",
    "foundation_evidence_sha256": "card_agent_foundation_evidence.py",
    "foundation_selection_sha256": "card_agent_foundation_selection.py",
    "process_sha256": "card_agent_process.py",
    "reports_sha256": "card_agent_reports.py",
    "validation_publication_sha256": "card_agent_validation_publication.py",
    "test_inventory_sha256": "card_agent_test_inventory.py",
    "sandbox_sha256": "card_agent_sandbox.py",
    "draft_sha256": "card_agent_draft.py",
    "check_status_sha256": "card_agent_check_status.py",
    "format_helper_sha256": "card_agent_format.py",
    "canonical_sources_sha256": "card_agent_canonical_sources.py",
    "class_assignment_sha256": "card_agent_class_assignment.py",
    "class_execution_sha256": "card_agent_class_execution.py",
    "foundation_family_sha256": "card_agent_foundation_family.py",
    "foundation_template_sha256": "card_agent_foundation_template.py",
    "migration_acceptance_sha256": "card_agent_migration_acceptance.py",
    "class_tree_sha256": "card_agent_class_tree.py",
    "class_mutation_sha256": "card_class_mutation.py",
}


def capture(root: Path, kind: str) -> dict[str, str]:
    scripts = root / "scripts"
    if kind not in PROMPTS:
        raise ValueError(f"unsupported card-agent job kind: {kind}")
    return {
        "workflow_commit": git(root, *("rev-parse", "HEAD")),
        "prompt_sha256": store.sha256(scripts / PROMPTS[kind]),
        "goal_sha256": store.sha256(scripts / GOALS[kind]),
        "helper_sha256": store.sha256(scripts / "card_agent_tools.py"),
        "context_sha256": store.sha256(scripts / "card_agent_context.py"),
        "contract_sha256": store.sha256(scripts / "card_agent_contract.py"),
        "dossier_sha256": store.sha256(scripts / "card_agent_dossier.py"),
        "snapshots_sha256": store.sha256(scripts / "card_agent_snapshots.py"),
        **{
            key: store.sha256(scripts / path)
            for key, path in ADDITIONAL_HELPERS.items()
            if (scripts / path).is_file()
        },
    }


def validate(value: object, root: Path, kind: str) -> None:
    if not isinstance(value, dict) or set(value) - ADDITIONAL_HELPERS.keys() != {
        "workflow_commit",
        "prompt_sha256",
        "goal_sha256",
        "helper_sha256",
        "context_sha256",
        "contract_sha256",
        "dossier_sha256",
        "snapshots_sha256",
    }:
        raise ValueError("candidate has incomplete executor provenance")
    if re.fullmatch(r"[0-9a-f]{40}", value["workflow_commit"]) is None or any(
        re.fullmatch(r"[0-9a-f]{64}", digest) is None
        for key, digest in value.items()
        if key != "workflow_commit"
    ):
        raise ValueError("candidate executor provenance has invalid digests")
    commit = value["workflow_commit"]
    if subprocess.run(
        ("git", "merge-base", "--is-ancestor", commit, "HEAD"),
        cwd=root,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ).returncode != 0:
        raise ValueError("candidate executor provenance is not trusted history")
    if value != capture_commit(root, kind, commit) and not (
            # Callers name the job kind; an open-grant job of that kind ran the
            # open or family-foundation prompt, which older trusted commits don't have.
            kind != "investigation" and any(
                subprocess.run(
                    ("git", "cat-file", "-e", f"{commit}:scripts/{PROMPTS[prompt]}"), cwd=root,
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0
                and value == capture_commit(root, prompt, commit) for prompt in (OPEN, FAMILY))):
        raise ValueError("candidate executor provenance differs from this trusted checkout")


def capture_commit(root: Path, kind: str, commit: str) -> dict[str, str]:
    if kind not in PROMPTS:
        raise ValueError(f"unsupported card-agent job kind: {kind}")
    files = {
        "prompt_sha256": PROMPTS[kind],
        "goal_sha256": GOALS[kind],
        "helper_sha256": "card_agent_tools.py",
        "context_sha256": "card_agent_context.py",
        "contract_sha256": "card_agent_contract.py",
        "dossier_sha256": "card_agent_dossier.py",
        "snapshots_sha256": "card_agent_snapshots.py",
    }
    # Historical candidates predate extracted helpers. Require the digest as
    # soon as that helper exists in the candidate's trusted workflow commit.
    for key, path in ADDITIONAL_HELPERS.items():
        if subprocess.run(
            ("git", "cat-file", "-e", f"{commit}:scripts/{path}"), cwd=root,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        ).returncode == 0:
            files[key] = path
    return {
        "workflow_commit": commit,
        **{
            key: hashlib.sha256(git_bytes(("show", f"{commit}:scripts/{path}"), root)).hexdigest()
            for key, path in files.items()
        },
    }


def git_bytes(arguments: tuple[str, ...], cwd: Path) -> bytes:
    process = subprocess.run(
        ("git", *arguments),
        cwd=cwd,
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return process.stdout
