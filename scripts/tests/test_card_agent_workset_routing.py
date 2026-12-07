"""Luna handles bounded work; runtime hazards retain the stronger owner."""

import copy
import unittest

from test_card_agent_epoch_build import job, ORACLES
import test_card_agent_supervisor_policy as policy_tests
import card_agent_workset_contract as contract
import card_agent_workset_routing as routing


class WorksetRoutingTests(unittest.TestCase):
    def setUp(self):
        self.job = job("FEM", "sample", ORACLES[0], "compliance/cases/sets/FEM/sample.mtg")
        self.compiler = "crates/vizier-content-magic/src/rules_text/numeric_render.rs"
        self.runtime = "crates/vizier-magic/src/game/actions.rs"

    def profile(self, risk=None):
        return routing.profile(self.job, contract.AUTHORITY, risk)

    def risk(self, kind, owners, hazards=()):
        return {"kind": kind, "hazards": list(hazards), "owners": owners,
                "reason": "Use this existing owner with the complete supplied proof."}

    def test_existing_semantics_and_compiler_are_luna(self):
        self.assertEqual(self.profile(), "luna-edit")
        policy_tests.SupervisorCompilerPolicyTests.compiler_evidence(self.job)
        self.job["path_grant"]["exact"].append(self.compiler)
        self.assertEqual(self.profile(), "luna-edit")
        self.assertEqual(self.profile(self.risk("bounded-compiler", [self.compiler])), "luna-edit")

    def test_runtime_defaults_to_astra_but_exact_reviewed_leaf_can_use_luna(self):
        self.job["path_grant"]["exact"].append(self.runtime)
        self.assertEqual(self.profile(), "astra-implement")
        self.job.update(job_kind="typed-foundation", examples=[self.runtime])
        self.job["evidence"].update(runtime_tests=["vizier-magic::game::sample"], foundation_cases=["foundation.sample"])
        risk = self.risk("specified-leaf", [self.runtime])
        self.assertEqual(self.profile(risk), "luna-edit")
        for hazard in routing.HAZARDS:
            with self.subTest(hazard=hazard):
                self.assertEqual(self.profile({**risk, "hazards": [hazard]}), "astra-implement")
        self.job["examples"] = []
        self.assertEqual(self.profile(risk), "astra-implement")

    def test_assessment_cannot_omit_an_owner_or_invent_a_leaf(self):
        with self.assertRaisesRegex(ValueError, "no granted runtime"):
            self.profile(self.risk("specified-leaf", []))
        self.job["path_grant"]["exact"].extend([self.compiler, self.runtime])
        with self.assertRaisesRegex(ValueError, "every granted production owner"):
            self.profile(self.risk("specified-leaf", [self.runtime]))

    def test_unknown_risks_fail_closed(self):
        risk = self.risk("existing-semantics", [])
        for change in ({"hazards": ["seems-easy"]}, {"model": "luna"}, {"reason": ""}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.profile({**copy.deepcopy(risk), **change})

    def test_new_public_proof_path_is_test_only_and_legacy_authority_stays_closed(self):
        path = "crates/vizier-content-magic-compiler/tests/vizier_content_compiler_pronoun_tests.rs"
        self.assertIsNone(contract.repair.source_owner_kind(path, authority=contract.AUTHORITY))
        self.assertTrue(contract.repair.allowed_path(path, self.job, None, None, authority=contract.AUTHORITY))
        self.assertFalse(contract.repair.allowed_path(path, self.job, None, None, authority=contract.LEGACY_AUTHORITY))
        self.assertFalse(contract.repair.allowed_path(path.replace("_tests.rs", ".rs"), self.job, None, None,
                                                     authority=contract.AUTHORITY))
