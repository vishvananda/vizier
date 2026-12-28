"""A candidate that changes a serialized format its job never claimed is refused everywhere it is judged.

Harvest packet corpus-ev-7c96db3154d73828d0104a43e157169d (2026-09-26, eight Auras, Riot Spikes at
{B/R}{B/R}) changed twelve crate files under `serialized_boundaries: []`, four of them in the MTG wire crate
(new mana requirement kinds 9-18). Its result declared `changed_serialization: []`, which matched the job,
so the result contract passed it; the reviewer completed it; and the integrator spent 35 minutes of its round
registering the kinds in the proto schema and moving both public versions to 42. The hybrid-mana family is
registered unbuilt with the snapshot codec and state schema as its boundaries: that change belongs to its
foundation packet. One rule (`card_agent_contract.require_declared_boundaries`) now runs in the editor's
`check` and `audit`, in the reviewer's same commands, in `candidate-audit` and in the handoff proof.
"""

from contextlib import closing, redirect_stdout
import copy
import hashlib
import io
import json
import os
from pathlib import Path
import re
import unittest
from unittest import mock

import card_agent_contract as contract
import card_agent_optimistic as staging
import card_agent_optimistic_handoff as handoff
import card_agent_proven_features as proven_features
from card_agent_fixtures import OPTIMISTIC as fixtures
from card_agent_paths import ROOT
from card_agent_profiles import lane_receipt
from test_card_agent_optimistic_handoff import ValidatedHandoff
from test_card_agent_tools_help import tools
import registry_fixture


WIRE = ["crates/vizier-magic-wire/src/wire/mana_requirement_kind.rs",
        "crates/vizier-magic-wire/src/wire/client_projection.rs",
        "crates/vizier-magic-wire/src/wire/object_cost.rs"]
# The candidate's other paths: a wire test, engine and case files no boundary owns.
ENGINE = ["crates/vizier-magic-wire/src/wire/state_tests.rs", "crates/vizier-magic/src/cardpack_hybrid_mana.rs",
          "crates/vizier-magic/src/cardpack.rs", "compliance/cases/sets/EMN/riot-spikes.mtg",
          "compliance/cases/sets/EMN/riot-spikes.check"]
RIOT_SPIKES = {"name": "Riot Spikes", "oracle_id": "1d1b0a2e-0000-4000-8000-000000000001",
               "source": {"name": "Riot Spikes", "mana_cost": "{B/R}{B/R}", "type_line": "Enchantment — Aura",
                          "oracle_text": "Enchant creature\nEnchanted creature gets +2/-1.", "keywords": ["Enchant"]}}


def harvest_job(claims=(), cards=(RIOT_SPIKES,)):
    return {"job_kind": "parsed-consumer", "cards": list(cards),
            "claims": {"semantic": [], "source_domains": ["compliance.corpus.x"], "serialized_boundaries": list(claims)}}


