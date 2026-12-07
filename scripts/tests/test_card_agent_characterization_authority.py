"""Real admitted Astra receipts supply, but do not prove, codec transitions."""

from contextlib import closing
import copy
from dataclasses import replace
import json
import unittest
from unittest import mock

import test_card_agent_foundation_authority as foundations
import test_card_agent_epoch_repair as epoch_tests
import card_agent_characterization_authority as authority
import card_agent_store as store
from card_agent_profiles import lane_receipt


def topology(codec=44, event=32, profile=30):
    return (f"pub const MTG_STATE_CODEC_VERSION: CodecVersion = CodecVersion({codec});\n"
            f"pub const MTG_EVENT_CODEC_VERSION: CodecVersion = CodecVersion({event});\n"
            f"pub const MTG_STATE_HASH_PROFILE: u32 = {profile};\n")


def fixture(test, *, boundaries=None):
    """Shared with review evidence tests; bridge/admission are not mocked."""
    original = epoch_tests.create_repo
    def create(root):
        repo, _ = original(root)
        path = repo / authority.TOPOLOGY
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(topology())
        for name in authority.LEDGERS:
            path = repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('{}\n')
        epoch_tests.run(("git", "add", "."), repo)
        epoch_tests.run(("git", "commit", "--quiet", "-m", "Pin codec fixture"), repo)
        return repo, epoch_tests.output(("git", "rev-parse", "HEAD"), repo)
    saved = foundations.FoundationAuthorityTests()
    with mock.patch.object(epoch_tests, "create_repo", side_effect=create):
        saved.setUp()
    test.addCleanup(saved.doCleanups)
    plan, result = saved.proposal()
    assignment = result["replacements"][0]["assignment"]
    if boundaries is not None:
        assignment["claims"]["serialized_boundaries"] = boundaries
        result["compatibility"]["boundaries"] = boundaries
    assignment["path_grant"]["exact"].append(authority.TOPOLOGY)
    assignment["path_grant"]["max_changed_files"] = len(assignment["path_grant"]["exact"])
    _, payload = saved.admit(plan, result)
    saved.authority_payload = payload
    saved.authority_plan = plan
    return saved


def candidate(saved, *, codec=45, event=32, profile=30, extra=None):
    epoch_tests.run(("git", "checkout", "--quiet", "--detach", saved.base), saved.repo)
    (saved.repo / authority.TOPOLOGY).write_text(topology(codec, event, profile))
    changed = [authority.TOPOLOGY]
    if extra:
        (saved.repo / extra).write_text("outside the approved grant\n")
        changed.append(extra)
    epoch_tests.run(("git", "add", "."), saved.repo)
    epoch_tests.run(("git", "commit", "--quiet", "--allow-empty", "-m", "Implement approved codec"), saved.repo)
    commit = epoch_tests.output(("git", "rev-parse", "HEAD"), saved.repo)
    bundle = saved.root / f"codec-{codec}-{event}-{profile}.bundle"
    epoch_tests.run(("git", "bundle", "create", str(bundle), "HEAD"), saved.repo)
    value = {"base_commit": saved.base, "commit": commit,
             "tree": epoch_tests.output(("git", "rev-parse", "HEAD^{tree}"), saved.repo),
             "bundle": str(bundle), "bundle_sha256": store.sha256(bundle), "changed_paths": changed}
    job = saved.manifest["replacements"][0]["job"]
    with closing(store.connect(saved.db)) as db, db:
        identity = store.record_candidate(db, job["job_id"], None, value)
        db.execute("UPDATE jobs SET status='candidate-unverified',candidate_json=? WHERE id=?",
                   (json.dumps(value), job["job_id"]))
    saved.authority_candidate = identity
    saved.authority_source = commit
    return identity


