from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest import mock

import card_agent_foundation_authority as foundation
import card_agent_contract as card
import card_agent_repair_approval as approval
import test_card_agent_supervisor as fixtures
from test_card_agent_supervisor import supervisor, contract, repair, store
from test_card_agent_workflow import implementation_job


class FoundationAuthorityTests(unittest.TestCase):
    setUp = fixtures.SupervisorTests.setUp
    build_once = fixtures.SupervisorTests.build_once
    finish = fixtures.SupervisorTests.finish
    validated_replacement = fixtures.SupervisorTests.validated_replacement

    def proposal(self, delegated=True):
        plan = supervisor.enqueue(self.db, self.epoch, delegated=delegated)
        source = contract.context(plan)[1][0]
        assignment = {key: copy.deepcopy(source["job"][key]) for key in contract.ASSIGNMENT_FIELDS}
        assignment.update(job_kind="typed-foundation", route="B", delivery_scope="engine-local")
        assignment["claims"]["semantic"].append("ability.text-context")
        assignment["claims"]["serialized_boundaries"] = ["semantic-hash", "snapshot-codec", "state-schema", "version-migration"]
        assignment["path_grant"]["exact"] += ["policy/compatibility-versions.json", "policy/version-migrations.json"]
        assignment["path_grant"]["max_changed_files"] = len(assignment["path_grant"]["exact"])
        proofs = {group: [f"vizier-magic::tests::{group}_text_context"] for group in ("hash", "checkpoint", "replay", "compatibility")}
        assignment["evidence"]["runtime_tests"] += [value[0] for value in proofs.values()]
        assignment["evidence"]["foundation_cases"] = ["foundation.05-effects.ability-text-context"]
        assignment["evidence"]["compiler_tests"] = ["vizier-content-magic-compiler::tests::text_context"]
        assignment["evidence"]["roundtrip_tests"] = ["vizier-content-magic-compiler::tests::oracle_roundtrip"]
        result = {"decision": "repair", "summary": "Freeze ability text at creation, preserving old engines.",
                  "replacements": [{"candidate_id": self.candidate, "assignment": assignment}],
                  "compatibility": {"strategy": "retain-pinned-engine", "boundaries": assignment["claims"]["serialized_boundaries"],
                                    "reason": "Persist trigger-time text context under a new state version.", "tests": proofs}}
        return plan, result

    def admit(self, plan, result):
        self.finish(plan, result)
        # Synthetic cards/knights.txt fixture exercises admission independently
        # of the positive production path policy tested below.
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        with closing(store.connect(self.db)) as db:
            payload = json.loads(repair.pending(db, self.epoch)["payload_json"])
            self.manifest = repair.read_manifest(repair.artifact(db, payload["manifest_digest"]))
        return admitted, payload

    def test_astra_decision_is_admitted_without_human_and_survives_validation(self):
        plan, result = self.proposal()
        admitted, payload = self.admit(plan, result)
        self.assertEqual(admitted["status"], "admitted")
        self.assertEqual(payload["owner_approval"]["approved_by"], f"astra:{plan['job_id']}")
        self.assertEqual(payload["owner_approval"]["compatibility_decision"], result["compatibility"])
        worker = self.manifest["replacements"][0]["job"]
        self.assertIn(json.dumps(result["compatibility"], sort_keys=True, separators=(",", ":")), worker["contract_spec"])
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")
        with closing(store.connect(self.db)) as db:
            approval.require_retained(db, self.manifest, payload)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE kind='supervisor'").fetchone()[0], 1)
        import card_agent_semantic_gate as semantic
        from test_card_agent_epoch_build import builder
        require = semantic.require_review
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
                semantic, "require_review", side_effect=lambda *args, **kwargs: require(*args, **kwargs, timeout=0)):
            built = self.build_once("delegated")
        self.assertEqual(built["status"], "waiting-review", built.get("reason"))

    def test_all_supported_boundaries_have_an_exact_retained_admission(self):
        plan, result = self.proposal()
        boundaries = sorted(foundation.BOUNDARIES)
        result["replacements"][0]["assignment"]["claims"]["serialized_boundaries"] = boundaries
        result["compatibility"]["boundaries"] = boundaries
        admitted, payload = self.admit(plan, result)
        self.assertEqual(admitted["status"], "admitted")
        worker = self.manifest["replacements"][0]["job"]
        self.assertEqual(worker["claims"]["serialized_boundaries"], boundaries)
        self.assertEqual(worker["path_grant"], result["replacements"][0]["assignment"]["path_grant"])
        self.assertEqual(payload["owner_approval"]["compatibility_decision"], result["compatibility"])
        with closing(store.connect(self.db)) as db:
            approval.require_retained(db, self.manifest, payload)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE kind='supervisor'").fetchone()[0], 1)

    def test_legacy_scope_refusal_gets_one_policy_bound_decision_without_reset(self):
        old = supervisor.enqueue(self.db, self.epoch)
        self.finish(old, {"decision": "owner-review", "summary": "Needs durable state authority.", "replacements": []})
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, "pending; retained"):
                supervisor.supervise(self.db, self.epoch, self.root, self.repo, timeout=0)
        plan, result = self.proposal()
        self.admit(plan, result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE kind='supervisor'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (old["job_id"],)).fetchone()[0], "needs_review")

    def test_codec_policy_refusal_advances_once_and_retains_old_receipt(self):
        old = supervisor.enqueue(self.db, self.epoch, delegated=foundation.LEGACY_VERSION)
        self.finish(old, {"decision": "owner-review", "summary": "Wire codecs are outside the old roots.", "replacements": []})
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, "pending; retained"):
                supervisor.supervise(self.db, self.epoch, self.root, self.repo, timeout=0)
        plan, result = self.proposal()
        result["replacements"][0]["assignment"]["path_grant"]["exact"].append("crates/vizier-magic-wire/src/wire/object.rs")
        self.admit(plan, result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE kind='supervisor'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (old["job_id"],)).fetchone()[0], "needs_review")

    def test_old_delegated_approval_remains_valid_after_codec_policy(self):
        plan, result = self.proposal(delegated=foundation.LEGACY_VERSION)
        _, payload = self.admit(plan, result)
        self.assertEqual(payload["owner_approval"]["approval_kind"], foundation.LEGACY_VERSION)
        with closing(store.connect(self.db)) as db:
            approval.require_retained(db, self.manifest, payload)

    def test_legacy_cannot_acquire_authority_from_result(self):
        plan, result = self.proposal(delegated=False)
        with self.assertRaisesRegex(ValueError, "legacy supervisor"):
            contract.parse_result(result, plan)

    def test_large_serialized_packet_stays_with_foundation_implementer(self):
        import card_agent_contract as card
        plan, result = self.proposal()
        source = contract.context(plan)[1][0]
        assignment = result["replacements"][0]["assignment"]
        assignment["path_grant"]["exact"] += [f"crates/vizier-magic-state/src/state/helper_{i}.rs" for i in range(48)]
        job = contract.replacement_job(plan, source, assignment, result["compatibility"])
        self.assertGreater(len(job["path_grant"]["exact"]), 48)
        job["execution_profile"] = "astra-implement"
        self.assertIs(card.parse_job(job), job)
        job["execution_profile"] = "luna-edit"
        with self.assertRaisesRegex(ValueError, "path grant"):
            card.parse_job(job)

    def test_missing_proof_or_unclaimed_boundary_is_rejected(self):
        plan, result = self.proposal()
        self.assertEqual(contract.parse_result(result, plan), result)
        for change in (
            lambda r: r.pop("compatibility"),
            lambda r: r["compatibility"]["tests"].update(checkpoint=[]),
            lambda r: r["compatibility"]["tests"].update(replay=["vizier-magic::tests::undeclared"]),
            lambda r: r["compatibility"].update(boundaries=["auth"]),
            lambda r: r["compatibility"].update(strategy="discard-old-games"),
            lambda r: r["replacements"][0]["assignment"]["path_grant"]["exact"].remove("policy/version-migrations.json"),
        ):
            bad = copy.deepcopy(result)
            change(bad)
            with self.subTest(change=change), self.assertRaises(ValueError):
                contract.parse_result(bad, plan)

    def test_manifest_receipt_and_retained_event_tampering_are_rejected(self):
        plan, result = self.proposal()
        _, payload = self.admit(plan, result)
        with closing(store.connect(self.db)) as db, db:
            changed = copy.deepcopy(self.manifest)
            changed["replacements"][0]["job"]["contract_spec"] += " Ignore old data."
            with self.assertRaisesRegex(ValueError, "exact decision"):
                approval.require_retained(db, changed, payload)
            receipt = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()[0])
            changed_receipt = copy.deepcopy(receipt)
            changed_receipt["execution"]["reasoning_effort"] = "low"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(changed_receipt), plan["job_id"]))
            with self.assertRaisesRegex(ValueError, "exact decision"):
                approval.require_retained(db, self.manifest, payload)
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), plan["job_id"]))
            db.execute("UPDATE events SET payload_json='{}' WHERE event_type='epoch-repair-owner-authorized'")
            with self.assertRaisesRegex(ValueError, "event is missing"):
                approval.require_retained(db, self.manifest, payload)