class DeclaredBoundaryContractTests(unittest.TestCase):
    def test_the_harvest_candidate_is_refused_naming_its_paths_boundaries_and_family(self):
        with self.assertRaises(ValueError) as refused:
            contract.require_declared_boundaries(WIRE + ENGINE, harvest_job())
        message = str(refused.exception)
        for path in WIRE:
            self.assertIn(f"  {path} (snapshot-codec, state-schema)", message)
        for path in ENGINE:
            self.assertNotIn(path, message)
        self.assertIn("claims no serialized boundary", message)
        self.assertIn("return needs_foundation naming the family (hybrid-mana)", message)
        self.assertNotIn("phyrexian-mana", message)
        self.assertNotIn("completed", message.split("A completed result is refused")[0])

    def test_a_foundation_that_claims_the_boundary_passes_and_a_wrong_claim_does_not(self):
        contract.require_declared_boundaries(WIRE + ENGINE, harvest_job(["snapshot-codec", "state-schema"]))
        # Either owning boundary covers the wire crate; one that owns none of these paths does not.
        contract.require_declared_boundaries(WIRE, harvest_job(["state-schema"]))
        with self.assertRaisesRegex(ValueError, "The job claims event-codec; a change to snapshot-codec, state-schema"):
            contract.require_declared_boundaries(WIRE, harvest_job(["event-codec"]))

    def test_the_compatibility_ledgers_and_codec_constants_are_boundaries(self):
        ledgers = ["policy/compatibility-versions.json", "policy/version-migrations.json"]
        self.assertEqual(contract.undeclared_boundary_paths(ledgers, []),
                         {path: ("version-migration",) for path in ledgers})
        self.assertEqual(contract.undeclared_boundary_paths(ledgers, ["version-migration"]), {})
        self.assertEqual(contract.boundary_owners("crates/vizier-magic-state/src/state/topology.rs"),
                         ("event-codec", "semantic-hash", "snapshot-codec"))
        self.assertEqual(contract.boundary_owners("proto/vizier/mtg/v2/event.proto"), ("event-codec", "state-schema"))
        self.assertEqual(contract.boundary_owners("proto/vizier/analysis/v8/simulation.proto"), ("state-schema",))
        self.assertEqual(contract.boundary_owners("crates/vizier-content-magic/src/artifact.rs"), ("artifact-codec",))

    def test_engine_compiler_and_test_paths_are_no_boundary(self):
        for path in ENGINE + ["crates/vizier-content-magic/src/rules_text/action_render.rs",
                              "crates/vizier-content-magic/src/artifact/catalog_ability_owner.rs",
                              "crates/vizier-rules/src/model.rs", "crates/vizier-magic-state/src/state/validate.rs",
                              "crates/vizier-magic-wire/src/wire/checkpoint_snow_mana_tests.rs",
                              "policy/proven-features.json", "crates/vizier-magic-wire-extra/src/lib.rs"]:
            self.assertEqual(contract.boundary_owners(path), (), path)
        self.assertEqual(contract.undeclared_boundary_paths(ENGINE, []), {})
        contract.require_declared_boundaries(ENGINE, harvest_job())

    def test_every_owner_is_a_known_boundary_and_a_real_path(self):
        self.assertEqual(set(contract.BOUNDARY_PATHS), set(contract.SERIALIZED_BOUNDARIES))
        for boundary, owners in contract.BOUNDARY_PATHS.items():
            for owner in owners:
                self.assertTrue((ROOT / owner).exists(), f"{boundary} owns a path the tree lacks: {owner}")
                self.assertEqual(owner.endswith("/"), (ROOT / owner).is_dir(), owner)
        # The versioned formats the ledger registers under these crates are all owned.
        for path in ("crates/vizier-magic-wire/src/wire/mod.rs", "crates/vizier-client-protocol/src/public_mtg.rs",
                     "crates/vizier-magic-state/src/state/topology.rs", "crates/vizier-content-magic/src/artifact.rs"):
            self.assertTrue(contract.boundary_owners(path), path)

    def test_the_family_named_is_the_one_the_cards_print(self):
        self.assertEqual(contract.boundary_families(["state-schema"], [RIOT_SPIKES]), ["hybrid-mana"])
        # Without cards, every family whose foundation changes the boundary: the two mana costs, since
        # 2026-09-27 the layouts that carry a chosen face through a zone change, and proliferate and connive, whose
        # resolution choices need new private request and choice encoding. Buyback carries its cost election.
        registry = registry_fixture.value(unbuilt=("layout-transform", "layout-adventure"))
        transform = next(entry for entry in registry["features"] if entry["name"] == "layout-transform")
        transform["boundaries"] = ["snapshot-codec", "state-schema", "version-migration"]
        adventure = next(entry for entry in registry["features"] if entry["name"] == "layout-adventure")
        adventure["boundaries"] = ["snapshot-codec", "state-schema", "version-migration"]
        # State the boundary families in this fixture independently of later foundations.
        snapshot_families = {"buyback", "connive", "hybrid-mana", "layout-adventure", "layout-modal-dfc",
                             "layout-split", "layout-transform", "phyrexian-mana", "proliferate", "start-your-engines", "destroy-target-creature-with-power-n-or-greater-785e38",
                             "destroy-target-creature-with-power-n-or-less"}
        fixture_features = [entry for entry in registry["features"] if entry["name"] in snapshot_families]
        with mock.patch.object(proven_features, "features", return_value=fixture_features):
            self.assertEqual(contract.boundary_families(["snapshot-codec"]),
                             ["buyback", "connive", "hybrid-mana", "layout-adventure", "layout-modal-dfc", "layout-split",
                              "layout-transform", "phyrexian-mana", "proliferate", "start-your-engines"])
            # The ledgers belong to the versioned foundation too: hybrid-mana claims version-migration with its formats.
            self.assertEqual(contract.boundary_families(["version-migration"], [RIOT_SPIKES]), ["hybrid-mana"])
            self.assertEqual(contract.boundary_families(["artifact-codec"], [RIOT_SPIKES]),
                             ["destroy-target-creature-with-power-n-or-greater-785e38",
                              "destroy-target-creature-with-power-n-or-less", "start-your-engines"])


