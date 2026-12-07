"""Rebind untouched reviewed proposals across an accepted, source-safe delivery."""

from contextlib import closing, ExitStack
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile

import card_agent_context as context
import card_agent_contract as contract
import card_agent_store as store
from card_agent_store import canonical_digest as digest
from card_agent_validation_publication import GENERATED_PATHS
from card_agent_process import git
from card_agent_paths import ROOT


SEMANTIC_ROOTS = ("crates", "scripts", "proto", "research", "policy", "Cargo.toml", "Cargo.lock",
                  "rust-toolchain.toml", "clippy.toml", "design/spec.md",
                  "design/code-structure.md", "design/rules-development-process.md",
                  "compliance/cases/foundation")
PIPELINE = ("blocked-base", "queued", "leased", "candidate-unverified", "validating", "verified-candidate")
MAX_PROPOSALS = 256


def epoch_api():
    spec = importlib.util.spec_from_file_location("card_agent_intake_epoch", ROOT / "scripts/card_agent_epoch.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ContextSnapshots:
    """One disposable, exact read snapshot per base; never edit a Git worktree."""

    def __init__(self, repo, stack):
        self.repo, self.stack, self.roots = repo, stack, {}

    def root(self, commit):
        if commit in self.roots:
            if self.roots[commit] is None:
                raise ValueError("read context snapshot was unavailable for this base")
            return self.roots[commit]
        self.roots[commit] = None
        root = Path(self.stack.enter_context(tempfile.TemporaryDirectory(prefix="card-intake-context-")))
        paths = [path for path in ("crates", "compliance/cases")
                 if git(self.repo, "ls-tree", commit, "--", path, timeout=60)]
        if paths:
            with tempfile.TemporaryFile() as archive:
                subprocess.run(("git", "archive", commit, "--", *paths), cwd=self.repo,
                               stdout=archive, stderr=subprocess.PIPE, check=True, timeout=60)
                if archive.tell() > 128 * 1024 * 1024:
                    raise ValueError("read context snapshot exceeds 128 MiB")
                archive.seek(0)
                with tarfile.open(fileobj=archive) as source:
                    if any(not (entry.isfile() or entry.isdir()) for entry in source.getmembers()):
                        raise ValueError("read context snapshot contains a link or special file")
                    source.extractall(root, filter="data")
        self.roots[commit] = root
        return root


def untouched(db, row):
    if any(row[key] is not None for key in ("worker", "lease_expires_at", "validation_worker",
            "validation_lease_expires_at", "result_json", "candidate_json", "verification_json", "failure_reason")):
        return False
    return not any(db.execute(f"SELECT 1 FROM {table} WHERE job_id=? LIMIT 1", (row["id"],)).fetchone()
                   for table in ("attempts", "candidates", "claims")) and not db.execute(
                       "SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type='job-leased' LIMIT 1",
                       (row["id"],)).fetchone()


def proof(db, row, job, target, chain, repo, snapshots, changes, sources):
    old = job["base_ref"]
    if (not row["green_base"] or row["wave_base"] != old or row["kind"] != job["job_kind"]
            or row["set_code"] != job["set_code"] or not re.fullmatch(r"[0-9a-f]{40}", old)):
        raise ValueError("proposal is not on its exact old green wave")
    start = next((index for index, entry in enumerate(chain) if entry["base_commit"] == old), None)
    if start is None:
        raise ValueError("old base is outside the accepted delivery chain")
    epochs = chain[start:]
    cursor = old
    for entry in epochs:
        if entry["base_commit"] != cursor:
            raise ValueError("accepted delivery chain has a gap")
        cursor = entry["delivery_commit"]
    if cursor != target:
        raise ValueError("proposal does not reach the accepted target")
    git(repo, "merge-base", "--is-ancestor", old, target, timeout=60)
    source = db.execute("SELECT s.* FROM set_inventory i JOIN sources s ON s.id=i.source_id WHERE i.set_code=?",
                        (job["set_code"],)).fetchone()
    if source is None or any(json.loads(entry["source_digests_json"]).get(job["set_code"]) != source["digest"]
                             for entry in epochs):
        raise ValueError("pinned source snapshot changed or lacks a retained epoch binding")
    source_key = (source["uri"], source["digest"])
    if source_key not in sources:
        path = Path(source["uri"])
        if not path.is_file() or path.is_symlink() or store.sha256(path) != source["digest"]:
            raise ValueError("pinned source snapshot is missing or changed")
        sources.add(source_key)
    requirements = set(store.job_requirement_rows(job))
    if requirements != {tuple(value) for value in db.execute(
            "SELECT claim_key,claim_kind FROM job_requirements WHERE job_id=?", (row["id"],))}:
        raise ValueError("declared claim metadata changed")
    dependencies = {value[0] for value in db.execute("SELECT dependency_id FROM dependencies WHERE job_id=?", (row["id"],))}
    if dependencies != set(job["dependencies"]) or any(not db.execute(
            "SELECT 1 FROM jobs WHERE id=? AND status IN ('promoted','investigated')", (dependency,)).fetchone()
            for dependency in dependencies):
        raise ValueError("dependency is missing or not integrated")
    if any(db.execute("SELECT 1 FROM card_identities WHERE oracle_id=? AND implementation_status='verified'",
                      (card["oracle_id"],)).fetchone() for card in job["cards"]):
        raise ValueError("proposal identity is already implemented")
    for entry in epochs:
        revised = {value[0] for value in db.execute(
            "SELECT capability_id FROM epoch_capability_changes WHERE epoch_id=?", (entry["id"],))}
        if revised.intersection(key for key, _ in requirements):
            raise ValueError("declared capability revision changed")
    if old not in changes:
        changes[old] = git(repo, "diff", "--name-only", "--no-renames", old, target, "--", timeout=60).splitlines()
    old_root = snapshots.root(old)
    required = context.existing_required_cases(old_root, job)
    selected = context.similar_cases(old_root, job, context.context_terms(job), excluded=set(required))[:2]
    read_paths = {path.relative_to(old_root).as_posix() for path in [*required, *selected]}
    read_paths.update(str(Path(path).with_suffix(".check")) for path in tuple(read_paths))
    protected = set(job["path_grant"]["exact"]) | set(job["examples"])
    protected.update(str(Path(path).with_suffix(".check")) for path in job["examples"] if path.endswith(".mtg"))
    protected.update(read_paths)
    for key, kind in requirements:
        if kind in {"semantic", "source-domain", "serialization"}:
            owner = db.execute("SELECT r.owner_json FROM capabilities c JOIN capability_revisions r "
                               "ON r.capability_id=c.id AND r.revision=c.current_revision WHERE c.id=?", (key,)).fetchone()
            if owner:
                protected.update(json.loads(owner[0]))
    # The existing publisher owns these derived artifacts. It does not change
    # Rust version constants; a serialized contract change still requires review.
    generated = {path for path in changes[old] if path == "policy/card-scale-behavior.json"
                 or any(re.fullmatch(pattern, path) for pattern in GENERATED_PATHS)}
    changed = [path for path in changes[old]
               if any(path == owner or path.startswith(owner + "/") for owner in protected)
               or path not in generated and any(path == owner or path.startswith(owner + "/") for owner in SEMANTIC_ROOTS)]
    if changed:
        raise ValueError("source/owner/read grant changed: " + changed[0])
    # Previously selected examples remain byte-identical. Newly published set
    # cases may improve ranking in the fresh prompt without changing this job's
    # intent or grant; do not require whole rendered contexts to stay identical.
    before = context.build_implementation_context(old_root, job)
    return {"epochs": [entry["id"] for entry in epochs], "source_digest": source["digest"],
            "protected_paths": sorted(protected | set(SEMANTIC_ROOTS)), "publication_paths": sorted(generated),
            "context_sha256": hashlib.sha256(before.encode()).hexdigest(),
            "existing_read_paths": sorted(read_paths), "new_case_examples_may_rerank": True,
            "old_tree": git(repo, "rev-parse", f"{old}^{{tree}}", timeout=60),
            "new_tree": git(repo, "rev-parse", f"{target}^{{tree}}", timeout=60)}


def continue_proposals(database, new_base, repo, *, max_cards, authority=None):
    """Rebind at most one requested card budget; planner admission remains separate."""
    if not isinstance(new_base, str) or re.fullmatch(r"[0-9a-f]{40}", new_base) is None or not 1 <= max_cards <= 64:
        raise ValueError("proposal continuation requires an exact base and bounded card count")
    git(repo, "cat-file", "-e", f"{new_base}^{{commit}}", timeout=60)
    report = {"contract": "card-agent-proposal-continuation-v1", "base_commit": new_base,
              "rebound": [], "deferred": [], "unexamined": 0}
    with ExitStack() as stack, closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, authority)
        if store.live_lease_count(db) or db.execute("SELECT 1 FROM epochs WHERE status='frozen'").fetchone():
            raise ValueError("proposal continuation requires joined leases and no frozen epoch")
        policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
        if not policy or policy["horizon_epochs"] != 2:
            raise ValueError("proposal continuation requires a two-epoch policy")
        chain = [dict(row) for row in db.execute(
            "SELECT DISTINCT e.* FROM epochs e JOIN epoch_builds b ON b.epoch_id=e.id "
            "WHERE e.status='completed' AND b.status='accepted' AND b.delivery_commit=e.delivery_commit "
            "ORDER BY e.epoch_number")]
        target = next((index for index, entry in enumerate(chain) if entry["delivery_commit"] == new_base), None)
        if target is None or target != len(chain) - 1:
            raise ValueError("proposal continuation requires the latest accepted delivery")
        active = db.execute("SELECT COALESCE(SUM(json_array_length(job_json,'$.cards')),0) FROM jobs "
                            "WHERE kind!='investigation' AND (status IN (?,?,?,?,?,?) OR "
                            "(status='proposed' AND json_extract(job_json,'$.base_ref')=?))", (*PIPELINE, new_base)).fetchone()[0]
        capacity = min(max_cards, max(0, 2 * policy["epoch_candidate_limit"] - active))
        report["capacity"] = capacity
        rows = db.execute("SELECT j.*,w.base_commit AS wave_base,w.green_base,w.set_code,p.source_digest "
                          "FROM jobs j JOIN waves w ON w.id=j.wave_id JOIN job_planning p ON p.job_id=j.id "
                          "WHERE j.status='proposed' AND json_extract(j.job_json,'$.base_ref')!=? "
                          "ORDER BY p.available_at,j.id", (new_base,)).fetchall()
        report["unexamined"] = max(0, len(rows) - MAX_PROPOSALS)
        snapshots, changes, sources = ContextSnapshots(repo, stack), {}, set()
        epoch = epoch_api()
        for row in rows[:MAX_PROPOSALS]:
            try:
                if not untouched(db, row):
                    raise ValueError("proposal has attempt/candidate/result/lease/claim history")
                job = contract.parse_job(json.loads(row["job_json"]))
                if job["job_kind"] not in contract.IMPLEMENTATION_KINDS:
                    raise ValueError("only implementation proposals can continue")
                if len(job["cards"]) > capacity:
                    report["deferred"].append({"job_id": row["id"], "reason": "two-epoch intake card budget exhausted",
                                               "status": "capacity"})
                    continue
                evidence = proof(db, row, job, new_base, chain, repo, snapshots, changes, sources)
            except (OSError, ValueError, subprocess.CalledProcessError) as error:
                report["deferred"].append({"job_id": row["id"], "reason": str(error)[:500], "status": "needs-admission"})
                continue
            updated = {**job, "base_ref": new_base}
            encoded = store.canonical_json(updated)
            wave = epoch.requeue_wave(db, row["id"], new_base)
            changed = db.execute("UPDATE jobs SET wave_id=?,job_json=?,updated_at=? WHERE id=? "
                                 "AND status='proposed' AND wave_id=? AND job_json=?",
                                 (wave, encoded, store.now(), row["id"], row["wave_id"], row["job_json"])).rowcount
            if changed != 1:
                raise ValueError("proposal changed during source-safe continuation")
            store.record_event(db, "job", row["id"], "proposal-base-continued",
                               {"before": job, "after": updated, "before_digest": store.canonical_digest(job), "after_digest": store.canonical_digest(updated),
                                "old_wave": row["wave_id"], "new_wave": wave, "draft_source_digest": row["source_digest"],
                                "proof": evidence})
            capacity -= len(job["cards"])
            report["rebound"].append(row["id"])
    report["needs_admission"] = any(row["status"] == "needs-admission" for row in report["deferred"])
    return report
