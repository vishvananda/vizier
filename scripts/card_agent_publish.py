"""Trusted-host publication of accepted exact-tree deliveries; never deployment.

The ledger is an operator-owned, persistent directory shared by all publishers
for this queue. Git credentials stay on this host, outside model worktrees.
An immutable intent precedes the ordinary fast-forward push. Its trusted hook
checks the advertised old SHA; Git's server-side ref transaction closes the
remaining race. Neither force pushes nor model-authored hooks are used.
"""

from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import stat
import subprocess
import tempfile
import uuid

import card_agent_baseline as baseline
import card_agent_reports as reports
import card_agent_store as store
from card_agent_store import canonical_digest as digest
from card_agent_epoch_checkpoint import artifact
from card_agent_semantic_gate import require_delivery_review
from card_agent_process import flock, git


CONTRACT = "card-agent-main-publication-v1"
BRANCH = "refs/heads/main"
HOOK = b'''#!/bin/sh
set -eu
count=0
while read -r local_ref local_oid remote_ref remote_oid; do
    test "$local_oid" = "$CARD_PUBLISH_TARGET"
    test "$remote_ref" = refs/heads/main
    test "$remote_oid" = "$CARD_PUBLISH_EXPECTED"
    count=$((count + 1))
done
test "$count" -eq 1
'''


def environment():
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_CONFIG_")}
    for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_NAMESPACE",
                "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_REPLACE_REF_BASE",
                "GIT_SHALLOW_FILE", "GIT_CONFIG"):
        env.pop(key, None)
    env.update(GIT_TERMINAL_PROMPT="0", GIT_NO_REPLACE_OBJECTS="1")
    return env


def exact_commit(repo, value):
    if not isinstance(value, str) or re.fullmatch(r"[0-9a-f]{40}", value) is None:
        raise ValueError("publication requires exact commit SHA")
    if git(repo, "rev-parse", f"{value}^{{commit}}", env=environment(), timeout=60, config=("protocol.ext.allow=never",)) != value:
        raise ValueError("publication object is not a commit")
    return git(repo, "rev-parse", f"{value}^{{tree}}", env=environment(), timeout=60, config=("protocol.ext.allow=never",))


def remote_url(repo, remote, branch):
    if branch != BRANCH or not isinstance(remote, str) or re.fullmatch(r"[A-Za-z][A-Za-z0-9_.-]{0,63}", remote) is None:
        raise ValueError("trusted publication only permits a named remote and refs/heads/main")
    urls = git(repo, "remote", "get-url", "--push", "--all", remote, env=environment(), timeout=60, config=("protocol.ext.allow=never",)).splitlines()
    if len(urls) != 1 or not urls[0] or urls[0].startswith("-") or "::" in urls[0]:
        raise ValueError("publication requires one unambiguous trusted push URL")
    url = urls[0]
    if "://" in url and not url.startswith(("https://", "ssh://", "file://")):
        raise ValueError("unsafe publication remote protocol")
    if url.startswith("https://") and "@" in url.split("/", 3)[2]:
        raise ValueError("publication URL must not embed credentials")
    return url