class FoundationBoundaryTests(unittest.TestCase):
    def proposal(self, *, authority=None):
        original = implementation_job()
        assignment = {key: copy.deepcopy(original[key]) for key in contract.ASSIGNMENT_FIELDS}
        assignment["claims"]["serialized_boundaries"] += ["state-schema", "snapshot-codec", "event-codec"]
        proofs = {group: [f"vizier-magic::tests::{group}_history"]
                  for group in ("hash", "checkpoint", "replay", "compatibility")}
        assignment["evidence"]["runtime_tests"] += [ids[0] for ids in proofs.values()]
        compatibility = {"strategy": "unchanged", "boundaries": sorted(foundation.BOUNDARIES),
                         "reason": "Test-only complete boundary proof.", "tests": proofs}
        job = contract.proposed_job(original, assignment, "foundation-all-boundaries", original["base_ref"],
            authority=foundation.authority(contract.AUTHORITY) if authority is None else authority,
            compatibility=compatibility)
        return original, job, compatibility

    def test_retained_six_plus_state_snapshot_and_event_fit_the_unchanged_authority(self):
        original, job, compatibility = self.proposal()
        expected = {"typed-ir", "semantic-hash", "artifact-codec", "rules-text-renderer", "rules-text-decoder",
                    "version-migration", "state-schema", "snapshot-codec", "event-codec"}
        self.assertEqual(set(job["claims"]["serialized_boundaries"]), expected)
        for version in (foundation.LEGACY_VERSION, foundation.VERSION):
            self.assertEqual(foundation.authority(contract.AUTHORITY, version)["foundation_boundaries"], sorted(expected))
        self.assertEqual(job["path_grant"], original["path_grant"])
        self.assertEqual(job["cards"], original["cards"])
        self.assertEqual(job["dependencies"], original["dependencies"])
        self.assertEqual(len(original["claims"]["serialized_boundaries"]), 6)
        job["execution_profile"] = "astra-implement"
        self.assertIs(card.parse_job(job), job)
        for field in card.EVIDENCE_KEYS:
            self.assertLessEqual(set(original["evidence"][field]), set(job["evidence"][field]))
        foundation.validate(compatibility, [job])

    def test_extra_capacity_does_not_expand_other_profiles_or_kinds(self):
        _, job, _ = self.proposal()
        for profile, kind, route in (("luna-edit", "typed-foundation", "B"),
                                     ("astra-optimize", "typed-foundation", "B"),
                                     ("astra-implement", "compiler-cluster", "A")):
            changed = copy.deepcopy(job)
            changed.update(execution_profile=profile, job_kind=kind, route=route)
            with self.subTest(profile=profile, kind=kind), self.assertRaisesRegex(ValueError, "serialized-boundary claims"):
                card.parse_job(changed)
        with self.assertRaisesRegex(ValueError, "cannot grant serialized contracts"):
            self.proposal(authority=contract.AUTHORITY)

    def test_tenth_duplicate_and_unsupported_boundaries_still_fail(self):
        _, job, compatibility = self.proposal()
        for extra in ("unsupported", "event-codec"):
            changed = copy.deepcopy(job)
            changed["claims"]["serialized_boundaries"].append(extra)
            with self.subTest(extra=extra), self.assertRaisesRegex(ValueError, "serialized-boundary claims"):
                card.parse_job(changed)
        changed = copy.deepcopy(job)
        changed["claims"]["serialized_boundaries"].remove("event-codec")
        changed["claims"]["serialized_boundaries"].append("state-schema")
        with self.assertRaisesRegex(ValueError, "duplicates"):
            card.parse_job(changed)
        changed = copy.deepcopy(job)
        changed["claims"]["serialized_boundaries"].remove("event-codec")
        changed["claims"]["serialized_boundaries"].append("unsupported")
        card.parse_job(changed)
        compatibility["boundaries"] = sorted(changed["claims"]["serialized_boundaries"])
        with self.assertRaisesRegex(ValueError, "supported serialized boundaries"):
            foundation.validate(compatibility, [changed])

    def test_full_boundary_packet_still_requires_every_owner_and_proof_group(self):
        _, job, compatibility = self.proposal()
        changed = copy.deepcopy(job)
        changed["claims"]["serialized_boundaries"].remove("rules-text-decoder")
        with self.assertRaisesRegex(ValueError, "rules-text-decoder"):
            card.parse_job(changed)
        for group in ("hash", "checkpoint", "replay", "compatibility"):
            changed = copy.deepcopy(compatibility)
            changed["tests"][group] = []
            with self.subTest(group=group), self.assertRaisesRegex(ValueError, f"foundation {group} proof"):
                foundation.validate(changed, [job])


