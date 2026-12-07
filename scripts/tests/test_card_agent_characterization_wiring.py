"""Host authority must reach every candidate and epoch proof invocation."""

import importlib.util
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_validation_authority as authority

spec = importlib.util.spec_from_file_location("codec_wiring_epoch", SCRIPTS / "card-agent-epoch-build.py")
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


class CharacterizationWiringTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.database = self.root / "queue.sqlite"
        self.candidate = {"base_commit": "a" * 40, "commit": "b" * 40, "tree": "c" * 40}
        self.job = {"job_id": "repair", "claims": {"serialized_boundaries": ["snapshot-codec"]},
                    "path_grant": {"exact": ["state.rs"]}}
        self.assigned = {**self.job, "base_commit": self.candidate["base_commit"], "allowed_paths": ["state.rs"]}
        with closing(sqlite3.connect(self.database)) as db, db:
            db.executescript("""
                CREATE TABLE jobs(id,job_json,candidate_json,status,validation_worker);
                CREATE TABLE candidates(id,job_id,metadata_json);
                CREATE TABLE validations(id,candidate_id,status,worker,lease_expires_at);
            """)
            db.execute("INSERT INTO jobs VALUES(?,?,?,?,?)", (
                "repair", json.dumps(self.job), json.dumps(self.candidate), "validating", "validator-1"))
            db.execute("INSERT INTO candidates VALUES(?,?,?)", ("repair:g1", "repair", json.dumps(self.candidate)))
            db.execute("INSERT INTO validations VALUES(?,?,?,?,?)", (
                "repair:g1:v1", "repair:g1", "leased", "validator-1", "2999-01-01T00:00:00+00:00"))
        guard = mock.patch("card_agent_lane_claims.require_validation", return_value={"candidate_id": "repair:g1"})
        self.lease_guard = guard.start()
        self.addCleanup(guard.stop)

    def resolved(self, **kwargs):
        return authority.resolver(self.database, "repair:g1:v1", "validator-1", self.root,
                                  kwargs.get("job", self.assigned), kwargs.get("candidate", self.candidate))

    def test_validation_resolves_retained_candidate_at_final_publication_source(self):
        trusted = object()
        with mock.patch("card_agent_characterization_authority.resolve_many", return_value=trusted) as resolve:
            self.assertIs(self.resolved()("accepted", "published-source"), trusted)
        self.assertEqual(resolve.call_args.args[1:], (["repair:g1"], self.root, "accepted", "published-source"))
        self.assertEqual(self.lease_guard.call_args.args[1:], ("repair", "validator-1", "repair:g1:v1"))

    def test_validation_requires_complete_host_context_for_boundary_job(self):
        with self.assertRaisesRegex(ValueError, "retained queue authority"):
            authority.resolver(None, None, None, self.root, self.assigned, self.candidate)
        self.assertIsNone(authority.resolver(None, None, None, self.root, {}, self.candidate))

    def test_canonical_lease_rejection_precedes_compatibility_authority(self):
        self.lease_guard.side_effect = ValueError("validation no longer owned")
        with mock.patch("card_agent_characterization_authority.resolve_many") as resolve:
            with self.assertRaisesRegex(ValueError, "no longer owned"):
                self.resolved()("base", "source")
            resolve.assert_not_called()
        self.lease_guard.side_effect = None
        self.lease_guard.return_value = None
        with self.assertRaisesRegex(ValueError, "durable validation"):
            self.resolved()("base", "source")

    def test_validation_rejects_substituted_candidate_or_job(self):
        with self.assertRaisesRegex(ValueError, "owned validation"):
            self.resolved(candidate={**self.candidate, "tree": "d" * 40})("base", "source")
        with self.assertRaisesRegex(ValueError, "admitted assignment"):
            self.resolved(job={**self.assigned, "allowed_paths": ["arbitrary.rs"]})("base", "source")

    def test_epoch_boundary_proof_uses_host_db_and_all_exact_selected_candidates(self):
        contexts = [{"job": self.job, "candidate": {"id": "repair:g1"}},
                    {"job": {"claims": {}}, "candidate": {"id": "peer:g1"}}]
        command = builder.characterization_command(self.root, self.root / "proof", "base",
            database=self.database, contexts=contexts, epoch_id="epoch-1")
        self.assertEqual(Path(command[1]).name, "card_agent_characterization_dispatch.py")
        self.assertEqual(command[-8:], ("--database", str(self.database), "--candidate-id", "repair:g1",
                                        "--candidate-id", "peer:g1", "--epoch-id", "epoch-1"))
        with self.assertRaisesRegex(ValueError, "queue authority"):
            builder.characterization_command(self.root, self.root / "proof", "base", contexts=contexts)

    def test_ordinary_epoch_keeps_legacy_command_and_subset_keeps_only_its_ids(self):
        ordinary = builder.characterization_command(self.root, self.root / "proof", "base")
        self.assertEqual(Path(ordinary[1]).name, "card_agent_characterization.py")
        self.assertNotIn("--database", ordinary)
        subset = builder.characterization_command(self.root, self.root / "proof", "base",
            database=self.database, contexts=[{"job": self.job, "candidate": {"id": "repair:g1"}}])
        self.assertEqual(subset[-4:], ("--database", str(self.database), "--candidate-id", "repair:g1"))
        self.assertNotIn("--epoch-id", subset)


if __name__ == "__main__":
    unittest.main()