def read_json(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > baseline.GATE_REPORT_MAX_BYTES:
        raise ValueError(f"publication evidence must be a bounded regular file: {path}")
    return json.loads(path.read_bytes())


def describe_registered(db, value):
    if not isinstance(value, dict) or reports.describe(Path(value["path"])) != value:
        raise ValueError("publication retained evidence descriptor changed")
    artifact(db, value["sha256"])
    return Path(value["path"])


def lane_epoch(db, epoch_id):
    if not db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lane_epochs'").fetchone():
        return None
    return db.execute("SELECT * FROM lane_epochs WHERE epoch_id=?", (epoch_id,)).fetchone()


def accepted_proof(database, build_id, repo):
    """Read existing acceptance; do not accept, retry, repair, or run a model."""
    with closing(sqlite3.connect(f"{database.resolve().as_uri()}?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        db.execute("BEGIN")
        build = db.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
        if build is None or build["status"] != "accepted" or build["failure_reason"]:
            raise ValueError("publication requires an accepted, nonfailed build")
        build = dict(build)
        epoch = db.execute("SELECT * FROM epochs WHERE id=?", (build["epoch_id"],)).fetchone()
        member = lane_epoch(db, build["epoch_id"])
        pending = member is not None and epoch is not None and epoch["status"] == "frozen"
        if (epoch is None or epoch["base_commit"] != build["frozen_base"] or not (
                pending and epoch["delivery_commit"] in {None, build["delivery_commit"]}
                and epoch["integration_head"] in {None, build["delivery_commit"]}
                or epoch["status"] == "completed" and epoch["delivery_commit"] == build["delivery_commit"]
                and epoch["integration_head"] == build["delivery_commit"])):
            raise ValueError("publication build does not match its completed epoch")
        if member is not None:
            if db.execute("SELECT 1 FROM epoch_builds WHERE epoch_id=? AND build_number>?",
                          (build["epoch_id"], build["build_number"])).fetchone():
                raise ValueError("lane publication build was superseded")
            if not pending:
                event = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch-build' AND entity_id=? "
                    "AND event_type='publication-completed' ORDER BY id DESC LIMIT 1", (build_id,)).fetchone()
                if not event:
                    raise ValueError("completed lane epoch lacks its publication receipt")
                recorded = json.loads(event[0])
                published = read_json(artifact(db, recorded["digest"]))
                published_binding = published.get("binding", {})
                if (published.get("contract") != CONTRACT or published.get("kind") != "receipt"
                        or published.get("observed_main") != build["delivery_commit"]
                        or published.get("outcome") not in {"published", "recovered"}
                        or published_binding.get("proof", {}).get("build_id") != build_id
                        or recorded.get("binding_digest") != store.canonical_digest(published_binding)):
                    raise ValueError("completed lane epoch publication receipt changed")
        report = read_json(artifact(db, build["report_digest"]))
        selected = db.execute("SELECT c.id,c.status,j.status AS job_status FROM epoch_candidates e "
                              "JOIN candidates c ON c.id=e.candidate_id JOIN jobs j ON j.id=c.job_id "
                              "WHERE e.epoch_id=? AND e.disposition='selected' ORDER BY e.position",
                              (build["epoch_id"],)).fetchall()
        if (report.get("contract") != "card-agent-epoch-build-report-v1" or report.get("schema_version") != 1
                or report.get("status") != "ready" or report.get("reason") != ""
                or any(report.get(k) != build[k] for k in ("epoch_id", "delivery_commit", "delivery_tree", "frozen_base", "publication_base"))
                or report.get("build_id") != build_id or not selected
                or report.get("candidate_ids") != [r["id"] for r in selected]
                or any(r["status"] != ("verified" if pending else "promoted")
                       or r["job_status"] != ("verified-candidate" if pending else "promoted") for r in selected)):
            raise ValueError("publication acceptance differs from the retained build boundary")
        if pending:
            for row in db.execute("SELECT j.id,j.job_json,m.lane_id,m.generation,m.role FROM epoch_candidates ec "
                    "JOIN candidates c ON c.id=ec.candidate_id JOIN jobs j ON j.id=c.job_id "
                    "LEFT JOIN lane_jobs m ON m.job_id=j.id WHERE ec.epoch_id=? AND ec.disposition='selected'",
                    (build["epoch_id"],)):
                if (row["lane_id"], row["generation"], row["role"]) != (member["lane_id"], member["generation"], "work"):
                    raise ValueError("publication cohort differs from its lane membership")
                for key, _ in store.job_requirement_rows(json.loads(row["job_json"])):
                    if not db.execute("SELECT 1 FROM claims WHERE claim_key=? AND job_id=?", (key, row["id"])).fetchone():
                        raise ValueError("unpublished lane delivery lost its global claims")
        stages = report.get("stages", [])
        gates = [s for s in stages if s.get("stage", "").endswith("production-gate")]
        if not stages or any(s.get("status") != "passed" for s in stages) or not gates:
            raise ValueError("publication requires all passing stages and a full production gate")
        gate_path = describe_registered(db, gates[-1].get("gate_report"))
        bundle = describe_registered(db, report.get("delivery_bundle"))
        # Load only the retained immutable bundle's objects; never checkout or
        # execute delivery code, and never fetch a moving remote branch.
        advertised = git(repo, "bundle", "list-heads", str(bundle), env=environment(), timeout=60, config=("protocol.ext.allow=never",)).splitlines()
        if advertised != [f"{build['delivery_commit']} HEAD"]:
            raise ValueError("delivery bundle does not name the exact accepted commit")
        git(repo, "bundle", "verify", str(bundle), env=environment(), timeout=60, config=("protocol.ext.allow=never",))
        present = subprocess.run(("git", "cat-file", "-e", f"{build['delivery_commit']}^{{commit}}"), cwd=repo,
                                 env=environment(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if present.returncode:
            git(repo, "-c", "core.hooksPath=/dev/null", "fetch", "--no-tags", "--no-write-fetch-head", "--recurse-submodules=no", str(bundle), build["delivery_commit"], env=environment(), timeout=60, config=("protocol.ext.allow=never",))
        if exact_commit(repo, build["delivery_commit"]) != build["delivery_tree"]:
            raise ValueError("publication delivery tree differs from accepted evidence")
        native = baseline.gate_proof(repo, build["delivery_commit"], gate_path)
        if native["tested_commit"] != build["delivery_commit"]:
            raise ValueError("publication gate must test the exact delivery commit")
        require_delivery_review(database, build)
        review = next(r for r in report["semantic_reviews"] if r.get("commit") == build["delivery_commit"]
                      and r.get("tree") == build["delivery_tree"])
        return {"build_id": build_id, "epoch_id": build["epoch_id"], "delivery_commit": build["delivery_commit"],
                "delivery_tree": build["delivery_tree"], "publication_base": build["publication_base"],
                "frozen_base": build["frozen_base"], "build_report_digest": build["report_digest"],
                "gate_digest": native["sha256"], "bundle_digest": report["delivery_bundle"]["sha256"],
                "review_job_id": review["job_id"], "review_receipt_digest": review["receipt_digest"]}


def require_completed_receipt(db, database, epoch_id, delivery_commit, receipt_digest, repo):
    """A lane's inventory promotion requires the existing publisher's durable proof."""
    if not receipt_digest:
        raise ValueError("lane completion requires a trusted publication receipt")
    receipt = read_json(artifact(db, receipt_digest))
    value = receipt.get("binding", {})
    proof = value.get("proof", {})
    build_id = proof.get("build_id")
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch-build' AND entity_id=? "
        "AND event_type='publication-completed' ORDER BY id DESC LIMIT 1", (build_id,)).fetchone()
    if (receipt.get("contract") != CONTRACT or receipt.get("kind") != "receipt"
            or receipt.get("outcome") not in {"published", "recovered"}
            or receipt.get("observed_main") != delivery_commit or proof.get("epoch_id") != epoch_id
            or proof.get("delivery_commit") != delivery_commit or value.get("database") != str(database.resolve())
            or value.get("branch") != BRANCH or value.get("expected_main") != proof.get("publication_base")
            or not event or json.loads(event[0]) != {"digest": receipt_digest, "binding_digest": store.canonical_digest(value)}):
        raise ValueError("lane completion publication receipt differs from its exact durable delivery")
    intent = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch-build' AND entity_id=? "
        "AND event_type='publication-intended' ORDER BY id DESC LIMIT 1", (build_id,)).fetchone()
    if not intent:
        raise ValueError("lane completion lacks its durable publication intent")
    retained_intent = json.loads(intent[0])
    intended = read_json(artifact(db, retained_intent["digest"]))
    if (retained_intent != {"digest": receipt.get("intent_digest"), "binding_digest": store.canonical_digest(value)}
            or intended.get("contract") != CONTRACT or intended.get("kind") != "intent" or intended.get("binding") != value
            or accepted_proof(database, build_id, repo) != proof):
        raise ValueError("lane completion requires the exact accepted publisher intent and proof")
    return receipt


def require_lane_publisher(database, build_id, token, owner, expected_main, *, remote_digest=None):
    with closing(store.connect(database)) as db:
        build = db.execute("SELECT epoch_id FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
        member = lane_epoch(db, build[0]) if build else None
        if member is None:
            if token is not None or owner is not None:
                raise ValueError("publisher lane token does not belong to this build")
            return
        if not token or not owner:
            raise ValueError("lane publication requires its explicit publisher token and owner")
        from card_agent_lane_publication import require_publisher
        lease = require_publisher(db, token, owner, expected_main)
        if (lease["build_id"], lease["lane_id"], lease["generation"]) != (build_id, member["lane_id"], member["generation"]):
            raise ValueError("publisher lease belongs to another lane delivery")
        if remote_digest is not None:
            from card_agent_lane_observation import require_observed_remote
            require_observed_remote(db, lease, remote_digest)


def binding(database, build_id, repo, expected_main, remote, branch):
    url = remote_url(repo, remote, branch)
    exact_commit(repo, expected_main)
    proof = accepted_proof(database, build_id, repo)
    if proof["publication_base"] != expected_main:
        raise ValueError("expected main differs from the accepted publication base; reconcile first")
    if subprocess.run(("git", "merge-base", "--is-ancestor", expected_main, proof["delivery_commit"]),
                      cwd=repo, env=environment(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        raise ValueError("publication must be a normal fast-forward of the expected main")
    if expected_main == proof["delivery_commit"]:
        raise ValueError("publication requires a new accepted delivery")
    return {"database": str(database.resolve()), "remote": remote, "remote_url_sha256": hashlib.sha256(url.encode()).hexdigest(),
            "branch": branch, "expected_main": expected_main, "proof": proof}, url


def fsync_directory(directory):
    descriptor = os.open(directory, os.O_RDONLY)
    try:
        os.fsync(descriptor)
    finally:
        os.close(descriptor)


def retain(path, data, mode=0o600):
    """Atomic, fsynced, immutable publication artifact (never overwrite)."""
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".publish-", delete=False) as output:
        temporary = Path(output.name)
        try:
            output.write(data)
            output.flush()
            os.fchmod(output.fileno(), mode)
            os.fsync(output.fileno())
            os.link(temporary, path)
            fsync_directory(path.parent)
        finally:
            temporary.unlink()


@contextmanager
def lock_file(path):
    descriptor = os.open(path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    try:
        info = os.fstat(descriptor)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o022:
            raise ValueError("publisher lock must be an operator-owned regular file")
        try:
            with flock(descriptor, blocking=False):
                yield
        except BlockingIOError as error:
            raise ValueError("another trusted publisher holds the publication lock") from error
    finally:
        os.close(descriptor)


@contextmanager
def locked(ledger, repo):
    ledger.mkdir(mode=0o700, parents=True, exist_ok=True)
    info = ledger.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o022:
        raise ValueError("publisher ledger must be an operator-owned, non-writable-by-others directory")
    common = Path(git(repo, "rev-parse", "--git-common-dir", env=environment(), timeout=60, config=("protocol.ext.allow=never",)))
    if not common.is_absolute():
        common = repo / common
    # One ledger serializes different publisher clones/databases; the common
    # Git lock also serializes worktrees even if their ledger arguments differ.
    with lock_file(ledger / "publisher.lock"), lock_file(common / "card-agent-publish.lock"):
        yield


def paths(ledger, value):
    identity = store.canonical_digest(value)
    return ledger / f"{identity}.intent.json", ledger / f"{identity}.receipt.json"


def retained_receipt(ledger, value):
    intent_path, receipt_path = paths(ledger, value)
    if not receipt_path.exists():
        return None
    intent = read_json(intent_path)
    receipt = read_json(receipt_path)
    if (intent.get("contract") != CONTRACT or intent.get("kind") != "intent" or intent.get("binding") != value
            or receipt.get("contract") != CONTRACT or receipt.get("kind") != "receipt"
            or receipt.get("binding") != value or receipt.get("intent_digest") != store.sha256(intent_path)
            or receipt.get("observed_main") != value["proof"]["delivery_commit"]
            or receipt.get("outcome") not in {"published", "recovered"}):
        raise ValueError("publication intent/receipt binding is missing or corrupt")
    return receipt


def verify_receipt(database, build_id, repo, ledger_dir, *, expected_main, remote="origin", branch=BRANCH):
    """Verify historical publication evidence without consulting today's tip."""
    value, _ = binding(database, build_id, repo, expected_main, remote, branch)
    receipt = retained_receipt(ledger_dir, value)
    if receipt is None:
        return None
    _, receipt_path = paths(ledger_dir, value)
    with closing(store.connect(database)) as db:
        prior = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch-build' AND entity_id=? "
                           "AND event_type='publication-completed' ORDER BY id DESC LIMIT 1", (build_id,)).fetchone()
        if prior is None:
            return None  # publish() repairs the receipt-before-event crash window.
        expected = {"digest": store.sha256(receipt_path), "binding_digest": store.canonical_digest(value)}
        if json.loads(prior[0]) != expected:
            raise ValueError("retained publication receipt differs from its durable event")
        artifact(db, expected["digest"])
    return receipt


def record(database, build_id, path, kind, *, entity_type="epoch-build", completed=None):
    encoded = read_json(path)
    file_digest = store.sha256(path)
    payload = {"digest": file_digest, "binding_digest": store.canonical_digest(encoded["binding"])}
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        prior = db.execute("SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? "
                           "AND event_type=? ORDER BY id DESC LIMIT 1", (entity_type, build_id, kind)).fetchone()
        if prior:
            if json.loads(prior[0]) != payload:
                raise ValueError("build already has different publication evidence")
            artifact(db, file_digest)
            if completed is not None:
                completed(db, encoded, file_digest)
            return
        if store.register_artifact(db, path, "application/json") != file_digest:
            raise ValueError("publication evidence changed while recording")
        artifact(db, file_digest)
        store.record_event(db, entity_type, build_id, kind, payload)
        if completed is not None:
            completed(db, encoded, file_digest)


def remote_main(repo, url):
    lines = git(repo, "ls-remote", "--refs", "--", url, BRANCH, env=environment(), timeout=60, config=("protocol.ext.allow=never",)).splitlines()
    if len(lines) != 1 or re.fullmatch(r"[0-9a-f]{40}\trefs/heads/main", lines[0]) is None:
        raise ValueError("trusted remote main is missing or ambiguous")
    return lines[0].split("\t")[0]


def remote_head(repo, remote="origin", branch=BRANCH):
    """Observe one exact trusted remote main before leasing new work."""
    return remote_main(repo, remote_url(repo, remote, branch))


def require_resolved_intents(ledger, remote_digest, *, current_path=None):
    """Under locked(), fence unresolved Git effects before new publication work."""
    for other in ledger.glob("*.intent.json"):
        prior = read_json(other)
        if (prior.get("contract") != CONTRACT or prior.get("kind") != "intent"
                or not isinstance(prior.get("binding"), dict)):
            raise ValueError("publisher ledger contains malformed retained intent")
        if other != current_path and prior["binding"].get("remote_url_sha256") == remote_digest:
            if retained_receipt(ledger, prior["binding"]) is None:
                raise ValueError("another publication intent is unresolved; reconcile it before new work")


def push(repo, url, ledger, value):
    hooks = ledger / "hooks"
    hooks.mkdir(mode=0o700, exist_ok=True)
    if hooks.is_symlink():
        raise ValueError("publisher hooks directory cannot be a symlink")
    hook = hooks / "pre-push"
    if not hook.exists():
        retain(hook, HOOK, 0o500)
    if hook.is_symlink() or hook.read_bytes() != HOOK or hook.stat().st_mode & 0o222:
        raise ValueError("trusted publisher pre-push hook changed")
    env = environment()
    env.update(CARD_PUBLISH_EXPECTED=value["expected_main"], CARD_PUBLISH_TARGET=value["proof"]["delivery_commit"])
    log_path = ledger / f"{store.canonical_digest(value)}.push-{uuid.uuid4().hex}.log"
    with log_path.open("xb") as log:
        try:
            completed = subprocess.run(("git", "-c", f"core.hooksPath={hooks.resolve()}",
                "-c", "protocol.ext.allow=never", "push", "--porcelain", "--no-follow-tags",
                "--recurse-submodules=no", "--", url, f"{value['proof']['delivery_commit']}:{BRANCH}"),
                cwd=repo, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=60)
        finally:
            log.flush()
            os.fsync(log.fileno())
            fsync_directory(ledger)
    if completed.returncode:
        raise ValueError(f"normal publication push failed; retain intent and reconcile remote: {log_path}")


def publish(database, build_id, repo, ledger_dir, *, expected_main, remote="origin", branch=BRANCH,
            lane_token=None, lane_owner=None):
    """Publish one accepted delivery; retries never overwrite main or history."""
    def guard(remote_digest=None):
        require_lane_publisher(database, build_id, lane_token, lane_owner, expected_main,
                               remote_digest=remote_digest)
    return _publish(repo, ledger_dir, expected_main,
        lambda: binding(database, build_id, repo, expected_main, remote, branch), guard,
        lambda path, kind: record(database, build_id, path, kind))


def _publish(repo, ledger_dir, expected_main, bind, guard, retain_event):
    """Shared trusted transport; callers supply checked, typed acceptance only."""
    ledger = ledger_dir.absolute()
    guard()
    with locked(ledger, repo):
        guard()
        value, url = bind()
        guard(value["remote_url_sha256"])
        intent_path, receipt_path = paths(ledger, value)
        receipt = retained_receipt(ledger, value)
        if receipt:
            retain_event(intent_path, "publication-intended")
            retain_event(receipt_path, "publication-completed")
            return receipt
        require_resolved_intents(ledger, value["remote_url_sha256"], current_path=intent_path)
        previous_intent = intent_path.exists()
        if previous_intent:
            intent = read_json(intent_path)
            if intent.get("contract") != CONTRACT or intent.get("kind") != "intent" or intent.get("binding") != value:
                raise ValueError("retained publication intent differs from this request")
        observed = remote_main(repo, url)
        delivery = value["proof"]["delivery_commit"]
        if observed != expected_main and not (previous_intent and observed == delivery):
            raise ValueError("remote main moved unexpectedly; stop and reconcile without force")
        if not previous_intent:
            retain(intent_path, store.canonical_json({"contract": CONTRACT, "kind": "intent", "binding": value,
                                                     "created_at": store.now()}).encode())
        retain_event(intent_path, "publication-intended")
        # Accepted artifacts are immutable, but check again after preparing the
        # durable intent so a changed receipt cannot authorize a later push.
        current, current_url = bind()
        if current != value or current_url != url:
            raise ValueError("accepted publication evidence changed before push")
        outcome = "recovered" if observed == delivery else "published"
        if observed != delivery:
            guard(value["remote_url_sha256"])
            push(repo, url, ledger, value)
        if remote_main(repo, url) != delivery:
            raise ValueError("remote moved after publication; retain intent and reconcile")
        receipt = {"contract": CONTRACT, "kind": "receipt", "binding": value,
                   "intent_digest": store.sha256(intent_path), "observed_main": delivery,
                   "outcome": outcome, "completed_at": store.now()}
        retain(receipt_path, store.canonical_json(receipt).encode())
        retain_event(receipt_path, "publication-completed")
        return receipt
