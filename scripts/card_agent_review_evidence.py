"""Deliver bounded, source-bound review evidence through existing text items."""

from __future__ import annotations

import base64
from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import zlib

import card_agent_characterization as characterization
import card_agent_store as store
from card_agent_store import sha256_bytes as sha256

ATTACHMENT = "card-review-evidence-artifact-v1"
MAX_ATTACHMENT_BYTES = 256 * 1024


def item(label: str, value: dict) -> dict:
    content = store.canonical_json({"label": label, **value})
    if len(content) > 32000:
        raise ValueError(f"review evidence exceeds 32 KiB: {label}")
    return {"label": label, "content": content, "sha256": store.sha256_bytes(content.encode())}


def attachment(label: str, name: str, data: bytes, binding: dict) -> dict:
    if not 0 < len(data) <= MAX_ATTACHMENT_BYTES:
        raise ValueError("review attachment exceeds 256 KiB")
    return item(label, {"contract": ATTACHMENT, "binding": binding, "artifact": {
        "name": name, "sha256": store.sha256_bytes(data), "size_bytes": len(data),
        "encoding": "zlib+base64", "data": base64.b64encode(zlib.compress(data, 9)).decode(),
    }})


def decode_attachment(evidence: dict) -> tuple[str, bytes] | None:
    """Decode only the bounded JSON attachment envelope; text items stay unchanged."""
    if store.sha256_bytes(evidence["content"].encode()) != evidence["sha256"]:
        raise ValueError("review evidence digest mismatch")
    try:
        value = json.loads(evidence["content"])
    except json.JSONDecodeError:
        return None
    if not isinstance(value, dict) or value.get("contract") != ATTACHMENT:
        return None
    artifact = value.get("artifact", {})
    if (value.get("label") != evidence["label"] or not isinstance(artifact, dict)
            or not isinstance(artifact.get("name"), str) or not isinstance(artifact.get("data"), str)
            or not re.fullmatch(r"[a-z0-9][a-z0-9._-]{0,80}\.json", artifact.get("name", ""))
            or not isinstance(artifact.get("sha256"), str) or not re.fullmatch(r"[0-9a-f]{64}", artifact["sha256"])
            or artifact.get("encoding") != "zlib+base64"
            or type(artifact.get("size_bytes")) is not int
            or not 0 < artifact["size_bytes"] <= MAX_ATTACHMENT_BYTES):
        raise ValueError("invalid review attachment envelope")
    try:
        compressed = base64.b64decode(artifact["data"], validate=True)
        decoder = zlib.decompressobj()
        data = decoder.decompress(compressed, MAX_ATTACHMENT_BYTES + 1)
    except (ValueError, TypeError, zlib.error) as error:
        raise ValueError("invalid compressed review attachment") from error
    if (not decoder.eof or decoder.unused_data or decoder.unconsumed_tail
            or len(data) != artifact["size_bytes"] or store.sha256_bytes(data) != artifact["sha256"]):
        raise ValueError("review attachment size or digest mismatch")
    json.loads(data)
    return artifact["name"], data


def materialize(evidence: list[dict], directory: Path, *, target_commit: str | None = None,
                target_tree: str | None = None) -> list[dict]:
    directory.mkdir()
    result = []
    for number, value in enumerate(evidence):
        decoded = decode_attachment(value)
        if decoded and target_commit is not None:
            scope = json.loads(value["content"]).get("binding", {})
            if scope.get("target_commit") != target_commit or scope.get("target_tree") != target_tree:
                raise ValueError("review attachment names a different target commit or tree")
        path = directory / f"{number}.txt"
        path.write_text(value["content"])
        entry = {"label": value["label"], "path": str(path), "sha256": value["sha256"]}
        if decoded:
            name, data = decoded
            path = directory / f"{number}-{name}"
            path.write_bytes(data)
            entry["attachment"] = {"path": str(path), "sha256": store.sha256_bytes(data), "size_bytes": len(data)}
        result.append(entry)
    return result


def retained(db, metadata: dict) -> bytes:
    from card_agent_epoch_checkpoint import artifact
    return artifact(db, metadata["sha256"]).read_bytes()