class CharacterizationAuthorityTests(unittest.TestCase):
    def setUp(self):
        self.saved = fixture(self)

    def resolve(self, identity=None, *, base=None, source=None, epoch_id=None):
        saved = self.saved
        with closing(store.connect(saved.db)) as db:
            return authority.resolve_many(db, [identity or saved.authority_candidate], saved.repo,
                base or saved.base, source or saved.authority_source, epoch_id=epoch_id)

    def test_real_approval_resolves_and_survives_validation_then_epoch_selection(self):
        saved = self.saved
        identity = candidate(saved)
        host = self.resolve()
        bound = authority.require_authority(host, saved.repo, saved.base, saved.authority_source)
        self.assertEqual((bound["old_state_codec"], bound["new_state_codec"], bound["event_codec"], bound["hash_profile"]),
                         (44, 45, 32, 30))
        self.assertEqual(bound["manifest"], saved.manifest)
        self.assertEqual(bound["approval_receipt"]["execution"], lane_receipt("astra-supervise"))
        with self.assertRaisesRegex(ValueError, "epoch selection"):
            self.resolve(epoch_id=saved.epoch)
        with closing(store.connect(saved.db)) as db, db:
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (identity,))
            metadata = json.loads(db.execute("SELECT metadata_json FROM candidates WHERE id=?", (identity,)).fetchone()[0])
            db.execute("UPDATE jobs SET status='verified-candidate',verification_json=? WHERE id=?",
                       (json.dumps({"status": "passed", "candidate_commit": saved.authority_source,
                                    "bundle_sha256": metadata["bundle_sha256"]}), bound["job_id"]))
        self.assertEqual(authority.require_authority(host, saved.repo, saved.base, saved.authority_source), bound)
        self.assertEqual(epoch_tests.repair.complete(saved.db, saved.epoch)["status"], "applied")
        resolved = self.resolve(epoch_id=saved.epoch)
        self.assertEqual(authority.require_authority(resolved, saved.repo, saved.base, saved.authority_source)["candidate_id"], identity)
        with closing(store.connect(saved.db)) as db, db:
            db.execute("UPDATE epoch_candidates SET disposition='superseded' WHERE candidate_id=?", (identity,))
        with self.assertRaisesRegex(ValueError, "epoch selection"):
            authority.require_authority(resolved, saved.repo, saved.base, saved.authority_source)

    def test_reconciled_cherry_pick_keeps_original_candidate_authority(self):
        saved = self.saved
        candidate(saved)
        epoch_tests.run(("git", "checkout", "--quiet", "--detach", saved.base), saved.repo)
        (saved.repo / "peer.txt").write_text("peer published independently\n")
        epoch_tests.run(("git", "add", "."), saved.repo)
        epoch_tests.run(("git", "commit", "--quiet", "-m", "Peer delivery"), saved.repo)
        base = epoch_tests.output(("git", "rev-parse", "HEAD"), saved.repo)
        epoch_tests.run(("git", "cherry-pick", saved.authority_source), saved.repo)
        source = epoch_tests.output(("git", "rev-parse", "HEAD"), saved.repo)
        host = self.resolve(base=base, source=source)
        bound = authority.require_authority(host, saved.repo, base, source)
        self.assertEqual(bound["candidate_base"], saved.base)
        self.assertEqual(bound["candidate_commit"], saved.authority_source)
        self.assertEqual(bound["base_commit"], base)
        self.assertNotEqual(source, saved.authority_source)

    def test_replanned_candidate_retains_original_source_and_new_astra_approval(self):
        import test_card_agent_repair_replan as replans
        import card_agent_repair_replan as replan

        saved = self.saved
        first_manifest = copy.deepcopy(saved.manifest)
        old_job = first_manifest["replacements"][0]["job"]["job_id"]
        replans.RepairReplanTests.block_editor(saved, old_job)
        plan = replan.enqueue(saved.db, saved.epoch)
        with closing(store.connect(saved.db)) as db:
            old_result = db.execute("SELECT result_json FROM jobs WHERE id=?", (old_job,)).fetchone()[0]
            result = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?",
                (saved.authority_plan["job_id"],)).fetchone()[0])["result"]
        result["summary"] = "Retain compatibility with the terminal editor's scope evidence."
        saved.finish(plan, result)
        with mock.patch.object(replans.contract, "allowed_path", return_value=True):
            proposal = replan.propose(saved.db, saved.epoch, saved.root / "replans", saved.repo, timeout=0)
            replan.apply(saved.db, saved.epoch, plan["job_id"], proposal["manifest_path"], saved.repo)
        with closing(store.connect(saved.db)) as db:
            payload = json.loads(replans.repair.pending(db, saved.epoch)["payload_json"])
            saved.manifest = replans.repair.read_manifest(replans.repair.artifact(db, payload["manifest_digest"]))
        candidate(saved)
        bound = authority.require_authority(self.resolve(), saved.repo, saved.base, saved.authority_source)
        self.assertEqual(bound["manifest"], saved.manifest)
        self.assertEqual(bound["approval"]["supervisor_job_id"], plan["job_id"])
        self.assertEqual(bound["original_source"]["id"], first_manifest["replacements"][0]["candidate_id"])
        self.assertEqual(bound["candidate_base"], saved.base)
        with closing(store.connect(saved.db)) as db:
            row = db.execute("SELECT status,result_json FROM jobs WHERE id=?", (old_job,)).fetchone()
            self.assertEqual(tuple(row), ("superseded", old_result))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-admitted'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-enqueued'").fetchone()[0], 1)
            self.assertEqual(replans.repair.read_manifest(replans.repair.artifact(db,
                saved.authority_payload["manifest_digest"])), first_manifest)

    def test_codec_transition_requires_explicit_semantic_hash_claim(self):
        self.saved = fixture(self, boundaries=["snapshot-codec", "state-schema", "version-migration"])
        candidate(self.saved)
        with self.assertRaisesRegex(ValueError, "outside the retained compatibility decision"):
            self.resolve()

    def test_plain_v1_gets_no_codec_authority(self):
        saved = self.saved
        self.assertIsNone(self.resolve(saved.candidate, source=saved.base))
        candidate(saved, codec=44)
        self.assertIsNone(self.resolve())

    def test_compatibility_text_cannot_replace_missing_admission_or_artifact(self):
        saved = self.saved
        candidate(saved)
        host = self.resolve()
        with closing(store.connect(saved.db)) as db, db:
            db.execute("UPDATE events SET payload_json='{}' WHERE event_type='epoch-repair-owner-authorized'")
        with self.assertRaisesRegex(ValueError, "approval event"):
            authority.require_authority(host, saved.repo, saved.base, saved.authority_source)
        with closing(store.connect(saved.db)) as db:
            path = epoch_tests.repair.artifact(db, saved.authority_payload["manifest_digest"])
        path.write_text(path.read_text() + " ")
        with self.assertRaisesRegex(ValueError, "corrupt"):
            self.resolve()

    def test_stale_or_forged_handle_and_mutated_job_are_rejected(self):
        saved = self.saved
        candidate(saved)
        host = self.resolve()
        for forged in (json.loads(host._bound_json), replace(host, _bound_json="{}")):
            with self.assertRaises(ValueError):
                authority.require_authority(forged, saved.repo, saved.base, saved.authority_source)
        with self.assertRaisesRegex(ValueError, "actual host"):
            authority.require_authority(host, saved.repo, saved.authority_source, saved.authority_source)
        with closing(store.connect(saved.db)) as db, db:
            job_id = saved.manifest["replacements"][0]["job"]["job_id"]
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
            job["contract_spec"] += " Changed approval"
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(job), job_id))
        with self.assertRaises(ValueError):
            authority.require_authority(host, saved.repo, saved.base, saved.authority_source)

    def test_event_hash_or_multistep_transition_is_not_authorized(self):
        saved = self.saved
        for changed in ({"codec": 46}, {"event": 33}, {"profile": 31}):
            with self.subTest(changed=changed):
                candidate(saved, **changed)
                with self.assertRaisesRegex(ValueError, "only one state-codec"):
                    self.resolve()

    def test_candidate_outside_grant_is_not_authorized(self):
        candidate(self.saved, extra="unreviewed.txt")
        with self.assertRaisesRegex(ValueError, "outside its admitted grant"):
            self.resolve()

    def test_changed_supervisor_receipt_or_selection_is_rejected(self):
        saved = self.saved
        candidate(saved)
        host = self.resolve()
        with closing(store.connect(saved.db)) as db, db:
            identity = saved.authority_plan["job_id"]
            receipt = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (identity,)).fetchone()[0])
            receipt["execution"]["profile"] = "astra-review"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), identity))
        with self.assertRaisesRegex(ValueError, "decision or review"):
            authority.require_authority(host, saved.repo, saved.base, saved.authority_source)

    def test_changed_original_source_cannot_receive_fresh_authority(self):
        saved = self.saved
        candidate(saved)
        self.resolve()
        with closing(store.connect(saved.db)) as db, db:
            original = dict(saved.original)
            original["contract_spec"] += " Unreviewed source change"
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(original), original["job_id"]))
        with self.assertRaisesRegex(ValueError, "original source differs"):
            self.resolve()


if __name__ == "__main__":
    unittest.main()