def opened(job):
    value = copy.deepcopy(job)
    value["path_grant"] = {**value["path_grant"], "roots": list(contract.OPEN_GRANT_ROOTS),
                           "max_changed_files": contract.OPEN_GRANT_MAX_FILES}
    value["allowed_paths"], value["allowed_roots"] = list(value["path_grant"]["exact"]), value["path_grant"]["roots"]
    value["base_commit"] = "b" * 40
    return value


class EditorToolTests(unittest.TestCase):
    """The editor and the packet reviewer run these same commands; both see the refusal before a check is spent."""

    def setUp(self):
        self.job = opened(fixtures.make_job("EMN", "riot-spikes", RIOT_SPIKES["oracle_id"],
                                            "compliance/cases/sets/EMN/riot-spikes.mtg"))
        self.job["cards"][0]["source"] = dict(RIOT_SPIKES["source"])
        self.case = self.job["path_grant"]["exact"][0]

    def test_check_refuses_an_open_grant_tree_before_spending_a_check(self):
        with mock.patch.object(tools, "claim_agent_check") as claim, \
                mock.patch.object(tools, "check_implementation_job") as implementation, \
                mock.patch.object(tools, "changed_paths", return_value=[self.case, *WIRE]) as changed, \
                self.assertRaisesRegex(ValueError, "needs_foundation naming the family \\(hybrid-mana\\)"):
            tools.check_job_locked(Path("/work"), self.job, [])
        claim.assert_not_called()
        implementation.assert_not_called()
        changed.assert_called_once_with(Path("/work"), "HEAD")

    def test_check_refuses_a_card_local_tree_before_spending_a_check(self):
        job = {k: v for k, v in self.job.items() if k != "allowed_roots"}
        job["path_grant"] = {k: v for k, v in job["path_grant"].items() if k != "roots"}
        with mock.patch.object(tools, "promotion_specs", return_value=[]), \
                mock.patch.object(tools, "check_assigned_cases"), \
                mock.patch.object(tools, "pending_cohort_cases", return_value=[]), \
                mock.patch.object(tools, "check_environment", return_value={}), \
                mock.patch.object(tools, "claim_agent_check") as claim, \
                mock.patch.object(tools, "check_parsed_obligations") as obligations, \
                mock.patch.object(tools, "changed_paths", return_value=[self.case, "proto/vizier/mtg/v2/state.proto"]):
            with self.assertRaisesRegex(ValueError, "proto/vizier/mtg/v2/state.proto \\(snapshot-codec, state-schema\\)"):
                tools.check_job_locked(Path("/work"), job, [])
            claim.assert_not_called()
            obligations.assert_not_called()
        with mock.patch.object(tools, "promotion_specs", return_value=[]), \
                mock.patch.object(tools, "check_assigned_cases"), \
                mock.patch.object(tools, "pending_cohort_cases", return_value=[]), \
                mock.patch.object(tools, "check_environment", return_value={}), \
                mock.patch.object(tools, "claim_agent_check") as claim, \
                mock.patch.object(tools, "check_parsed_obligations"), \
                mock.patch.object(tools, "changed_paths", return_value=[self.case, *ENGINE]):
            tools.check_job_locked(Path("/work"), job, [])
            claim.assert_called_once_with(job)

    def audit(self, job, changed):
        with mock.patch.object(tools, "require_check_finished"), \
                mock.patch.object(tools, "run", return_value=type("R", (), {"stdout": "b" * 40})()), \
                mock.patch.object(tools, "changed_paths", return_value=changed), \
                mock.patch.object(tools, "check_changed_design_documents"), \
                mock.patch.object(tools, "check_characterization_sources"), \
                mock.patch.object(tools, "check_worker_output"), \
                mock.patch.object(tools.foundation_family, "worktree_proof", return_value={}), \
                mock.patch.object(tools.foundation_template, "worktree_templates", return_value={}), \
                mock.patch.object(tools, "check_whitespace"), \
                mock.patch.object(tools, "checked"), redirect_stdout(io.StringIO()):
            tools.audit_job(Path("/work"), job, [])

    def test_audit_refuses_the_candidate_and_passes_a_claiming_foundation(self):
        with self.assertRaisesRegex(ValueError, "serialized-boundary paths the job does not claim"):
            self.audit(self.job, [self.case, *WIRE])
        self.audit(self.job, [self.case, *ENGINE])
        foundation = copy.deepcopy(self.job)
        foundation["job_kind"] = "typed-foundation"
        foundation["claims"]["serialized_boundaries"] = ["snapshot-codec", "state-schema", "version-migration"]
        from card_agent_foundation_authority import FORMAT_PATHS
        foundation["allowed_paths"] += sorted(FORMAT_PATHS)
        # A claiming foundation passes once it meets the claims' obligations: the wire change moves both
        # public versions and the state codec by one, each with a migration record
        # (card_agent_serialized_admission; design/serialized-boundary-admission.md).
        from test_card_agent_serialized_admission import BASE_FILES, RECORD, TOPOLOGY, WIRED
        moved = {**WIRED, "crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "56")}
        moved["policy/version-migrations.json"] = json.dumps([*json.loads(WIRED["policy/version-migrations.json"]), RECORD])
        trees = {"base": BASE_FILES, "new": {**BASE_FILES, **moved}}
        with mock.patch.object(tools.serialized, "TreeReader",
                               return_value=lambda ref, path: trees[ref].get(path)):
            with self.assertRaisesRegex(ValueError, "so mtg-state-codec must move by one with a migration record"):
                self.audit(foundation, [self.case, *WIRE, *ENGINE])
            self.audit(foundation, [self.case, *WIRE, *ENGINE, *moved])

    def test_candidate_audit_refuses_the_committed_candidate(self):
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}), \
                mock.patch.object(tools, "run", return_value=type("R", (), {"stdout": "b" * 40})()), \
                mock.patch.object(tools, "changed_paths", return_value=[self.case, *WIRE]), \
                mock.patch.object(tools, "checked") as checked, \
                self.assertRaisesRegex(ValueError, "serialized-boundary paths the job does not claim"):
            tools.candidate_audit_job(Path("/work"), self.job, [])
        checked.assert_not_called()