def binding(repo: Path, base: str, target: str) -> dict:
    return {"base_commit": base, "base_tree": characterization.git(repo, "rev-parse", f"{base}^{{tree}}"),
            "target_commit": target, "target_tree": characterization.git(repo, "rev-parse", f"{target}^{{tree}}")}


def characterization_items(db, repo: Path, scope: dict, stages: list[dict], *,
                           epoch: dict | None = None, contexts: list[dict] | None = None) -> list[dict]:
    if (binding(repo, scope["base_commit"], scope["target_commit"]) != scope
            or characterization.git(repo, "rev-parse", "HEAD") != scope["target_commit"]):
        raise ValueError("characterization evidence does not match the current target binding")
    # The trusted runner attaches this typed payload only to a successful
    # characterization command. Stage labels describe placement, not authority;
    # always validate the latest payload without falling back to older proof.
    matching = [stage for stage in stages if stage.get("status") == "passed" and stage.get("characterization_artifacts")]
    changed = characterization.git(repo, "diff", "--name-only", scope["base_commit"], scope["target_commit"],
                                   "--", characterization.BASELINE)
    if not matching:
        if changed:
            raise ValueError("changed characterization baseline lacks delivered proof")
        return []
    artifacts = {Path(value["path"]).name: value for value in matching[-1]["characterization_artifacts"]}
    record = json.loads(retained(db, artifacts["characterization-refresh.json"]))
    if isinstance(record, dict) and record.get("contract") == "card-characterization-codec-transition-refresh-v1":
        return codec_transition_items(db, repo, scope, artifacts, record, epoch, contexts)
    if not isinstance(record, dict) or record.get("contract") not in {characterization.REFRESH_CONTRACT,
                                                                      characterization.REBASELINE_CONTRACT}:
        raise ValueError("characterization evidence has an invalid refresh record contract")
    if record["base_commit"] != scope["base_commit"]:
        raise ValueError("characterization evidence uses another accepted base")
    proof_bytes = retained(db, record["proof"])
    from card_agent_epoch_checkpoint import artifact
    local_record = {**record, "proof": {**record["proof"], "path": str(artifact(db, record["proof"]["sha256"]))}}
    characterization.require_refresh(repo, local_record)
    proof = json.loads(proof_bytes)
    base_bytes, source_bytes = retained(db, record["base_probe"]), retained(db, record["source_probe"])
    if json.loads(base_bytes) != proof["base"] or json.loads(source_bytes) != proof["source"]:
        raise ValueError("characterization exports differ from retained paired proof")
    scope = {**scope, "source_commit": record["source_commit"], "source_tree": proof["key"]["source_tree"]}
    summary = {
        "binding": scope, "proof_sha256": store.sha256_bytes(proof_bytes), "proof_key": proof["key"],
        "refresh_record_sha256": artifacts["characterization-refresh.json"]["sha256"],
        "base_export_sha256": store.sha256_bytes(base_bytes), "source_export_sha256": store.sha256_bytes(source_bytes),
        "normalization": "Only match_header.cardpack_hash becomes zero256; ruleset_hash and all other fields remain unchanged.",
        "checked": {"accepted_baseline_reproduced": True, "identities_and_order_equal": True,
                    "command_traces_equal": True, "event_chains_equal": True,
                    "normalized_canonical_state_hashes_equal": True, "full_normalized_snapshot_bytes_equal": True},
        "target_baseline_sha256": record["baseline_sha256"],
        "scope_limit": "These 24 existing cases prove the snapshot refresh; this does not certify other runtime behavior or performance.",
        "cases": [{**{key: old[key] for key in characterization.IDENTITY},
                   "normalized_wire_state_sha256": old["normalized_wire_state_sha256"]}
                  for old, new in zip(proof["base"]["cases"], proof["source"]["cases"], strict=True)],
    }
    return [item("characterization-proof", summary),
            attachment("characterization-base-export", "base-probe.json", base_bytes, scope),
            attachment("characterization-source-export", "source-probe.json", source_bytes, scope)]


