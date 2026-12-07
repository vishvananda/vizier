"""Transport a long retained epoch without changing its authority snapshot."""

import copy
import hashlib
import json
import tempfile
from pathlib import Path
import unittest

import card_agent_integration_maintenance_contract as contract
import card_agent_review as review
import card_agent_review_evidence as evidence


def record(kind, index, hashes, padding):
    return {"id": f"{kind}-{index}", "status": "retained", "path": ("retained/history/" * padding),
            **{f"proof_{n}_json": {"sha256": hashlib.sha256(f"{kind}-{index}-{n}".encode()).hexdigest()}
               for n in range(hashes)}}


def long_subject():
    # The live B15 transport had 15 builds, 35 jobs, 48 attempts, 26 epoch
    # receipts and six reviews: 140,687 raw bytes, 33,212 compressed/base64.
    # Keep that row shape with deterministic high-entropy receipt digests;
    # do not copy user queue contents or registered artifact paths into tests.
    return {"state": {"epoch": {"id": "epoch-0006"}, "jobs": [{"id": f"candidate-job-{n}"} for n in range(3)],
                      "candidate_ids": [f"candidate-{n}" for n in range(3)],
                      "audit": [record("state", n, 8, 24) for n in range(32)]},
            "builds": [record("build", n, 3, 32) for n in range(15)],
            "prior_jobs": [record("job", n, 5, 20) for n in range(35)],
            "prior_attempts": [record("attempt", n, 4, 17) for n in range(48)],
            "prior_reviews": [record("review", n, 3, 18) for n in range(6)],
            "prior_events": [record("event", n, 2, 8) for n in range(26)],
            "prior_review_ids": [f"review-{n}" for n in range(6)],
            "failed_build": {"id": "epoch-0006:build-15"},
            "checkpoint": {"target": "a" * 40, "tree": "b" * 40, "publication_base": "c" * 40, "rebase_count": 1},
            "failure_summary": {"failed_stages": [{"name": "workspace-tests", "result_code": 1}], "log_tail": "Original failure evidence"},
            "cycle": 1}


class MaintenanceTransportTests(unittest.TestCase):
    def setUp(self):
        self.saved = long_subject()
        self.patch = {"commit": "d" * 40, "parent": "a" * 40, "tree": "e" * 40,
                      "files": {"crates/vizier-magic/src/game/fixture_assets.rs": {"before": "f" * 40, "after": "1" * 40}},
                      "tests": ["vizier-magic::game::fixture_assets::tests::resolves_fixture_assets"]}
        self.binding = {"target_commit": self.patch["commit"], "target_tree": self.patch["tree"]}

    def test_long_epoch_round_trips_with_unchanged_full_digest_and_limits(self):
        data = review.canonical_bytes(self.saved)
        self.assertGreater(len(data), 100000)
        with self.assertRaisesRegex(ValueError, "32 KiB"):
            evidence.attachment("reconciliation-subject", "reconciliation-subject.json", data, self.binding)
        job = contract._packet(self.saved, self.patch)
        header, decoded = contract.context(job)
        self.assertEqual(decoded, self.saved)
        self.assertEqual(header["subject_digest"], review.digest(self.saved))
        self.assertEqual(job["job_id"], "maintenance-patch-" + review.digest([review.digest(self.saved), self.patch])[:32])
        self.assertEqual(len(job["evidence"]), 3)
        self.assertTrue(all(len(item["content"]) <= 32000 for item in job["evidence"]))
        with tempfile.TemporaryDirectory() as temporary:
            items = evidence.materialize(job["evidence"], Path(temporary) / "evidence", **self.binding)
            current = json.loads(Path(items[1]["attachment"]["path"]).read_text())
            history = json.loads(Path(items[2]["attachment"]["path"]).read_text())
            self.assertEqual({**current, **history}, self.saved)

    def test_missing_reordered_overlapping_and_changed_history_fail_closed(self):
        job = contract._packet(self.saved, self.patch)
        for mutation in ("missing", "reordered", "overlap", "changed"):
            changed = copy.deepcopy(job)
            if mutation == "missing":
                changed["evidence"].pop()
            elif mutation == "reordered":
                changed["evidence"][1:] = reversed(changed["evidence"][1:])
            else:
                history = json.loads(evidence.decode_attachment(changed["evidence"][2])[1])
                if mutation == "overlap":
                    history["state"] = {}
                else:
                    history["prior_attempts"][0]["status"] = "rewritten"
                changed["evidence"][2] = evidence.attachment("reconciliation-history", "reconciliation-history.json",
                                                           review.canonical_bytes(history), self.binding)
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                contract.parse_job(changed)

    def test_legacy_single_attachment_and_total_bound_remain_supported(self):
        saved = {**self.saved, **{key: [] for key in contract.HISTORY_KEYS}}
        saved["state"] = {"epoch": {"id": "epoch-0006"}, "jobs": [{"id": "job"}], "candidate_ids": ["candidate"]}
        job = contract._packet(saved, self.patch)
        job["evidence"][1:] = [evidence.attachment("reconciliation-subject", "reconciliation-subject.json",
                                                  review.canonical_bytes(saved), self.binding)]
        self.assertEqual(contract.context(contract.parse_job(job))[1], saved)
        oversized = {**saved, "oversized": "x" * evidence.MAX_ATTACHMENT_BYTES}
        with self.assertRaisesRegex(ValueError, "full subject exceeds"):
            contract._packet(oversized, self.patch)


if __name__ == "__main__":
    unittest.main()