# A packet review started an hour before, and an hour after, the serialized-boundary rule's runtime.
BEFORE_RULE = contract.BOUNDARY_RULE_SINCE - 3600
AFTER_RULE = contract.BOUNDARY_RULE_SINCE + 3600


class HandoffTests(ValidatedHandoff, unittest.TestCase):
    """A reviewed candidate that reached a batch around the editor's tools is refused by the handoff proof,
    under a review that saw the rule. Batch 6c2813f2 (2026-09-26) froze corpus-cap-9e346f8e, reviewed under
    `serialized_boundaries: []` before the rule existed, and the handoff refused it although nothing in its
    review could have applied the rule; such a review is grandfathered and recorded instead
    (`card_agent_optimistic_handoff.boundary_proof`), as 7e8dc8a0ab treated the composition rule."""

    def setUp(self):
        self.fixture = fixtures.OptimisticTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        self.repo, self.db, self.base, self.path = f.repo, f.db, f.base, f.path
        job = f.job()
        job["path_grant"] = {**job["path_grant"], "roots": list(contract.OPEN_GRANT_ROOTS),
                             "max_changed_files": contract.OPEN_GRANT_MAX_FILES}
        staging.admit(self.db, job)
        self.job = job

    def freeze(self, extra, *, attested, started_at):
        """Review the candidate with `extra` changed, its review started at `started_at`, then freeze and validate."""
        self.candidate = self.reviewed_candidate(self.job, extra, attested=attested)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE history SET at=? WHERE kind='packet-review-started' "
                       "AND json_extract(payload,'$.job_id')=?", (started_at, self.job["job_id"]))
        self.validate_handoff(self.job["job_id"], self.fixture.root)

    def in_turn_proofs(self):
        with closing(staging.connect(self.db)) as db:
            return handoff.candidate_proofs(db, self.batch, self.receipt["manifest"], self.repo)

    def grandfather_rows(self):
        with closing(staging.connect(self.db)) as db:
            return [json.loads(row[0]) for row in db.execute(
                "SELECT payload FROM history WHERE kind=? ORDER BY id", (handoff.GRANDFATHERED_KIND,))]

    def reviewed_candidate(self, job, extra, *, attested=True):
        """`OptimisticTests.candidate`, with one more file the editor added under its open grant."""
        git = self.fixture.git
        git("checkout", "--detach", self.base)
        (self.repo / self.path).write_text("implemented\n")
        added = self.repo / extra
        added.parent.mkdir(parents=True, exist_ok=True)
        added.write_text("pub enum ManaRequirementKind { Hybrid = 9 }\n")
        git("add", ".")
        git("commit", "-qm", job["job_id"])
        sha = git("rev-parse", "HEAD")
        bundle = self.fixture.root / (job["job_id"] + ".bundle")
        git("bundle", "create", str(bundle), "HEAD", "^" + self.base)
        implementation = {"job_id": job["job_id"], "base_commit": self.base, "commit": sha,
                          "tree": git("rev-parse", "HEAD^{tree}"), "bundle": str(bundle),
                          "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest()}
        staging.candidate(self.db, job["job_id"], implementation)
        value = {**implementation, "contract": "card-edit-candidate-v1", "schema_version": 1,
                 "changed_paths": sorted([self.path, extra]), "claims": job["claims"], "verification": "unverified",
                 "executor_provenance": {}, "execution": lane_receipt("opus-packet-review")}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewing' WHERE id=?", (job["job_id"],))
            staging.record(db, "packet-review-started", {"job_id": job["job_id"],
                                                          "implementation_digest": staging.digest(implementation)})
        receipt = {"contract": "card-packet-review-v1", "job_id": job["job_id"],
                   "implementation_digest": staging.digest(implementation),
                   "reviewed_digest": staging.digest(value), "result": {"decision": "completed"},
                   "execution": value["execution"], **({contract.BOUNDARY_CHECK: True} if attested else {})}
        staging.reviewed_candidate(self.db, job["job_id"], implementation, value, receipt)
        return value

    def test_the_proof_refuses_the_undeclared_wire_change_and_the_turn_sees_the_same_refusal(self):
        # The review attests it applied the rule, so the rule holds whenever the review started.
        self.freeze(WIRE[0], attested=True, started_at=BEFORE_RULE)
        with self.assertRaises(ValueError) as refused:
            self.prove()
        message = str(refused.exception)
        self.assertIn(f"  {WIRE[0]} (snapshot-codec, state-schema)", message)
        self.assertIn("needs_foundation", message)
        self.assertNotIn(contract.BOUNDARY_CHECK, message)
        self.assertNotIsInstance(refused.exception, handoff.ProposalRefused)   # no tree change repairs it
        self.assertEqual(self.in_turn_proofs(), [(self.job["job_id"], message)])
        self.assertEqual(self.grandfather_rows(), [])

    def test_the_proof_holds_a_claiming_candidate_to_its_obligations(self):
        """A foundation that claims the wire and changes it without moving a version is refused at the handoff
        and in the integrator's turn, under a review that started after the obligations' runtime
        (card_agent_serialized_admission.OBLIGATIONS_SINCE); the diff rule itself passes the claim."""
        import card_agent_serialized_admission as serialized
        claiming = self.fixture.job("beta", 2)
        claiming["path_grant"] = {**claiming["path_grant"], "roots": list(contract.OPEN_GRANT_ROOTS),
                                  "max_changed_files": contract.OPEN_GRANT_MAX_FILES}
        claiming["claims"]["serialized_boundaries"] = ["snapshot-codec", "state-schema", "version-migration"]
        with mock.patch.object(staging.contract, "parse_job"):
            staging.admit(self.db, claiming)
        self.job = claiming
        with mock.patch.object(staging.contract, "parse_job"), mock.patch.object(handoff.contract, "parse_job"):
            self.freeze(WIRE[0], attested=True, started_at=serialized.OBLIGATIONS_SINCE + 3600)
            with self.assertRaises(ValueError) as refused:
                self.prove()
            message = str(refused.exception)
            self.assertIn("claims snapshot-codec and changes " + WIRE[0], message)
            self.assertIn("so mtg-state-codec must move by one with a migration record", message)
            self.assertNotIsInstance(refused.exception, handoff.ProposalRefused)
            self.assertEqual(self.in_turn_proofs(), [(claiming["job_id"], message)])

    def test_a_review_from_before_the_rule_is_grandfathered_and_recorded(self):
        self.freeze(WIRE[0], attested=False, started_at=BEFORE_RULE)
        accepted = self.prove()
        self.assertEqual(accepted["status"], "accepted-handoff")
        lineage, = accepted["candidate_lineage"]
        expected = {"job_id": self.job["job_id"], "commit": self.candidate["commit"],
                    "review_started_at": BEFORE_RULE, "paths": {WIRE[0]: ["snapshot-codec", "state-schema"]},
                    "boundaries": ["snapshot-codec", "state-schema"]}
        self.assertEqual(lineage[handoff.GRANDFATHERED], expected)
        self.assertEqual(self.in_turn_proofs(), [(self.job["job_id"], None)])
        # The writable step after the proof records the row once, however often the proof is repeated.
        self.assertEqual(handoff.record_grandfathered(self.db, accepted), [{"batch": self.batch, **expected}])
        self.assertEqual(handoff.record_grandfathered(self.db, self.prove()), [])
        self.assertEqual(self.grandfather_rows(), [{"batch": self.batch, **expected}])

    def in_turn_claims(self):
        with closing(staging.connect(self.db)) as db:
            return handoff.integration_proofs(db, self.batch, self.receipt["manifest"], self.repo)[1]

    def test_the_turn_reads_the_claims_the_merged_tree_is_held_to(self):
        """Narrow applies the handoff's merged-tree rule to the integrator's tree
        (card_agent_integrator_preflight.boundary_findings) under the claims the authority computes as
        `merged_proof` does: the union of the packets' claims, a grandfathered candidate's boundaries joining
        it and its paths excused."""
        import card_agent_serialized_admission as serialized
        self.freeze(WIRE[0], attested=False, started_at=BEFORE_RULE)
        claims = self.in_turn_claims()
        self.assertEqual(claims, {"boundaries": ["snapshot-codec", "state-schema"], "excused_paths": [WIRE[0]]})
        target = self.receipt["manifest"]["target"]
        unread = lambda ref, path: None   # noqa: E731  the diff alone decides these
        self.assertEqual(handoff.merged_obligations(target, claims, [WIRE[0], ENGINE[1]], unread),
                         {"moved": {}, "migrations": {}, "opened": []})
        with self.assertRaisesRegex(ValueError, "mtg-state-codec must move by one"):
            handoff.merged_obligations(target, claims, [WIRE[1]], unread)   # the integrator's own wire change
        # Unclaimed, the integrator's change opens its boundaries (since 2026-10-21) and is held to their rules.
        with self.assertRaisesRegex(ValueError, "the job claims snapshot-codec and changes .*mtg-state-codec must move"):
            handoff.merged_obligations(target, handoff.merged_claims(self.receipt["manifest"], []), [WIRE[0]], unread)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE history SET at=? WHERE kind='batch-frozen'", (serialized.OBLIGATIONS_SINCE - 1,))
        self.assertIsNone(self.in_turn_claims())   # the handoff holds no such batch, so neither does narrow
        self.assertEqual(self.in_turn_proofs(), [(self.job["job_id"], None)])

    def test_a_review_started_after_the_rule_without_the_attestation_is_refused(self):
        self.freeze(WIRE[0], attested=False, started_at=AFTER_RULE)
        with self.assertRaises(ValueError) as refused:
            self.prove()
        message = str(refused.exception)
        self.assertIn(f"  {WIRE[0]} (snapshot-codec, state-schema)", message)
        self.assertIn(f"yet its record carries no {contract.BOUNDARY_CHECK}", message)
        self.assertNotIsInstance(refused.exception, handoff.ProposalRefused)
        self.assertEqual(self.in_turn_proofs(), [(self.job["job_id"], message)])
        self.assertEqual(self.grandfather_rows(), [])

    def test_a_candidate_that_changes_no_boundary_is_unaffected_by_its_review_age(self):
        self.freeze(ENGINE[1], attested=False, started_at=BEFORE_RULE)
        accepted = self.prove()
        self.assertEqual(accepted["status"], "accepted-handoff")
        self.assertNotIn(handoff.GRANDFATHERED, accepted["candidate_lineage"][0])
        self.assertEqual(handoff.record_grandfathered(self.db, accepted), [])
        self.assertEqual(self.in_turn_proofs(), [(self.job["job_id"], None)])


class RunnerSeedTests(unittest.TestCase):
    """The reviewer is told at seeding what its own `check` and `audit` will refuse; the rule is the contract's."""

    def test_the_seeded_candidate_carries_the_refusal_into_the_review_prompt(self):
        source = (Path(tools.__file__).with_name("card-agent-runner.py")).read_text()
        start = source.index('grant = job["path_grant"]')
        block = source[start:source.index("if moved:", source.index('prompt.write(', start))]
        self.assertIn("contract.require_declared_boundaries(changed, job)", block)
        self.assertIn("`check` and `audit` will refuse this candidate as seeded", block)
        self.assertIn("if undeclared:", block)

    def test_check_audit_and_candidate_audit_apply_the_contract_rule(self):
        source = Path(tools.__file__).read_text()
        for function in ("def check_job_locked(", "def audit_job(", "def candidate_audit_job("):
            body = source[source.index(function):]
            body = body[:re.search(r"\n\S", body[1:]).start() + 1]
            self.assertTrue("check_serialized_boundaries(root, job)" in body
                            or "contract.require_declared_boundaries(changed, job)" in body, function)
        check = source[source.index("def check_job_locked("):source.index("def promotions_by_set(")]
        for branch in check.split("claim_agent_check(job)")[:-1]:
            self.assertIn("check_serialized_boundaries(root, job)", branch)


if __name__ == "__main__":
    unittest.main()