def codec_transition_items(db, repo, scope, artifacts, record, epoch, contexts):
    """Expose the separate approved codec change; never relabel it as v1."""
    import card_agent_characterization_authority as authority
    import card_agent_codec_transition as codec
    import card_agent_reports as reports
    from card_agent_epoch_checkpoint import artifact

    if not epoch or not contexts:
        raise ValueError("codec-transition review requires its exact selected epoch candidates")
    if record["base_commit"] != scope["base_commit"]:
        raise ValueError("codec-transition evidence uses another accepted base")
    resolved = authority.resolve_many(db, [value["candidate"]["id"] for value in contexts], repo,
                                      record["base_commit"], record["source_commit"], epoch_id=epoch["id"])
    if resolved is None:
        raise ValueError("codec-transition review lacks retained candidate authority")
    bound = authority.require_authority(resolved, repo, record["base_commit"], record["source_commit"])
    local_record = {**record, **{role: reports.describe(artifact(db, record[role]["sha256"]))
                               for role in ("proof", "base_probe", "source_probe")}}
    codec.require_refresh(repo, local_record, authority=resolved)
    proof_bytes = retained(db, record["proof"])
    proof = json.loads(proof_bytes)
    base_bytes, source_bytes = retained(db, record["base_probe"]), retained(db, record["source_probe"])
    if json.loads(base_bytes) != proof["base"] or json.loads(source_bytes) != proof["source"]:
        raise ValueError("codec-transition exports differ from retained paired proof")
    scope = {**scope, "source_commit": record["source_commit"], "source_tree": proof["key"]["source_tree"]}
    summary = {
        "binding": scope, "proof_sha256": store.sha256_bytes(proof_bytes), "proof_key": proof["key"],
        "refresh_record_sha256": artifacts["characterization-refresh.json"]["sha256"],
        "base_export_sha256": store.sha256_bytes(base_bytes), "source_export_sha256": store.sha256_bytes(source_bytes),
        "authority_digest": bound["authority_digest"], "normalization": record["normalization"],
        "normalization_limit": "Only match_header.cardpack_hash becomes zero256 and the exact approved state_codec_version pair is mapped to its declared common version. No other header, event, ruleset or state field is normalized.",
        "checked": {"retained_astra_compatibility_authority": True, "accepted_baseline_reproduced": True,
                    "identities_and_order_equal": True, "command_traces_equal": True, "event_chains_equal": True,
                    "normalized_canonical_state_hashes_equal": True, "full_normalized_snapshot_bytes_equal": True},
        "target_baseline_sha256": record["baseline_sha256"],
        "scope_limit": "This separate authority-bound codec-transition proof covers the 24 existing cases, not unchanged raw codec headers or canonical state hashes. It does not prove a generic migration, all runtime behavior, performance, acceptance or publication. The attached retained Astra decision and manifest delimit the approved change; proof-key tooling identifies the verifier, not the engine target.",
        "cases": [{**{key: old[key] for key in characterization.IDENTITY},
                   "base_state_hash": old["state_hash"], "source_state_hash": new["state_hash"],
                   "normalized_wire_state_sha256": old["normalized_wire_state_sha256"]}
                  for old, new in zip(proof["base"]["cases"], proof["source"]["cases"], strict=True)],
    }
    return [item("codec-transition-characterization-proof", summary),
            attachment("codec-transition-base-export", "codec-base-probe.json", base_bytes, scope),
            attachment("codec-transition-source-export", "codec-source-probe.json", source_bytes, scope),
            attachment("codec-transition-authority", "codec-transition-authority.json",
                       store.canonical_json(bound).encode(), scope),
            *codec_tooling_items(proof["key"], scope)]