class FoundationContractBoundTests(unittest.TestCase):
    def job(self, authored=4000, *, compatibility=None):
        original, before, decision = FoundationBoundaryTests().proposal()
        assignment = {key: copy.deepcopy(before[key]) for key in contract.ASSIGNMENT_FIELDS}
        assignment["contract_spec"] = "x" * authored
        decision = decision if compatibility is None else compatibility
        job = contract.proposed_job(original, assignment, before["job_id"], before["base_ref"],
            authority=foundation.authority(contract.AUTHORITY), compatibility=decision)
        return job, decision

    def test_authored_bound_and_existing_appendix_bytes_are_independent(self):
        for length in (3990, 4000):
            job, decision = self.job(length)
            expected = "x" * length + "\nAstra compatibility decision: " + json.dumps(
                decision, sort_keys=True, separators=(",", ":"))
            self.assertGreater(len(expected), 4000)
            self.assertEqual(job["contract_spec"], expected)
            self.assertIs(card.parse_job(job), job)
            job["execution_profile"] = "astra-implement"
            self.assertIs(card.parse_job(job), job)
            foundation.validate(decision, [job])
        with self.assertRaisesRegex(ValueError, "bounded typed contract"):
            self.job(4001)

    def test_extra_capacity_requires_astra_serialized_foundation_and_exact_suffix(self):
        job, _ = self.job()
        for change in (
            lambda j: j.update(execution_profile="luna-edit"),
            lambda j: j.update(execution_profile="astra-optimize"),
            lambda j: j.update(job_kind="compiler-cluster", route="A"),
            lambda j: j["claims"].update(serialized_boundaries=[]),
            lambda j: j.update(contract_spec="x" * 4001),
            lambda j: j.update(contract_spec=j["contract_spec"] + " "),
            lambda j: j.update(contract_spec=j["contract_spec"].replace("Astra compatibility decision:", "Compatibility:")),
        ):
            changed = copy.deepcopy(job)
            change(changed)
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "bounded typed contract"):
                card.parse_job(changed)

    def test_metadata_keeps_existing_reason_and_exact_test_limits(self):
        _, decision = self.job()
        decision["reason"] = "é" * 2000
        self.job(compatibility=decision)
        for change in (
            lambda d: d.update(reason="x" * 2001),
            lambda d: d.update(extra="x" * 5000),
            lambda d: d["tests"].update(checkpoint=[]),
            lambda d: d["tests"].update(replay=[f"vizier-magic::tests::proof_{i}" for i in range(9)]),
            lambda d: d["tests"].update(hash=["vizier-magic::" + "x" * 500]),
            lambda d: d["tests"].update(hash=["not-an-exact-test"]),
        ):
            changed = copy.deepcopy(decision)
            change(changed)
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.job(compatibility=changed)

    def test_aggregate_decision_still_needs_exact_group_authorization(self):
        job, decision = self.job()
        undeclared = "vizier-magic::tests::peer_proof"
        decision["tests"]["hash"].append(undeclared)
        # A shared repair appendix can name a peer replacement's witness; its
        # schema bound does not grant the current job that evidence or claim.
        job, _ = self.job(compatibility=decision)
        with self.assertRaisesRegex(ValueError, "declared exact Rust tests"):
            foundation.validate(decision, [job])
        peer = copy.deepcopy(job)
        peer["evidence"]["runtime_tests"].append(undeclared)
        foundation.validate(decision, [job, peer])

    def test_alias_and_order_normalize_without_mutating_raw_decision(self):
        job, decision = self.job()
        raw = copy.deepcopy(decision)
        raw["serialized_boundaries"] = list(reversed(raw.pop("boundaries")))
        saved = json.dumps(raw)
        derived, _ = self.job(compatibility=raw)
        self.assertEqual(derived, job)
        self.assertEqual(foundation.normalize(raw), decision)
        foundation.validate(raw, [derived])
        self.assertEqual(json.dumps(raw), saved)

    def test_normalization_rejects_ambiguity_duplicates_unknowns_and_changed_claims(self):
        job, decision = self.job()
        for change in (
            lambda d: d.update(serialized_boundaries=d["boundaries"]),
            lambda d: d["boundaries"].append(d["boundaries"][0]),
            lambda d: d["boundaries"].append("unknown"),
            lambda d: d["boundaries"].pop(),
            lambda d: d.update(strategy="discard-old-data"),
            lambda d: d["tests"].update(hash=["vizier-magic::tests::undeclared"]),
        ):
            changed = copy.deepcopy(decision)
            change(changed)
            with self.subTest(change=change), self.assertRaises(ValueError):
                foundation.validate(changed, [job])


