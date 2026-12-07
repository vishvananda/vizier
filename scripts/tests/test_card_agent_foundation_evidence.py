"""Per-card promotion links and job-wide execution obligations are distinct."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from test_card_agent_workflow import card, card_tools, implementation_job
from test_card_agent_epoch_build import builder
import card_agent_foundation_evidence as evidence
import card_promotion


CYLIX_CASES = [
    "foundation.effects.regeneration_replaces_destruction",
    "foundation.effects.regeneration_shields_are_one_shot",
    "foundation.mana.activated_random_discard_cost",
    "foundation.mana.activated_random_discard_cost_requires_card",
]
SOLDIER_CASES = ["foundation.combat.bear_damages_player"]
RUST_GUARDS = [
    "vizier-content-magic-compiler::compiler::tests::regeneration_spell_and_activation_share_one_typed_action",
    "vizier-content-magic-compiler::compiler_activated_tests::random_discard_target_pump_compiles_without_card_identity",
    "vizier-content-magic-compiler::artifact_tests::tests::artifact_round_trip_preserves_optional_untap_and_random_discard_cost",
    "vizier-content-magic-compiler::rules_text_tests::complex_canonical_text_is_a_semantic_fixed_point",
    "vizier-magic::game::combat_tests::final_lane::random_discard_cost_is_recorded_deterministically_and_survives_restore",
]


def repair_job(kind="parsed-consumer"):
    job = implementation_job(kind)
    job["set_code"] = "FEM"
    job["cards"] = [
        card("Draconian Cylix", "0880b36a-6141-4955-b532-cf88daca0869"),
        card("Vodalian Soldiers", "0e3ac78c-8a98-4786-b86c-ecfe61e13c83"),
    ]
    for entry in job["cards"]:
        entry["case_id"] = entry["case_id"].replace(".DRK.", ".FEM.")
        entry["case_path"] = entry["case_path"].replace("/DRK/", "/FEM/")
        entry["source"]["set"] = "FEM"
    job["evidence"].update({
        "foundation_cases": [*CYLIX_CASES, *SOLDIER_CASES],
        "set_cases": [entry["case_id"] for entry in job["cards"]],
        "compiler_tests": RUST_GUARDS[:2],
        "roundtrip_tests": RUST_GUARDS[2:4],
        "runtime_tests": RUST_GUARDS[4:],
    })
    return job


def write_shards(root, job):
    paths = []
    for entry, cases in zip(job["cards"], [CYLIX_CASES, SOLDIER_CASES]):
        case_path = root / entry["case_path"]
        case_path.parent.mkdir(parents=True, exist_ok=True)
        case_path.write_text((Path(__file__).resolve().parents[2] / entry["case_path"]).read_text())
        oracle = entry["oracle_id"]
        path = root / "fixtures/card-support/FEM/cards" / oracle[:2] / f"{oracle}.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({
            "schema": 2, "name": entry["name"], "oracle_id": oracle,
            "collector_numbers": ["1"], "import_status": "unsupported",
            "verification_status": "pending", "foundation_cases": cases, "set_cases": [],
        }))
        paths.append(path)
    return paths


def arguments_for(command, flag):
    return [command[index + 1] for index, item in enumerate(command) if item == flag]


class CardFoundationEvidenceTests(unittest.TestCase):
    def test_two_card_promotion_preserves_four_and_one_links(self):
        job = repair_job()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = write_shards(root, job)
            selected = card_tools.promotion_specs(job, root)
            self.assertEqual(selected, [
                (entry["oracle_id"], [*cases, entry["case_id"]])
                for entry, cases in zip(job["cards"], [CYLIX_CASES, SOLDIER_CASES])
            ])
            promoted = [card_promotion.Promotion(oracle, tuple(cases)) for oracle, cases in selected]
            card_promotion.promote("FEM", promoted, set(card_tools.declared_cases(job)), root=root)
            for path, cases in zip(paths, [CYLIX_CASES, SOLDIER_CASES]):
                self.assertEqual(json.loads(path.read_text())["foundation_cases"], sorted(cases))
            self.assertEqual(card_tools.promotion_specs(job, root), selected)
            self.assertEqual(builder.all_promotions([{"job": job}], "FEM", root), [
                {"oracle_id": oracle, "case_ids": sorted(cases)} for oracle, cases in selected
            ])

    def test_multi_card_missing_links_cannot_inherit_the_job_union(self):
        job = repair_job()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = write_shards(root, job)
            for invalid in ([], [CYLIX_CASES[0], CYLIX_CASES[0]], ["set.FEM.not-a-foundation"]):
                with self.subTest(invalid=invalid):
                    paths[0].write_text(json.dumps({"foundation_cases": invalid}))
                    with mock.patch.object(card_tools, "claim_agent_check") as claim, \
                            mock.patch.object(card_tools, "checked") as checked:
                        with self.assertRaisesRegex(ValueError, "select relevant existing foundation"):
                            card_tools.check_job_locked(root, job, [])
                        claim.assert_not_called()
                        checked.assert_not_called()
            paths[0].unlink()
            with self.assertRaisesRegex(ValueError, "select relevant existing foundation"):
                evidence.card_cases(root, job, job["cards"][0])
            paths[0].symlink_to(paths[1])
            with self.assertRaisesRegex(ValueError, "regular support shard"):
                evidence.card_cases(root, job, job["cards"][0])

    def test_single_card_default_is_only_used_without_explicit_links(self):
        job = repair_job()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_shards(root, job)
            job["cards"] = job["cards"][:1]
            self.assertEqual(evidence.card_cases(root, job, job["cards"][0]), CYLIX_CASES)
        with tempfile.TemporaryDirectory() as directory:
            self.assertEqual(evidence.card_cases(Path(directory), job, job["cards"][0]),
                             job["evidence"]["foundation_cases"])

    def test_each_dispatch_runs_global_cases_without_overlinking(self):
        extra = "foundation.effects.required_but_not_a_promotion_link"
        for kind in ("parsed-consumer", "compiler-cluster", "typed-foundation"):
            job = repair_job(kind)
            job["evidence"]["foundation_cases"].append(extra)
            with self.subTest(kind=kind), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                write_shards(root, job)
                with mock.patch.object(card_tools, "claim_agent_check") as claim, \
                        mock.patch.object(card_tools, "changed_paths", return_value=[]), \
                        mock.patch.object(card_tools, "check_environment", return_value={}), \
                        mock.patch.object(card_tools, "case_is_indexed", return_value=True), \
                        mock.patch.object(card_tools, "check_candidate_architecture"), \
                        mock.patch.object(card_tools.canonical_sources, "prepared"), \
                        mock.patch.object(card_tools, "check_exact_rust_tests") as rust, \
                        mock.patch.object(card_tools, "checked") as checked:
                    card_tools.check_job_locked(root, job, [])
                claim.assert_called_once_with(mock.ANY)
                rust.assert_called_once_with(root, RUST_GUARDS, {})
                commands = [call.args[0] for call in checked.call_args_list]
                execution = next(command for command in commands if "--case" in command)
                if kind == "parsed-consumer":
                    self.assertEqual(execution[:3], [
                        str(Path(card_tools.__file__).with_name("check-card-increment.sh")),
                        "--repository-root", str(root),
                    ])
                self.assertEqual(set(arguments_for(execution, "--case")), set(card_tools.declared_cases(job)))
                promotion = next(command for command in commands if "--promote" in command)
                self.assertEqual(arguments_for(promotion, "--promote"), [
                    f"{entry['oracle_id']}={','.join([*cases, entry['case_id']])}"
                    for entry, cases in zip(job["cards"], [CYLIX_CASES, SOLDIER_CASES])
                ])

    def test_parsed_check_propagates_global_rust_failure_before_promotion(self):
        job = repair_job()
        failure = subprocess.CalledProcessError(42, ["declared-rust-guard"])
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_shards(root, job)
            with mock.patch.object(card_tools, "claim_agent_check") as claim, \
                    mock.patch.object(card_tools, "changed_paths", return_value=[]), \
                    mock.patch.object(card_tools, "check_exact_rust_tests", side_effect=failure) as rust, \
                    mock.patch.object(card_tools, "checked") as checked:
                with self.assertRaises(subprocess.CalledProcessError) as raised:
                    card_tools.check_job_locked(root, job, [])
                self.assertIs(raised.exception, failure)
                self.assertEqual(rust.call_args.args[1], RUST_GUARDS)
                claim.assert_called_once_with(mock.ANY)
                checked.assert_not_called()

    def test_parsed_focused_tests_allow_only_declared_guards_and_do_not_replace_check(self):
        job = repair_job()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_shards(root, job)
            with mock.patch.object(card_tools, "claim_agent_budget") as budget, \
                    mock.patch.object(card_tools, "check_environment", return_value={}), \
                    mock.patch.object(card_tools, "check_exact_rust_tests") as rust, \
                    mock.patch.object(card_tools, "checked"):
                with self.assertRaisesRegex(ValueError, "exact declared Rust evidence"):
                    card_tools.test_job(root, job, ["vizier-magic::unrelated"])
                budget.assert_not_called()
                card_tools.test_job(root, job, [RUST_GUARDS[0]])
                rust.assert_called_once_with(root, [RUST_GUARDS[0]], {})
                budget.assert_called_once_with("focused_tests", 8, mock.ANY)
                rust.reset_mock()
                card_tools.test_job(root, job, [])
                rust.assert_called_once_with(root, RUST_GUARDS, {})
                rust.reset_mock()
                with mock.patch.object(card_tools, "claim_agent_check") as claim, \
                        mock.patch.object(card_tools, "changed_paths", return_value=[]):
                    card_tools.check_job_locked(root, job, [])
                claim.assert_called_once_with(mock.ANY)
                rust.assert_called_once_with(root, RUST_GUARDS, {})


if __name__ == "__main__":
    unittest.main()