def codec_tooling_items(key, scope):
    """Deliver the proof's pinned workflow, never relabel it as the engine.

    One provenance header names every file and digest; each source follows
    as its own attachment, since together they outgrow one evidence item."""
    import card_agent_codec_transition as codec
    workflow = codec.SCRIPTS.parent
    if (set(key["tools"]) != {"scripts/" + name for name in codec.TOOLS}
            or characterization.git(workflow, "rev-parse", key["workflow_commit"] + "^{tree}") != key["workflow_tree"]):
        raise ValueError("codec tooling differs from its complete workflow proof key")
    characterization.git(workflow, "merge-base", "--is-ancestor", key["workflow_commit"], "HEAD")
    files = []
    for name in codec.TOOLS:
        path = "scripts/" + name
        data = characterization.blob(workflow, key["workflow_commit"], path)
        if store.sha256_bytes(data) != key["tools"][path]:
            raise ValueError("codec tooling source differs from its proof digest")
        files.append((path, data))
    header = attachment("codec-transition-workflow-tooling", "codec-transition-workflow-tooling.json",
        store.canonical_json({"contract": "card-codec-transition-verifier-provenance-v2",
            "role": "trusted-workflow-proof-verifier", "workflow_commit": key["workflow_commit"],
            "workflow_tree": key["workflow_tree"],
            "files": [{"path": path, "sha256": key["tools"][path],
                       "evidence_label": "codec-transition-workflow-tooling:" + path} for path, _ in files],
            "scope_limit": "These exact workflow sources produced and verify the retained codec proof. They are not the helper in the engine target and do not grant runtime, migration or publication approval."}).encode(), scope)
    return [header, *(attachment("codec-transition-workflow-tooling:" + path, Path(path).name + ".json",
                                 store.canonical_json({"path": path, "sha256": key["tools"][path],
                                                       "source_utf8": data.decode("utf-8")}).encode(), scope)
                      for path, data in files)]