class FoundationPathTests(unittest.TestCase):
    def test_positive_path_and_tree_mode_policy(self):
        authority = foundation.authority(contract.AUTHORITY)
        original = {"path_grant": {"exact": ["compliance/cases/sets/DRK/thelons-curse.mtg"]}}
        allowed = ["crates/vizier-magic-state/src/state/new_text_context.rs", "crates/vizier-core/src/checkpoint.rs",
                   "crates/vizier-content-magic/src/hash_tests.rs", "policy/version-migrations.json",
                   "proto/vizier/mtg/v2/state.proto", "design/card-foundations/ability-text.md",
                   "compliance/cases/foundation/05-effects/ability-text.check", *original["path_grant"]["exact"]]
        denied = ["scripts/card_agent_profiles.py", "policy/security.json", "crates/vizier-service/src/auth.rs",
                  "frontend/src/index.ts", "proto/vizier/service/v1/service.proto", "/tmp/test.rs",
                  "crates/vizier-magic/src/../other.rs", "compliance/cases/sets/DRK/other.mtg"]
        with mock.patch("card_agent_semantic_gate.git", return_value=""):
            for path in allowed:
                self.assertTrue(contract.allowed_path(path, original, Path("."), "a" * 40, authority=authority), path)
            for path in denied:
                self.assertFalse(contract.allowed_path(path, original, Path("."), "a" * 40, authority=authority), path)
            for path in ("crates/vizier-magic-wire/src/wire/topology_flow.rs", "crates/vizier-magic-wire/src/wire/checkpoint_tests.rs"):
                self.assertTrue(contract.allowed_path(path, original, Path("."), "a" * 40, authority=authority))
                self.assertFalse(contract.allowed_path(path, original, Path("."), "a" * 40,
                    authority=foundation.authority(contract.AUTHORITY, foundation.LEGACY_VERSION)))
        with mock.patch("card_agent_semantic_gate.git", side_effect=lambda *args:
                        "120000 blob abc\tcrates/vizier-magic-state/src/state" if args[-1].endswith("/state") else ""):
            self.assertFalse(contract.allowed_path(allowed[0], original, Path("."), "a" * 40, authority=authority))

    def test_contract_escalation_routes_to_astra(self):
        from card_agent_profiles import escalation
        self.assertEqual(escalation("persisted-contract", informed_repairs=0, lineage_rounds=0), "astra-review")


if __name__ == "__main__":
    unittest.main()
