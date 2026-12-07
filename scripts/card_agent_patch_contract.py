"""Shared immutable contract for reconciliation and maintenance patches."""

from dataclasses import dataclass
import json

import card_agent_contract as card
import card_agent_review as review
import card_agent_review_evidence as evidence
import card_agent_store as store


@dataclass(frozen=True)
class PatchContract:
    contract: str
    policy: str
    label: str
    guidance: str
    job_prefix: str
    lineage_prefix: str
    history_keys: frozenset[str] = frozenset()
    include_maintenance_cycle: bool = False

    def context(self, job):
        items = job["evidence"]
        if self.history_keys:
            labels = [item["label"] for item in items]
            if labels not in ([self.label, "reconciliation-subject"],
                              [self.label, "reconciliation-subject", "reconciliation-history"]):
                raise ValueError("maintenance approval requires its exact subject/history attachments")
        saved = json.loads(evidence.decode_attachment(items[1])[1])
        if len(items) == 3:
            history = json.loads(evidence.decode_attachment(items[2])[1])
            if (not self.history_keys or not isinstance(saved, dict) or not isinstance(history, dict)
                    or set(history) != self.history_keys or set(saved) & self.history_keys):
                raise ValueError("maintenance subject/history fields overlap or are incomplete")
            saved = {**saved, **history}
        if self.history_keys and len(review.canonical_bytes(saved)) > evidence.MAX_ATTACHMENT_BYTES:
            raise ValueError("maintenance full subject exceeds its retained transport bound")
        return json.loads(items[0]["content"]), saved

    def subject_items(self, saved, binding):
        """Encode the exact subject, splitting maintenance history for transport."""
        if self.history_keys:
            if len(review.canonical_bytes(saved)) > evidence.MAX_ATTACHMENT_BYTES:
                raise ValueError("maintenance full subject exceeds its retained transport bound")
            current = {key: value for key, value in saved.items() if key not in self.history_keys}
            history = {key: saved[key] for key in sorted(self.history_keys)}
            return [
                evidence.attachment("reconciliation-subject", "reconciliation-subject.json",
                                    review.canonical_bytes(current), binding),
                evidence.attachment("reconciliation-history", "reconciliation-history.json",
                                    review.canonical_bytes(history), binding),
            ]
        return [evidence.attachment("reconciliation-subject", "reconciliation-subject.json",
                                    review.canonical_bytes(saved), binding)]

    def parse_job(self, value):
        review.parse_readonly_job(value, self.contract, "astra-supervise", "supervisor")
        if not self.history_keys and [item["label"] for item in value["evidence"]] != [self.label, "reconciliation-subject"]:
            raise ValueError("reconciliation approval requires its complete subject")
        header, saved = self.context(value)
        identity = review.digest([review.digest(saved), header["patch"]])[:32]
        lineage = review.digest([saved["state"]["epoch"]["id"], saved["failed_build"]["id"]])[:32]
        if (header.get("policy") != self.policy or header.get("guidance") != self.guidance
                or header.get("subject_digest") != review.digest(saved)
                or header.get("patch", {}).get("parent") != saved["checkpoint"]["target"]
                or value["base_ref"] != header["patch"]["commit"]
                or value["scope"] != sorted(header["patch"]["files"])
                or value["job_id"] != self.job_prefix + identity
                or value["failure_fingerprint"] != saved["failed_build"]["id"]
                or value["lineage_id"] != self.lineage_prefix + lineage):
            raise ValueError("reconciliation approval identity or subject changed")
        return value

    def parse_result(self, value, job):
        self.parse_job(job)
        header, _ = self.context(job)
        expected = {"decision", "summary", "subject_digest", "patch_commit", "paths",
                    "tests", "compatibility", "evidence"}
        if not isinstance(value, dict) or set(value) != expected:
            raise ValueError("invalid reconciliation patch approval")
        if isinstance(value["paths"], dict):
            if value["paths"] != header["patch"]["files"]:
                raise ValueError("reconciliation paths map differs from the exact granted file proof")
            value = {**value, "paths": list(job["scope"])}
        card.bounded_text(value["summary"], "summary", 2000)
        if (value["decision"] not in {"approve", "refused"} or not value["summary"].strip()
                or value["subject_digest"] != header["subject_digest"] or value["patch_commit"] != job["base_ref"]
                or value["paths"] != job["scope"] or value["tests"] != header["patch"]["tests"]
                or value["compatibility"] != "unchanged"
                or value["evidence"] != [item["label"] for item in job["evidence"]]):
            raise ValueError("reconciliation approval cannot alter the exact patch, grant, tests or compatibility")
        return value

    def preserve_result(self, original, corrected, job=None):
        if job is not None:
            corrected = self.parse_result(corrected, job)
            if isinstance(original, dict) and isinstance(original.get("paths"), dict):
                original = self.parse_result(original, job)
        immutable = ("decision", "subject_digest", "patch_commit", "paths", "tests", "compatibility")
        if isinstance(original, dict) and any(key in original and original[key] != corrected.get(key) for key in immutable):
            raise ValueError("reconciliation format correction changed its substantive disposition")

    def preserve_result_for_job(self, original, corrected, job):
        """Context-aware normalization; the context-free hook stays conservative."""
        self.preserve_result(original, corrected, job)

    def packet(self, saved, patch):
        header = {
            "policy": self.policy,
            "subject_digest": review.digest(saved),
            "patch": patch,
            "guidance": self.guidance,
            "source_job_ids": [row["id"] for row in saved["state"]["jobs"]],
            "candidate_ids": saved["state"]["candidate_ids"],
            "failure": saved["failure_summary"],
            "failed_build_id": saved["failed_build"]["id"],
            "checkpoint": {key: saved["checkpoint"][key]
                           for key in ("target", "tree", "publication_base", "rebase_count")},
            "used_semantic_reviews": len(saved["prior_review_ids"]),
        }
        if self.include_maintenance_cycle:
            header["maintenance_cycle"] = saved["cycle"]
        content = store.canonical_json(header)
        binding = {"target_commit": patch["commit"], "target_tree": patch["tree"]}
        identity = review.digest([review.digest(saved), patch])[:32]
        lineage = review.digest([saved["state"]["epoch"]["id"], saved["failed_build"]["id"]])[:32]
        return self.parse_job({
            "contract": self.contract,
            "job_id": self.job_prefix + identity,
            "base_ref": patch["commit"],
            "execution_profile": "astra-supervise",
            "job_kind": "supervisor",
            "subject": "Approve exact reconciliation patch for " + saved["state"]["epoch"]["id"],
            "scope": sorted(patch["files"]),
            "questions": [f"Follow {self.label}.guidance; do not edit or waive a gate."],
            "evidence": [
                {"label": self.label, "content": content, "sha256": evidence.sha256(content.encode())},
                *self.subject_items(saved, binding),
            ],
            "lineage_id": self.lineage_prefix + lineage,
            "failure_fingerprint": saved["failed_build"]["id"],
        })