def approval_items(db, epoch: dict, contexts: list[dict], scope: dict) -> list[dict]:
    from card_agent_epoch_checkpoint import artifact
    from card_agent_repair_approval import require_retained
    selected = {context["candidate"]["id"]: context for context in contexts}
    lineage = {candidate_id: {candidate_id: []} for candidate_id in selected}
    result = []
    rows = list(db.execute("SELECT id,payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                           "AND event_type='epoch-repair-applied' ORDER BY id DESC LIMIT 65", (epoch["id"],)))
    if len(rows) > 64:
        raise ValueError("repair approval lineage exceeds 64 applied events")
    for row in rows:
        payload = json.loads(row["payload_json"])
        covered = {pair["new"]: lineage[pair["new"]] for pair in payload["replacements"] if pair["new"] in lineage}
        for pair in payload["replacements"]:
            if pair["new"] in covered:
                lineage.setdefault(pair["old"], {}).update({descendant: [
                    {"event_id": row["id"], **pair}, *path,
                ] for descendant, path in covered[pair["new"]].items()})
        if not covered or not payload.get("owner_approval"):
            continue
        manifest_bytes = artifact(db, payload["manifest_digest"]).read_bytes()
        manifest = json.loads(manifest_bytes)
        if manifest["epoch_id"] != epoch["id"]:
            raise ValueError("owner approval belongs to another epoch")
        require_retained(db, manifest, payload)
        jobs = {value["job"]["job_id"]: value["job"] for value in manifest["replacements"]}
        for candidate_id in covered:
            if candidate_id in selected:
                context = selected[candidate_id]
                if store.canonical_json(jobs.get(context["job"]["job_id"])) != store.canonical_json(context["job"]):
                    raise ValueError("owner approval does not cover the selected candidate job")
            else:
                prior = db.execute("SELECT job_id,base_commit FROM candidates WHERE id=?", (candidate_id,)).fetchone()
                if prior is None or prior["job_id"] not in jobs or jobs[prior["job_id"]]["base_ref"] != prior["base_commit"]:
                    raise ValueError("prior owner approval does not match replacement ancestry")
        inherited = any(candidate_id not in selected for candidate_id in covered)
        label = f"owner-approval-{payload['manifest_digest'][:12]}-{row['id']}"
        result.extend([item(label, {"binding": scope, "epoch_id": epoch["id"], "event_id": row["id"],
                                   "approved_candidate_ids": sorted(covered), "selected_replacement_lineage": covered,
                                   "coverage": "prior-replacement-scope" if inherited else "selected-job-scope",
                                   "owner_approval": payload["owner_approval"],
                                   "scope_limit": "The owner decision covers only the attached prior manifest. Replacement ancestry supplies context, not new job authority or implementation approval."}),
                       attachment(f"{label}-manifest", "repair-manifest.json", manifest_bytes, scope)])
    return result


def performance_items(db, contexts: list[dict], repo: Path, scope: dict) -> list[dict]:
    from card_agent_epoch_checkpoint import artifact
    result = []
    for context in contexts:
        workloads = context["job"]["evidence"]["performance_workloads"]
        if not workloads:
            continue
        candidate = context["candidate"]
        row = db.execute("SELECT report_digest FROM validations WHERE candidate_id=? AND status='passed' "
                         "ORDER BY validation_number DESC LIMIT 1", (candidate["id"],)).fetchone()
        if row is None or not row["report_digest"]:
            raise ValueError("candidate performance lacks retained independent validation")
        verification = json.loads(artifact(db, row["report_digest"]).read_bytes())
        if (verification.get("status") != "passed" or verification.get("candidate_commit") != candidate["commit_hash"]
                or verification.get("candidate_tree") != candidate["tree_hash"]
                or verification.get("base_commit") != candidate["base_commit"]
                or verification.get("bundle_sha256") != candidate["bundle_digest"]):
            raise ValueError("candidate validation evidence is stale")
        artifacts = {Path(value["path"]).name: value for value in verification["retained_artifacts"]}
        publication = json.loads(retained(db, artifacts["validation-publication.json"]))
        if (publication.get("status") != "prepared" or publication["candidate_commit"] != candidate["commit_hash"]
                or publication["candidate_tree"] != candidate["tree_hash"]):
            raise ValueError("candidate publication evidence is stale")
        for workload in workloads:
            metadata = artifacts[f"performance-{workload}.json"]
            measured = json.loads(retained(db, metadata))
            revision = measured["source"]["revision"]
            tree = characterization.git(repo, "rev-parse", f"{revision}^{{tree}}")
            if (measured["source"].get("dirty") is not False or revision != publication["validation_commit"]
                    or tree != publication["validation_tree"]):
                raise ValueError("performance measurement does not match its validated source")
            result.append(item(f"candidate-performance-{candidate['id']}-{workload}", {
                "binding": scope, "candidate_id": candidate["id"], "candidate_commit": candidate["commit_hash"],
                "candidate_tree": candidate["tree_hash"], "validation_report_sha256": row["report_digest"],
                "validation_status": "passed", "publication_report_sha256": artifacts["validation-publication.json"]["sha256"],
                "performance_report_sha256": metadata["sha256"], "measured_tree": tree,
                "coverage": "exact-target-tree" if tree == scope["target_tree"] else "candidate-only",
                "scope_limit": "Measured workload data, not a paired before/after performance comparison. Candidate-only data does not prove a changed combined target.",
                "measurement": measured,
            }))
    return result


def foundation_items(db, epoch: dict, contexts: list[dict], scope: dict) -> list[dict]:
    """Deliver the existing fresh-source authority for the exact selected job."""
    from card_agent_epoch_checkpoint import artifact
    import card_agent_foundation_admission as admission
    import card_agent_foundation_intake_contract as contract
    import card_agent_lanes as lanes
    from card_agent_review import digest
    from card_agent_workset_claim import proof, workset

    result = []
    for context in contexts:
        job, candidate = context["job"], context["candidate"]
        entry = workset(db, job["job_id"])
        event = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                           (job["job_id"], admission.ADMITTED)).fetchone()
        plan_row = db.execute("SELECT job_json FROM jobs WHERE id=?", (entry["review_job_id"],)).fetchone() if entry else None
        if not event and (not plan_row or json.loads(plan_row[0]).get("contract") != contract.CONTRACT):
            continue
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
        selected = db.execute("SELECT c.* FROM candidates c JOIN epoch_candidates e ON e.candidate_id=c.id "
            "WHERE e.epoch_id=? AND e.disposition='selected' AND c.id=?", (epoch["id"], candidate["id"])).fetchone()
        if (not event or not entry or not row or not selected or dict(selected) != candidate
                or selected["job_id"] != job["job_id"] or selected["status"] != "verified"
                or row["status"] != "verified-candidate" or json.loads(row["job_json"]) != job
                or not proof(db, entry, row)):
            raise ValueError("foundation review evidence differs from its selected candidate or admission proof")
        plan = contract.parse_job(json.loads(plan_row[0]))
        header, _ = contract.context(plan)
        member = lanes.epoch_membership(db, epoch["id"])
        if (not member or (member["lane_id"], member["generation"]) != (header["lane"]["id"], header["lane"]["generation"])
                or selected["base_commit"] != plan["base_ref"]):
            raise ValueError("foundation review evidence belongs to another lane or candidate base")
        checksum = json.loads(event[0])["receipt_digest"]
        admitted_bytes = artifact(db, checksum).read_bytes()
        admitted = json.loads(admitted_bytes)
        decision_bytes = artifact(db, admitted["review_receipt_digest"]).read_bytes()
        decision = json.loads(decision_bytes)["result"]
        label = f"foundation-approval-{candidate['id']}"
        result.extend([
            item(label, {"binding": scope, "epoch_id": epoch["id"], "candidate_id": candidate["id"],
                "candidate_commit": candidate["commit_hash"], "candidate_tree": candidate["tree_hash"],
                "candidate_base": candidate["base_commit"], "candidate_bundle_sha256": candidate["bundle_digest"],
                "job_id": job["job_id"], "job_digest": digest(job), "lane": header["lane"],
                "authority": admitted["authority"], "source_id": admitted["source_id"],
                "source_digest": header["source_digest"], "review_job_id": plan["job_id"], "review_job_digest": digest(plan),
                "approved_by": f"astra:{plan['job_id']}", "source_decision": decision["decision"],
                "admission_receipt_sha256": checksum, "review_receipt_sha256": admitted["review_receipt_digest"],
                "compatibility_decision": decision["compatibility"], "coverage": "selected-job-scope",
                "scope_limit": "Delegated authority covers only the attached admitted assignment. This is not proof of candidate behavior, combined-tree compatibility, validation or publication."}),
            attachment(f"{label}-admission", "foundation-admission.json", admitted_bytes, scope),
            attachment(f"{label}-decision", "foundation-decision.json",
                store.canonical_json({"review_receipt_json": decision_bytes.decode("utf-8"),
                    "review_job": plan, "implementation_job": job}).encode(), scope),
        ])
    return result


def bundle_approvals(values: list[dict], scope: dict, number: int = 0) -> dict:
    """Keep original envelopes and readable manifest bytes within existing limits."""
    entries = []
    for value in values:
        decoded = decode_attachment(value)  # Recheck even ordinary item digests.
        content = json.loads(value["content"])
        if not value["label"].startswith("owner-approval-") or content.get("binding") != scope:
            raise ValueError("approval bundle differs from its target binding")
        entries.append({"original": value, "value": content,
                        "artifact_json": decoded[1].decode("utf-8") if decoded else None})
    return attachment(f"retained-owner-approvals-{number}", "owner-approvals.json",
        store.canonical_json({"binding": scope, "entries": entries,
            "scope_limit": "All original approval scopes and limitations apply; this transport grants no new authority."}).encode(), scope)


def epoch_items(database: Path, epoch: dict, contexts: list[dict], repo: Path,
                base: str, target: str, stages: list[dict]) -> list[dict]:
    scope = binding(repo, base, target)
    if characterization.git(repo, "rev-parse", "HEAD") != target:
        raise ValueError("review evidence requires the exact current target")
    with closing(store.connect(database)) as db:
        from card_agent_epoch_performance import items as exact_performance_items
        retained = exact_performance_items(db, epoch["id"], scope)
        if retained is not None:
            return retained
        from card_agent_policy_evidence import items as policy_items
        from card_agent_characterization_provenance import enrich
        characterized = characterization_items(db, repo, scope, stages, epoch=epoch, contexts=contexts)
        if not characterized or characterized[0]["label"] != "codec-transition-characterization-proof":
            characterized = enrich(db, characterized)
        approvals = approval_items(db, epoch, contexts, scope)
        result = [*characterized,
                  *approvals,
                  *foundation_items(db, epoch, contexts, scope),
                  *performance_items(db, contexts, repo, scope),
                  *policy_items(db, repo, scope)]
    # Leave room for both the integration boundary and declared performance.
    if len(result) > 14 and len(approvals) > 1:
        bundles = [bundle_approvals(approvals[i:i + 2], scope, i // 2)
                   for i in range(0, len(approvals), 2)]
        result = [*characterized, *bundles,
                  *result[len(characterized) + len(approvals):]]
    if len(result) > 15:
        raise ValueError("review evidence exceeds 16 items including integration boundary; split the epoch")
    return result
