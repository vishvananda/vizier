"""Deliver the trusted proof verifier separately from its engine target.

The proof helper hashes itself, so leave its bytes and old cache keys unchanged.
This evidence names the workflow checkout that verifies the retained proof; it
does not invent the original executor commit of a reused cache/checkpoint.
"""

import hashlib
import json
from pathlib import Path
import subprocess

import card_agent_characterization as characterization

LABEL = "characterization-workflow-tooling"
LABELS = ("characterization-proof", "characterization-base-export", "characterization-source-export")
CONTRACT = "card-characterization-verifier-provenance-v1"
HELPER = "scripts/card_agent_characterization.py"
TEMPLATE = "scripts/card-agent-characterization-probe.rs"
SCOPE_LIMIT = ("These exact committed workflow files verify the paired proof. They are not the helper in the engine target, "
               "an assertion about the original cache producer, or runtime/production approval.")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def workflow():
    return Path(characterization.__file__).resolve().parents[1]


def capture(key):
    root = workflow()
    commit = characterization.git(root, "rev-parse", "HEAD")
    tree = characterization.git(root, "rev-parse", f"{commit}^{{tree}}")
    files = []
    for name, path, checksum in ((HELPER, Path(characterization.__file__), key["helper_sha256"]),
                                 (TEMPLATE, characterization.TEMPLATE, key["template_sha256"])):
        data = path.read_bytes()
        if path.is_symlink() or sha(data) != checksum or characterization.blob(root, commit, name) != data:
            raise ValueError("characterization verifier differs from its committed workflow tooling")
        files.append({"path": name, "sha256": checksum, "source_utf8": data.decode("utf-8")})
    if characterization.git(root, "rev-parse", "HEAD") != commit:
        raise ValueError("characterization verifier workflow changed during provenance capture")
    return {"contract": CONTRACT, "role": "trusted-workflow-proof-verifier", "workflow_commit": commit,
        "workflow_tree": tree, "helper_sha256": key["helper_sha256"], "template_sha256": key["template_sha256"], "files": files,
        "scope_limit": SCOPE_LIMIT}


def checked(entry, key, scope):
    """Revalidate retained tooling without relabeling it as today's executor."""
    from card_agent_review_evidence import decode_attachment
    decoded = decode_attachment(entry)
    envelope = json.loads(entry["content"])
    if decoded is None or decoded[0] != "characterization-workflow-tooling.json" or envelope.get("binding") != scope:
        raise ValueError("characterization tooling attachment changed its target binding")
    value = json.loads(decoded[1])
    if (value.get("contract") != CONTRACT or value.get("role") != "trusted-workflow-proof-verifier"
            or value.get("scope_limit") != SCOPE_LIMIT
            or value.get("helper_sha256") != key["helper_sha256"] or value.get("template_sha256") != key["template_sha256"]
            or envelope.get("tooling") != {name: item for name, item in value.items() if name != "files"}
            or [item.get("path") for item in value.get("files", [])] != [HELPER, TEMPLATE]
            or characterization.git(workflow(), "rev-parse", f"{value['workflow_commit']}^{{tree}}") != value["workflow_tree"]
            or subprocess.run(("git", "merge-base", "--is-ancestor", value["workflow_commit"], "HEAD"),
                              cwd=workflow(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode):
        raise ValueError("characterization tooling lacks its exact trusted workflow provenance")
    for item, checksum in zip(value["files"], (key["helper_sha256"], key["template_sha256"]), strict=True):
        data = item["source_utf8"].encode("utf-8")
        if item["sha256"] != checksum or sha(data) != checksum or characterization.blob(workflow(), value["workflow_commit"], item["path"]) != data:
            raise ValueError("retained characterization tooling bytes or digest changed")


def enrich(db, current):
    """Add one bounded attachment only when issuing a new proof boundary.

    The caller has recomputed all original items using require_refresh and exact
    export/target checks. Reuse an issued group verbatim so a workflow upgrade
    cannot change an existing review's identity or consume another model budget.
    """
    if not current:
        return current
    if [item["label"] for item in current] != list(LABELS):
        raise ValueError("characterization tooling requires the complete checked proof group")
    summary = json.loads(current[0]["content"])
    key, scope = summary["proof_key"], summary["binding"]
    for row in db.execute("SELECT job_json FROM jobs WHERE kind='semantic-review' AND json_extract(job_json,'$.base_ref')=? "
                          "ORDER BY created_at,id", (scope["target_commit"],)):
        entries = json.loads(row[0])["evidence"]
        original = [item for item in entries if item["label"] in LABELS]
        if original != current:
            continue
        extra = [item for item in entries if item["label"] == LABEL]
        if len(extra) > 1:
            raise ValueError("retained characterization tooling evidence is ambiguous")
        if extra:
            checked(extra[0], key, scope)
        return [*current, *extra]  # Legacy proof groups remain unchanged too.
    from card_agent_review_evidence import attachment, item
    value = capture(key)
    added = attachment(LABEL, "characterization-workflow-tooling.json",
                       json.dumps(value, sort_keys=True, separators=(",", ":")).encode(), scope)
    envelope = json.loads(added["content"])
    envelope["tooling"] = {name: item for name, item in value.items() if name != "files"}
    return [*current, item(LABEL, envelope)]
