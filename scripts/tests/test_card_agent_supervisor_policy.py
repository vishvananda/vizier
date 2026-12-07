"""Supervisor grants follow committed compiler owners, not a stale directory."""

import copy
from pathlib import Path
import tempfile
import unittest

from test_card_agent_astra import review_job
from test_card_agent_epoch_build import create_repo, job as card_job, output, run, ORACLES
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract


COMPILER = "crates/vizier-content-magic-compiler/src/"
FLAT = COMPILER + "compiler_activated.rs"
LEGACY = COMPILER + "compiler/activated.rs"
CASE = "compliance/cases/sets/FEM/example.mtg"


class SupervisorCompilerPolicyTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo, self.empty = create_repo(self.root / "repo")
        for path in (FLAT, LEGACY, COMPILER + "compiler.rs", COMPILER + "scryfall.rs",
                     COMPILER + "compiler_hash.rs", COMPILER + "compiler_schema.rs",
                     COMPILER + "compiler_codec.rs", COMPILER + "compiler_snapshot.rs"):
            target = self.repo / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text("// existing owner\n")
        (self.repo / (COMPILER + "compiler_link.rs")).symlink_to("compiler_activated.rs")
        (self.repo / (COMPILER + "compiler/linked")).symlink_to(".", target_is_directory=True)
        run(("git", "add", "."), self.repo)
        run(("git", "commit", "--quiet", "-m", "Existing compiler owners"), self.repo)
        self.base = output(("git", "rev-parse", "HEAD"), self.repo)
        self.original = card_job("FEM", "example", ORACLES[0], CASE)
        self.original["base_ref"] = self.base

    def allowed(self, path, *, target=None):
        return contract.allowed_path(path, self.original, self.repo, target or self.base)

    def proposal(self, original=None):
        original = original or self.original
        header = {"authority": contract.AUTHORITY, "epoch_id": "epoch-4", "failed_build_id": "build-1", "review_id": "review-1", "green_base": self.base}
        plan = {**review_job(), "contract": contract.CONTRACT, "job_kind": "supervisor",
                "base_ref": self.base, "execution_profile": "astra-supervise", "evidence": [
                    supervisor.evidence("repair-context", header),
                    supervisor.evidence("candidate-1", {"candidate_id": "candidate-1", "commit": self.base, "job": original})]}
        result = {"decision": "repair", "summary": "Preserve source-bound duration in the shared compiler owner.",
                  "replacements": [{"candidate_id": "candidate-1", "assignment": {
                      key: copy.deepcopy(original[key]) for key in contract.ASSIGNMENT_FIELDS}}]}
        return plan, result

    @staticmethod
    def compiler_evidence(assignment):
        assignment.update(job_kind="compiler-cluster", delivery_scope="engine-local")
        assignment["claims"]["semantic"] = ["activated.source-duration"]
        assignment["evidence"].update(
            compiler_tests=["vizier-content-magic-compiler::compiler_activated_tests::source_duration"],
            roundtrip_tests=["vizier-content-magic-compiler::artifact_tests::source_duration_roundtrip"])

    def test_existing_flat_and_legacy_owners_are_allowed_at_the_exact_target(self):
        for path in (FLAT, COMPILER + "compiler.rs", LEGACY):
            with self.subTest(path=path):
                self.assertTrue(self.allowed(path))
                self.assertEqual(contract.source_owner_kind(path), "compiler")
                self.assertFalse(self.allowed(path, target=self.empty))
        self.assertEqual(contract.POLICY, "card-supervisor-v2")
        self.assertEqual(contract.AUTHORITY["version"], contract.POLICY)

    def test_new_untracked_and_noncompiler_production_files_are_not_granted(self):
        untracked = COMPILER + "compiler_untracked.rs"
        (self.repo / untracked).write_text("// unreviewed owner\n")
        for path in (untracked, COMPILER + "compiler_invented.rs", COMPILER + "scryfall.rs",
                     COMPILER + "compiler_extra/owner.rs", COMPILER + "compiler_activated.py"):
            with self.subTest(path=path):
                self.assertFalse(self.allowed(path))

    def test_traversal_noncanonical_and_symlink_owners_are_rejected(self):
        for path in (COMPILER + "compiler/../compiler_activated.rs", COMPILER + "./compiler_activated.rs",
                     COMPILER + "/compiler_activated.rs", "/" + FLAT, FLAT + "\0",
                     FLAT.replace("/", "\\"), COMPILER + "compiler_link.rs",
                     COMPILER + "compiler/linked/activated.rs",
                     "compliance/cases/foundation/../../outside.check"):
            with self.subTest(path=path):
                self.assertFalse(self.allowed(path))

    def test_protected_existing_names_remain_blocked_even_in_original_grant(self):
        for part in contract.AUTHORITY["protected_name_parts"]:
            path = COMPILER + "compiler_" + part + ".rs"
            self.original["path_grant"]["exact"].append(path)
            with self.subTest(path=path):
                self.assertFalse(self.allowed(path))
        self.assertFalse(self.allowed("crates/vizier-content-magic/src/model.rs"))

    def test_inherited_checkpoint_test_is_preserved_without_granting_production_checkpoint_code(self):
        test = "crates/vizier-magic-wire/src/wire/checkpoint_evaluation_draw_chain_tests.rs"
        target = self.repo / test
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("// existing test\n")
        run(("git", "add", "."), self.repo)
        run(("git", "commit", "--quiet", "-m", "Existing wire test"), self.repo)
        self.base = output(("git", "rev-parse", "HEAD"), self.repo)
        self.original["base_ref"] = self.base
        self.original["path_grant"]["exact"].append(test)
        self.assertTrue(self.allowed(test))
        self.assertFalse(self.allowed("crates/vizier-magic-wire/src/wire/checkpoint.rs"))

    def test_flat_and_legacy_repairs_share_the_compiler_evidence_gate(self):
        for owner in (FLAT, LEGACY):
            with self.subTest(owner=owner):
                plan, result = self.proposal()
                assignment = result["replacements"][0]["assignment"]
                assignment["path_grant"]["exact"].append(owner)
                with self.assertRaisesRegex(ValueError, "compiler repairs require"):
                    contract.manifest(plan, result, self.repo)
                self.compiler_evidence(assignment)
                for field in ("compiler_tests", "roundtrip_tests"):
                    incomplete = copy.deepcopy(result)
                    incomplete["replacements"][0]["assignment"]["evidence"][field] = []
                    with self.assertRaisesRegex(ValueError, "requires " + field):
                        contract.manifest(plan, incomplete, self.repo)
                manifest = contract.manifest(plan, result, self.repo)
                self.assertIn(owner, manifest["replacements"][0]["job"]["path_grant"]["exact"])

    def test_original_required_flat_grant_and_evidence_cannot_be_dropped(self):
        original = copy.deepcopy(self.original)
        self.compiler_evidence(original)
        original["path_grant"] = {"exact": [CASE, FLAT], "required": [CASE, FLAT], "max_changed_files": 2}
        plan, result = self.proposal(original)
        replacement = contract.manifest(plan, result, self.repo)["replacements"][0]["job"]
        self.assertEqual(replacement["path_grant"]["required"], [CASE, FLAT])
        self.assertEqual(replacement["evidence"], original["evidence"])
        result["replacements"][0]["assignment"]["path_grant"]["required"].remove(FLAT)
        with self.assertRaisesRegex(ValueError, "cannot weaken required paths"):
            contract.manifest(plan, result, self.repo)

    def test_old_authority_packet_cannot_silently_gain_flat_owner_permission(self):
        plan, result = self.proposal()
        header, _ = contract.context(plan)
        header["authority"]["version"] = "card-supervisor-v1"
        del header["authority"]["existing_source_patterns"]
        plan["evidence"][0] = supervisor.evidence("repair-context", header)
        with self.assertRaisesRegex(ValueError, "authority policy changed"):
            contract.manifest(plan, result, self.repo)


if __name__ == "__main__":
    unittest.main()
