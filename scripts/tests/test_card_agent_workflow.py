from __future__ import annotations

import importlib.util
import gzip
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_contract as contract
import card_agent_coordinator as coordinator
import card_agent_context as context
import card_agent_dossier as dossier
import card_agent_provenance as provenance
import card_agent_resources as resources
import card_agent_snapshots as snapshots

COORDINATOR_PATH = SCRIPTS / "card_agent_coordinator.py"
SPEC = importlib.util.spec_from_file_location("vizier_card_agent_coordinator", COORDINATOR_PATH)
assert SPEC is not None and SPEC.loader is not None
coordinator = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = coordinator
SPEC.loader.exec_module(coordinator)

VERIFY_PATH = SCRIPTS / "card-agent-verify.py"
VERIFY_SPEC = importlib.util.spec_from_file_location("vizier_card_agent_verify", VERIFY_PATH)
assert VERIFY_SPEC is not None and VERIFY_SPEC.loader is not None
verifier = importlib.util.module_from_spec(VERIFY_SPEC)
sys.modules[VERIFY_SPEC.name] = verifier
VERIFY_SPEC.loader.exec_module(verifier)

BASE_PROOF_PATH = SCRIPTS / "card-agent-prove-base.py"
BASE_PROOF_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_prove_base", BASE_PROOF_PATH
)
assert BASE_PROOF_SPEC is not None and BASE_PROOF_SPEC.loader is not None
base_proof = importlib.util.module_from_spec(BASE_PROOF_SPEC)
sys.modules[BASE_PROOF_SPEC.name] = base_proof
BASE_PROOF_SPEC.loader.exec_module(base_proof)

RUNNER_PATH = SCRIPTS / "card-agent-runner.py"
RUNNER_SPEC = importlib.util.spec_from_file_location("vizier_card_agent_runner", RUNNER_PATH)
assert RUNNER_SPEC is not None and RUNNER_SPEC.loader is not None
runner = importlib.util.module_from_spec(RUNNER_SPEC)
sys.modules[RUNNER_SPEC.name] = runner
RUNNER_SPEC.loader.exec_module(runner)

TOOLS_PATH = SCRIPTS / "card_agent_tools.py"
TOOLS_SPEC = importlib.util.spec_from_file_location("vizier_card_agent_tools", TOOLS_PATH)
assert TOOLS_SPEC is not None and TOOLS_SPEC.loader is not None
card_tools = importlib.util.module_from_spec(TOOLS_SPEC)
sys.modules[TOOLS_SPEC.name] = card_tools
TOOLS_SPEC.loader.exec_module(card_tools)

LAUNCH_PATH = SCRIPTS / "card-agent-launch.py"
LAUNCH_SPEC = importlib.util.spec_from_file_location("vizier_card_agent_launch", LAUNCH_PATH)
assert LAUNCH_SPEC is not None and LAUNCH_SPEC.loader is not None
launcher = importlib.util.module_from_spec(LAUNCH_SPEC)
sys.modules[LAUNCH_SPEC.name] = launcher
LAUNCH_SPEC.loader.exec_module(launcher)

VALIDATION_LAUNCH_PATH = SCRIPTS / "card-agent-validation-launch.py"
VALIDATION_LAUNCH_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_validation_launch", VALIDATION_LAUNCH_PATH
)
assert VALIDATION_LAUNCH_SPEC is not None and VALIDATION_LAUNCH_SPEC.loader is not None
validation_launcher = importlib.util.module_from_spec(VALIDATION_LAUNCH_SPEC)
sys.modules[VALIDATION_LAUNCH_SPEC.name] = validation_launcher
VALIDATION_LAUNCH_SPEC.loader.exec_module(validation_launcher)

PHASE_PATH = SCRIPTS / "card-agent-phase.py"
PHASE_SPEC = importlib.util.spec_from_file_location("vizier_card_agent_phase", PHASE_PATH)
assert PHASE_SPEC is not None and PHASE_SPEC.loader is not None
phase = importlib.util.module_from_spec(PHASE_SPEC)
sys.modules[PHASE_SPEC.name] = phase
PHASE_SPEC.loader.exec_module(phase)

COHORT_PATH = SCRIPTS / "card-agent-cohort.py"
COHORT_SPEC = importlib.util.spec_from_file_location("vizier_card_agent_cohort", COHORT_PATH)
assert COHORT_SPEC is not None and COHORT_SPEC.loader is not None
cohort_runner = importlib.util.module_from_spec(COHORT_SPEC)
sys.modules[COHORT_SPEC.name] = cohort_runner
COHORT_SPEC.loader.exec_module(cohort_runner)

CLEANUP_PATH = SCRIPTS / "card-agent-cleanup.py"
CLEANUP_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_cleanup", CLEANUP_PATH
)
assert CLEANUP_SPEC is not None and CLEANUP_SPEC.loader is not None
cleanup = importlib.util.module_from_spec(CLEANUP_SPEC)
sys.modules[CLEANUP_SPEC.name] = cleanup
CLEANUP_SPEC.loader.exec_module(cleanup)

BACKLOG_PATH = SCRIPTS / "card-agent-backlog.py"
BACKLOG_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_backlog", BACKLOG_PATH
)
assert BACKLOG_SPEC is not None and BACKLOG_SPEC.loader is not None
backlog = importlib.util.module_from_spec(BACKLOG_SPEC)
sys.modules[BACKLOG_SPEC.name] = backlog
BACKLOG_SPEC.loader.exec_module(backlog)


def card(name: str = "Example", oracle_id: str = "11111111-1111-4111-8111-111111111111") -> dict:
    slug = name.lower().replace(" ", "-")
    return {
        "name": name,
        "oracle_id": oracle_id,
        "case_id": f"set.DRK.{slug}",
        "case_path": f"compliance/cases/sets/DRK/{slug}.mtg",
        "proof": "Prove the complete Oracle behavior.",
        "source": {
            "set": "DRK",
            "collector_number": "1",
            "mana_cost": "{1}",
            "type_line": "Artifact",
            "oracle_text": "Example text.",
            "power": None,
            "toughness": None,
            "keywords": [],
        },
        "blockers": [],
    }


def investigation_job() -> dict:
    return {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": "drk-investigate-example",
        "base_ref": "a" * 40,
        "set_code": "DRK",
        "job_kind": "investigation",
        "route": "B",
        "delivery_scope": "review",
        "cards": [card()],
        "examples": [],
        "cluster": {
            "rank": 1,
            "semantic_fragments": ["continuous:example"],
            "ability_clauses": ["example text."],
            "likely_primitives": ["ActionKind::CreateContinuousEffect"],
        },
        "questions": ["What reusable typed contract owns this behavior?"],
    }


def implementation_job(kind: str = "typed-foundation") -> dict:
    route = "B" if kind == "typed-foundation" else "A"
    semantic = ["continuous.example"]
    boundaries = (
        ["typed-ir", "semantic-hash", "artifact-codec", "rules-text-renderer", "rules-text-decoder", "version-migration"]
        if kind == "typed-foundation"
        else []
    )
    return {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": f"drk-{kind}-example",
        "base_ref": "a" * 40,
        "set_code": "DRK",
        "job_kind": kind,
        "route": route,
        "delivery_scope": "engine-local" if kind == "typed-foundation" else "card-local",
        "cards": [card()],
        "examples": [],
        "capability_id": "continuous.example",
        "contract_spec": "One typed, identity-independent example operation.",
        "claims": {
            "semantic": semantic,
            "source_domains": ["rules.continuous"],
            "serialized_boundaries": boundaries,
        },
        "path_grant": {
            "exact": [
                "crates/vizier-rules/src/example.rs",
                "compliance/cases/foundation/05-effects/example.mtg",
                "compliance/cases/sets/DRK/example.mtg",
            ],
            "required": [
                "crates/vizier-rules/src/example.rs",
                "compliance/cases/foundation/05-effects/example.mtg",
                "compliance/cases/sets/DRK/example.mtg",
            ],
            "max_changed_files": 3,
        },
        "evidence": {
            "compiler_tests": ["vizier-content-magic-compiler::tests::example"],
            "foundation_cases": ["foundation.effects.example"] if kind == "typed-foundation" else [],
            "set_cases": ["set.DRK.example"],
            "roundtrip_tests": ["vizier-content-magic::tests::example_roundtrip"],
            "runtime_tests": ["vizier-magic::tests::example"] if kind == "typed-foundation" else [],
            "performance_workloads": [],
        },
        "dependencies": ["drk-investigate-example"],
    }


def investigation_result() -> dict:
    return {
        "contract": contract.RESULT_CONTRACT,
        "schema_version": 1,
        "job_id": "drk-investigate-example",
        "decision": "completed",
        "summary": "A reusable typed leaf is required.",
        "route": "B",
        "capability_id": "continuous.example",
        "implementation_kind": "typed-foundation",
        "contract_spec": "One typed, identity-independent example operation.",
        "existing_owner_paths": ["crates/vizier-rules/src/model.rs"],
        "source_domains": ["rules.continuous"],
        "proposed_changed_paths": [
            "crates/vizier-content-magic-compiler/src/compiler_static.rs",
            "crates/vizier-content-magic-compiler/src/compiler_static_tests.rs",
            "crates/vizier-rules/src/model.rs",
            "crates/vizier-rules/src/ruleset.rs",
            "crates/vizier-content-magic/src/hash_program_ir.rs",
            "crates/vizier-content-magic/src/artifact.rs",
            "crates/vizier-content-magic/src/artifact/catalog.rs",
            "crates/vizier-content-magic/src/rules_text/continuous_render.rs",
            "crates/vizier-content-magic/src/rules_text/decode.rs",
            "policy/compatibility-versions.json",
            "policy/version-migrations.json",
            "compliance/cases/foundation/05-effects/example.mtg",
            "compliance/cases/foundation/05-effects/example.check",
        ],
        "serialization": {
            "representation_change": True,
            "semantic_hash": True,
            "artifact_codec": True,
            "rules_text_renderer": True,
            "rules_text_decoder": True,
            "version_migration": True,
        },
        "evidence": {
            "compiler_tests": [
                "vizier-content-magic-compiler::compiler_static_tests::example_source"
            ],
            "foundation_cases": ["foundation.effects.example"],
            "set_cases": ["set.DRK.example"],
            "roundtrip_tests": ["vizier-content-magic::tests::example_roundtrip"],
            "runtime_tests": ["vizier-magic::tests::example"],
            "performance_workloads": [],
        },
        "dependencies": [],
        "remaining_clauses": [],
        "reason": "The existing IR cannot express the contribution.",
    }


class CardAgentContractTests(unittest.TestCase):
    def test_isolated_worktrees_receive_the_complete_research_corpus(self) -> None:
        self.assertEqual(
            set(snapshots.SNAPSHOTS),
            {
                "default-cards.jsonl.gz",
                "oracle-cards.jsonl.gz",
                "oracle-faces.jsonl.gz",
                "oracle-grammar-source.jsonl.gz",
                "rulings.jsonl.gz",
                "magic-comprehensive-rules-2026-08-07.txt",
                "magic-tournament-rules-2026-02-27.pdf",
            },
        )

    def test_resource_measurements_normalize_darwin_bytes_to_kib(self) -> None:
        usage = type("Usage", (), {"ru_maxrss": 31_522_816})()
        self.assertEqual(resources.maximum_resident_kib(usage, "darwin"), 30_784)
        self.assertEqual(resources.maximum_resident_kib(usage, "linux"), 31_522_816)

    def test_editor_sandbox_override_requires_an_operator_acknowledgement(self) -> None:
        with mock.patch.dict(
            "os.environ", {"VIZIER_CARD_AGENT_SANDBOX_OVERRIDE": "danger-full-access"}, clear=True
        ):
            with self.assertRaisesRegex(ValueError, "UNSANDBOXED_ACK"):
                runner.agent_sandbox("compiler-cluster")
            self.assertEqual(runner.agent_sandbox("investigation"), "read-only")
        with mock.patch.dict(
            "os.environ",
            {
                "VIZIER_CARD_AGENT_SANDBOX_OVERRIDE": "danger-full-access",
                "VIZIER_CARD_AGENT_UNSANDBOXED_ACK": "1",
            },
            clear=True,
        ):
            self.assertEqual(runner.agent_sandbox("compiler-cluster"), "danger-full-access")

    def test_failed_editor_attempt_removes_only_its_worktree(self) -> None:
        paths = {"worktree": Path("/attempt/jobs/job/worktree")}
        with mock.patch.object(runner, "remove_worktree") as remove:
            runner.cleanup_failed_worktree(
                paths, {"job_kind": "compiler-cluster"}, keep_worktree=False
            )
            remove.assert_called_once_with(paths["worktree"])
            remove.reset_mock()
            runner.cleanup_failed_worktree(
                paths, {"job_kind": "investigation"}, keep_worktree=False
            )
            runner.cleanup_failed_worktree(
                paths, {"job_kind": "compiler-cluster"}, keep_worktree=True
            )
            remove.assert_not_called()

    def test_editor_executor_requires_cargo_before_starting_luna(self) -> None:
        with mock.patch.object(runner.shutil, "which", return_value=None):
            with self.assertRaisesRegex(ValueError, "requires cargo"):
                runner.require_executor_tools({"job_kind": "compiler-cluster"})
            runner.require_executor_tools({"job_kind": "investigation"})

    def test_editor_timeouts_allow_max_reasoning_and_bounded_checks(self) -> None:
        self.assertEqual(runner.TIMEOUTS["investigation"], 12 * 60)
        self.assertEqual(runner.TIMEOUTS["parsed-consumer"], 60 * 60)
        self.assertEqual(runner.TIMEOUTS["compiler-cluster"], 45 * 60)
        self.assertEqual(runner.TIMEOUTS["typed-foundation"], 60 * 60)
        self.assertEqual(runner.execution_timeout({"job_kind": "typed-foundation", "execution_profile": "astra-implement"}), 90 * 60)
        self.assertEqual(runner.execution_timeout({"job_kind": "compiler-cluster", "execution_profile": "astra-implement"}), 90 * 60)
        self.assertEqual(runner.execution_timeout({"job_kind": "compiler-cluster", "execution_profile": "luna-edit"}), 45 * 60)
        # The profile limit must not undercut the per-kind Luna caps.
        for kind in ("parsed-consumer", "compiler-cluster", "typed-foundation"):
            self.assertEqual(runner.execution_timeout({"job_kind": kind, "execution_profile": "luna-edit"}),
                             runner.TIMEOUTS[kind])
        self.assertEqual(runner.execution_timeout({"job_kind": "investigation", "execution_profile": "luna-edit"}), 12 * 60)

    def test_json_schemas_track_current_contract_envelopes(self) -> None:
        job_schema = json.loads((SCRIPTS / "card-agent-job.schema.json").read_text())
        result_schema = json.loads((SCRIPTS / "card-agent-result.schema.json").read_text())
        self.assertEqual(set(job_schema["properties"]["job_kind"]["enum"]), contract.JOB_KINDS)
        self.assertEqual(job_schema["properties"]["contract"]["const"], contract.JOB_CONTRACT)
        self.assertEqual(
            result_schema["properties"]["contract"]["const"], contract.RESULT_CONTRACT
        )
        self.assertEqual(
            set(result_schema["properties"]["decision"]["enum"]),
            {"completed", "needs_foundation", "needs_review", "refused"},
        )

    def test_accepts_distinct_investigation_and_implementation_roles(self) -> None:
        self.assertEqual(contract.parse_job(investigation_job())["job_kind"], "investigation")
        self.assertEqual(contract.parse_job(implementation_job())["job_kind"], "typed-foundation")
        self.assertEqual(
            contract.parse_job(implementation_job("compiler-cluster"))["job_kind"],
            "compiler-cluster",
        )

    def test_a_multi_face_card_packet_takes_its_text_from_its_faces(self) -> None:
        source = {"name": "Front // Back", "oracle_id": "11111111-1111-4111-8111-111111111111",
                  "collector_number": "7", "type_line": "Creature — Elf // Sorcery", "keywords": [],
                  "card_faces": [{"name": "Front", "mana_cost": "{G}", "oracle_text": "Reach"},
                                 {"name": "Back", "mana_cost": "{1}{G}", "oracle_text": "Draw a card."}]}
        card = coordinator.card_packet("AFC", {"blockers": []}, source)
        self.assertEqual(card["source"]["oracle_text"], "Reach\n//\nDraw a card.")
        self.assertEqual(card["source"]["mana_cost"], "{G} // {1}{G}")
        self.assertIn("Reach", card["proof"])
        single = {**source, "oracle_text": "Flying", "mana_cost": "{W}"}
        self.assertEqual(coordinator.card_packet("AFC", {"blockers": []}, single)["source"]["oracle_text"], "Flying")

    def test_capability_ids_may_start_with_a_digit_like_their_set_code(self) -> None:
        job = implementation_job()
        job["capability_id"] = "10e.parsed.01"
        self.assertEqual(contract.parse_job(job)["capability_id"], "10e.parsed.01")
        for invalid in (".10e.parsed", "10E.parsed", "1_e.parsed"):
            job["capability_id"] = invalid
            with self.subTest(invalid=invalid), self.assertRaisesRegex(ValueError, "capability_id"):
                contract.parse_job(job)

    def test_investigation_prompt_states_materializable_output_constraints(self) -> None:
        prompt = (SCRIPTS / "card-agent-investigation-prompt-v1.txt").read_text(
            encoding="utf-8"
        )
        self.assertIn("underscores are forbidden", prompt)
        self.assertIn("remaining_clauses` contains short unresolved-clause strings", prompt)
        self.assertIn("Route A `proposed_changed_paths` may contain only", prompt)
        self.assertIn("Leave Route A `foundation_cases`", prompt)
        self.assertIn("never put a file path in `foundation_cases`", prompt)

    def test_typed_ir_job_must_own_every_serialization_layer(self) -> None:
        job = implementation_job()
        job["claims"]["serialized_boundaries"].remove("rules-text-decoder")
        with self.assertRaisesRegex(ValueError, "rules-text-decoder"):
            contract.parse_job(job)

    def test_investigation_cannot_omit_renderer_or_decoder_work(self) -> None:
        job = investigation_job()
        result = investigation_result()
        result["serialization"]["rules_text_renderer"] = False
        with self.assertRaisesRegex(ValueError, "rules_text_renderer"):
            contract.parse_result(result, job)

    def test_investigation_accepts_complete_owner_census_but_rejects_fake_workload(self) -> None:
        job = investigation_job()
        result = investigation_result()
        result["existing_owner_paths"] = [
            f"crates/vizier-content-magic/src/owner-{index}.rs" for index in range(32)
        ]
        result["evidence"]["performance_workloads"] = ["l200"]
        self.assertEqual(contract.parse_result(result, job)["route"], "B")
        result["evidence"]["performance_workloads"] = ["invented-selector-benchmark"]
        with self.assertRaisesRegex(ValueError, "unsupported IDs"):
            contract.parse_result(result, job)

    def test_route_a_investigation_requires_compiler_evidence(self) -> None:
        job = investigation_job()
        job["route"] = "A"
        result = investigation_result()
        result.update(
            {
                "route": "A",
                "implementation_kind": "compiler-cluster",
                "source_domains": ["compiler.example"],
                "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
                "evidence": {
                    **result["evidence"],
                    "compiler_tests": [],
                },
            }
        )
        with self.assertRaisesRegex(ValueError, "compiler_tests"):
            contract.parse_result(result, job)

    def test_completed_investigation_rejects_path_shaped_test_names(self) -> None:
        job = investigation_job()
        job["route"] = "A"
        result = investigation_result()
        result.update(
            {
                "route": "A",
                "capability_id": "compiler.example",
                "implementation_kind": "compiler-cluster",
                "source_domains": ["compiler.example"],
                "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
                "evidence": {
                    "compiler_tests": ["crates/example.rs::test"],
                    "foundation_cases": [],
                    "set_cases": ["set.DRK.example"],
                    "roundtrip_tests": ["vizier-content-magic-compiler::rules_text_tests::example"],
                    "runtime_tests": [],
                    "performance_workloads": [],
                },
            }
        )
        with self.assertRaisesRegex(ValueError, "package::exact_test_filter"):
            contract.parse_result(result, job)

    def test_route_a_investigation_rejects_global_source_ownership(self) -> None:
        job = investigation_job()
        job["route"] = "A"
        result = investigation_result()
        result.update(
            {
                "route": "A",
                "implementation_kind": "compiler-cluster",
                "source_domains": ["oracle"],
                "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
            }
        )
        with self.assertRaisesRegex(ValueError, "source-domain ownership"):
            contract.parse_result(result, job)

    def test_source_sacrifice_cannot_be_misclassified_as_selected_cost(self) -> None:
        job = investigation_job()
        job["route"] = "A"
        job["cards"][0]["source"]["oracle_text"] = (
            "{G}, {T}, Sacrifice this creature: Destroy target artifact."
        )
        result = investigation_result()
        result.update(
            {
                "route": "A",
                "implementation_kind": "compiler-cluster",
                "source_domains": ["compiler.activated"],
                "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
                "contract_spec": (
                    "Use AdditionalCostSpec::SacrificePermanent to pay the source cost."
                ),
            }
        )
        original = result["contract_spec"]
        for name in (
            "AdditionalCostSpec::SacrificePermanent",
            "AdditionalCostSpec::Sacrifice",
            "AdditionalCostExtension::SacrificePermanents",
        ):
            with self.subTest(cost=name):
                result["contract_spec"] = original.replace("AdditionalCostSpec::SacrificePermanent", name)
                with self.assertRaisesRegex(ValueError, "sacrifices_source"):
                    contract.parse_result(result, job)

    def test_source_sacrifice_allows_explicit_selected_cost_prohibition(self) -> None:
        job = investigation_job()
        job["route"] = "A"
        job["cards"][0]["source"]["oracle_text"] = (
            "{G}, {T}, Sacrifice this creature: Destroy target artifact."
        )
        result = investigation_result()
        result.update(
            {
                "route": "A",
                "implementation_kind": "compiler-cluster",
                "source_domains": ["compiler.activated"],
                "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
                "contract_spec": (
                    "Reuse activation.sacrifices_source=true. Do not use "
                    "AdditionalCostSpec::SacrificePermanent, which selects another permanent."
                ),
            }
        )
        original = result["contract_spec"]
        for name in (
            "AdditionalCostSpec::SacrificePermanent",
            "AdditionalCostSpec::Sacrifice",
            "AdditionalCostExtension::SacrificePermanents",
        ):
            with self.subTest(cost=name):
                result["contract_spec"] = original.replace("AdditionalCostSpec::SacrificePermanent", name)
                self.assertEqual(contract.parse_result(result, job)["route"], "A")


class CardAgentPlannerTests(unittest.TestCase):
    def test_missing_foundation_fails_before_build_and_selected_shard_proof_is_run(self):
        value = implementation_job("compiler-cluster")
        value["job_kind"] = "parsed-consumer"
        with tempfile.TemporaryDirectory() as directory, mock.patch.object(card_tools, "checked") as checked:
            root = Path(directory)
            with self.assertRaisesRegex(ValueError, "select relevant existing foundation"):
                card_tools.promotion_specs(value, root)
            with mock.patch.object(card_tools, "claim_agent_check") as claim:
                with self.assertRaisesRegex(ValueError, "select relevant existing foundation"):
                    card_tools.check_job_locked(root, value, [])
                claim.assert_not_called()
            checked.assert_not_called()
            oracle = value["cards"][0]["oracle_id"]
            shard = root / "fixtures/card-support/DRK/cards" / oracle[:2] / f"{oracle}.json"
            shard.parent.mkdir(parents=True)
            shard.write_text(json.dumps({"foundation_cases": ["foundation.effects.targeting"]}))
            self.assertEqual(card_tools.promotion_specs(value, root), [(oracle, ["foundation.effects.targeting", value["cards"][0]["case_id"]])])
            with mock.patch.object(card_tools, "claim_agent_check") as claim, \
                    mock.patch.object(card_tools, "check_assigned_cases"), \
                    mock.patch.object(card_tools, "changed_paths", return_value=[]), \
                    mock.patch.object(card_tools, "check_exact_rust_tests"):
                card_tools.check_job_locked(root, value, [])
                claim.assert_called_once_with(mock.ANY)
            self.assertIn(f"{oracle}=foundation.effects.targeting,set.DRK.example", checked.call_args_list[0].args[0])
            value["cohort_promotions"] = [{"oracle_id": oracle, "case_ids": [value["cards"][0]["case_id"]]}]
            with self.assertRaisesRegex(ValueError, "select relevant existing foundation"):
                card_tools.promotion_specs(value, root)

    def test_parsed_check_preserves_foundation_evidence_and_propagates_pack_failure(self) -> None:
        value = implementation_job("compiler-cluster")
        value["job_kind"] = "parsed-consumer"
        value["evidence"]["foundation_cases"] = ["foundation.effects.reviewed-contract"]
        expected = (
            value["cards"][0]["oracle_id"] + "=foundation.effects.reviewed-contract,"
            + value["cards"][0]["case_id"]
        )
        for exit_code in (0, 37):
            with self.subTest(exit_code=exit_code), tempfile.TemporaryDirectory() as directory:
                root = Path(directory) / "candidate"
                scripts = root / "scripts"
                scripts.mkdir(parents=True)
                stale = scripts / "check-card-increment.sh"
                stale.write_text("#!/bin/sh\nexit 99\n")
                stale.chmod(0o755)
                increment = Path(directory) / "trusted-check-card-increment.sh"
                increment.write_text(
                    f"#!{sys.executable}\n"
                    "import pathlib, sys\n"
                    f"assert sys.argv[1:3] == ['--repository-root', {str(root)!r}]\n"
                    f"assert pathlib.Path.cwd() == pathlib.Path({str(root)!r}).resolve()\n"
                    f"assert {expected!r} in sys.argv\n"
                    "pathlib.Path('increment.called').touch()\n"
                )
                pack = scripts / "check-card-agent-cardpack.sh"
                expected_ids = [value["set_code"], value["cards"][0]["oracle_id"]]
                pack.write_text(
                    f"#!{sys.executable}\n"
                    "import pathlib, sys\n"
                    "assert pathlib.Path('increment.called').is_file()\n"
                    f"assert sys.argv[1:] == {expected_ids!r}\n"
                    "pathlib.Path('pack.called').touch()\n"
                    f"sys.exit({exit_code})\n"
                )
                increment.chmod(0o755)
                pack.chmod(0o755)
                with mock.patch.dict(os.environ, {
                    "VIZIER_CARD_AGENT_EXECUTOR": "1", "CARGO_TARGET_DIR": str(root / "target"),
                }), mock.patch.object(card_tools, "check_exact_rust_tests") as rust, \
                        mock.patch.object(card_tools, "check_assigned_cases"), \
                        mock.patch.object(card_tools, "changed_paths", return_value=[]), \
                        mock.patch.object(card_tools, "INCREMENT_GATE", increment):
                    if exit_code:
                        with self.assertRaises(subprocess.CalledProcessError) as failure:
                            card_tools.check_job(root, value, [])
                        self.assertEqual(failure.exception.returncode, exit_code)
                    else:
                        card_tools.check_job(root, value, [])
                    rust.assert_called_once_with(root, card_tools.declared_rust_tests(value), mock.ANY)
                self.assertTrue((root / "pack.called").is_file())

    def test_cohort_pending_cases_are_bounded_trusted_and_skip_published_cases(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            coverage = root / "compliance/coverage/sets"
            coverage.mkdir(parents=True)
            (coverage / "DRK.conf").write_text('set_cases=["set.DRK.published"]')
            (coverage / "FEM.conf").write_text('set_cases=[]')
            value = {"cohort_pending_set_cases": ["set.DRK.pending", "set.FEM.pending", "set.DRK.published"]}
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "0"}):
                with self.assertRaisesRegex(ValueError, "trusted executor"):
                    card_tools.pending_cohort_cases(root, value)
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}):
                self.assertEqual(card_tools.pending_cohort_cases(root, value), ["set.DRK.pending", "set.FEM.pending"])
                frozen_batch = [f"set.DRK.pending_{number}" for number in range(48)]
                self.assertEqual(
                    card_tools.pending_cohort_cases(root, {"cohort_pending_set_cases": frozen_batch}),
                    frozen_batch,
                )
                for invalid in (
                    [],
                    ["set.DRK.a"] * 2,
                    ["foundation.example"],
                    ["set../escape"],
                    [f"set.DRK.pending_{number}"
                     for number in range(card_tools.MAX_COHORT_PENDING_SET_CASES + 1)],
                ):
                    with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                        card_tools.pending_cohort_cases(root, {"cohort_pending_set_cases": invalid})
            self.assertEqual(card_tools.pending_cohort_cases(root, {}), [])

    def test_cross_set_context_reaches_parsed_and_foundation_checks_without_promoting_other_sets(self):
        for kind in ("parsed-consumer", "compiler-cluster", "typed-foundation"):
            value = implementation_job("compiler-cluster")
            value["evidence"]["foundation_cases"] = ["foundation.effects.example"]
            value["job_kind"] = kind
            value["cohort_pending_set_cases"] = [value["cards"][0]["case_id"], "set.FEM.other"]
            with self.subTest(kind=kind), mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}), \
                 mock.patch.object(card_tools, "case_is_indexed", return_value=False), \
                 mock.patch.object(card_tools, "checked") as checked, \
                 mock.patch.object(card_tools, "check_candidate_architecture"), \
                 mock.patch.object(card_tools, "check_assigned_cases"), \
                 mock.patch.object(card_tools, "changed_paths", return_value=[]), \
                 mock.patch.object(card_tools.canonical_sources, "prepared"), \
                 mock.patch.object(card_tools, "check_exact_rust_tests"):
                card_tools.check_job_locked(Path("/cohort"), value, [])
            commands = [call.args[0] for call in checked.call_args_list]
            corpus_checks = [cmd for cmd in commands if "--pending-set-case" in cmd]
            self.assertTrue(corpus_checks)
            self.assertTrue(all("set.FEM.other" in cmd for cmd in corpus_checks))
            promotions = [cmd for cmd in commands if "--promote" in cmd]
            self.assertTrue(promotions)
            for command in promotions:
                self.assertTrue(all("set.FEM.other" not in command[index + 1] for index, arg in enumerate(command) if arg == "--promote"))

    def test_cohort_rechecks_every_applied_card_promotion(self) -> None:
        first = implementation_job("compiler-cluster")
        first["job_kind"] = "parsed-consumer"
        first["job_id"] = "drk-parsed-first"
        second = json.loads(json.dumps(first))
        second["job_id"] = "drk-parsed-second"
        second["cards"] = [
            card("Second", "22222222-2222-4222-8222-222222222222")
        ]
        foundation_evidence = {
            first["cards"][0]["oracle_id"]: ["foundation.effects.first"],
            second["cards"][0]["oracle_id"]: ["foundation.effects.second"],
        }
        promotions = [
            *cohort_runner.job_promotions(first, foundation_evidence),
            *cohort_runner.job_promotions(second, foundation_evidence),
        ]
        combined = {**second, "cohort_promotions": promotions}

        self.assertEqual(
            card_tools.promotion_specs(combined),
            [
                (
                    first["cards"][0]["oracle_id"],
                    ["foundation.effects.first", first["cards"][0]["case_id"]],
                ),
                (
                    second["cards"][0]["oracle_id"],
                    ["foundation.effects.second", second["cards"][0]["case_id"]],
                ),
            ],
        )
        with (
            mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}),
            mock.patch.object(card_tools, "checked") as checked,
            mock.patch.object(card_tools, "check_exact_rust_tests"),
            mock.patch.object(card_tools, "check_assigned_cases"),
            mock.patch.object(card_tools, "changed_paths", return_value=[]),
        ):
            with mock.patch.object(card_tools, "exclusive_check_lock"):
                card_tools.check_job(Path("/cohort"), combined, [])
        command = checked.call_args_list[0].args[0]
        self.assertIn(
            f"{first['cards'][0]['oracle_id']}="
            f"foundation.effects.first,{first['cards'][0]['case_id']}",
            command,
        )
        self.assertEqual(checked.call_args_list[-1].args[0], (
            "scripts/check-card-agent-cardpack.sh", "DRK",
            first["cards"][0]["oracle_id"], second["cards"][0]["oracle_id"],
        ))
        self.assertIn(
            f"{second['cards'][0]['oracle_id']}="
            f"foundation.effects.second,{second['cards'][0]['case_id']}",
            command,
        )

    def test_candidate_architecture_defers_only_stale_generated_census(self) -> None:
        command = ("python3", "scripts/check-card-scale-architecture.py", "check")
        result = subprocess.CompletedProcess(
            command,
            1,
            stdout="card-scale architecture growth:\n",
            stderr=card_tools.STALE_MIDDLE_TIER_FAILURE + "\n",
        )
        with mock.patch.object(card_tools.subprocess, "run", return_value=result):
            card_tools.check_candidate_architecture(Path("/candidate"))

    def test_candidate_architecture_rejects_any_other_debt(self) -> None:
        command = ("python3", "scripts/check-card-scale-architecture.py", "check")
        result = subprocess.CompletedProcess(
            command,
            1,
            stdout="",
            stderr=(
                card_tools.STALE_MIDDLE_TIER_FAILURE
                + "\narchitecture debt: new single-consumer middle-tier variant Example\n"
            ),
        )
        with mock.patch.object(card_tools.subprocess, "run", return_value=result):
            with self.assertRaises(subprocess.CalledProcessError):
                card_tools.check_candidate_architecture(Path("/candidate"))

    def test_edit_batch_recommendation_reserves_one_foundation_and_avoids_conflicts(self) -> None:
        foundation = implementation_job("typed-foundation")
        foundation["job_id"] = "drk-foundation-one"
        foundation["claims"]["semantic"] = ["foundation.one"]
        foundation["claims"]["source_domains"] = ["rules.foundation"]
        foundation["path_grant"]["exact"] = ["foundation.rs"]
        first = implementation_job("compiler-cluster")
        first["job_id"] = "drk-compiler-first"
        first["claims"]["semantic"] = ["compiler.first"]
        first["claims"]["source_domains"] = ["compiler.first"]
        first["path_grant"]["exact"] = ["first.rs"]
        first["cards"] = [card("First")]
        second = json.loads(json.dumps(first))
        second["job_id"] = "drk-compiler-second"
        second["cards"] = [
            card("Second", "22222222-2222-4222-8222-222222222222")
        ]
        third = json.loads(json.dumps(first))
        third["job_id"] = "drk-compiler-third"
        third["claims"]["semantic"] = ["compiler.third"]
        third["claims"]["source_domains"] = ["compiler.third"]
        third["path_grant"]["exact"] = ["third.rs"]
        third["cards"] = [
            card("Third", "33333333-3333-4333-8333-333333333333")
        ]

        selected = coordinator.recommend_edit_jobs(
            [foundation, first, second, third], 3
        )
        selected_ids = {job["job_id"] for job in selected}
        self.assertIn(foundation["job_id"], selected_ids)
        self.assertIn(third["job_id"], selected_ids)
        self.assertEqual(
            len(selected_ids & {first["job_id"], second["job_id"]}), 1
        )

    def test_explicit_edit_batch_rejects_shared_claims(self) -> None:
        first = implementation_job("compiler-cluster")
        first["job_id"] = "drk-compiler-first"
        second = json.loads(json.dumps(first))
        second["job_id"] = "drk-compiler-second"
        with self.assertRaisesRegex(ValueError, "conflict on"):
            coordinator.ensure_jobs_do_not_conflict([first, second])

    def test_edit_batch_skips_drafts_already_admitted_to_the_queue(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            first = implementation_job("compiler-cluster")
            first["job_id"] = "drk-compiler-first"
            second = json.loads(json.dumps(first))
            second["job_id"] = "drk-compiler-second"
            second["cards"] = [
                card("Second", "22222222-2222-4222-8222-222222222222")
            ]
            second["capability_id"] = "continuous.second"
            second["claims"]["semantic"] = ["continuous.second"]
            second["claims"]["source_domains"] = ["rules.continuous.second"]
            second["path_grant"] = {
                "exact": ["compliance/cases/sets/DRK/second.mtg"],
                "required": ["compliance/cases/sets/DRK/second.mtg"],
                "max_changed_files": 1,
            }
            second["evidence"]["set_cases"] = ["set.DRK.second"]
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", first)
                connection.execute(
                    "UPDATE jobs SET status='needs_foundation' WHERE id=?",
                    (first["job_id"],),
                )
            connection.close()
            review = root / "review"
            jobs = review / "jobs"
            jobs.mkdir(parents=True)
            entries = []
            for index, job in enumerate((first, second), start=1):
                path = jobs / f"{job['job_id']}.json"
                path.write_text(coordinator.canonical_json(job), encoding="utf-8")
                entries.append(
                    {
                        "investigation_job_id": f"drk-investigate-{index}",
                        "job_id": job["job_id"],
                        "job_kind": job["job_kind"],
                        "route": job["route"],
                        "card_count": len(job["cards"]),
                        "path": f"jobs/{path.name}",
                        "sha256": coordinator.sha256(path),
                    }
                )
            manifest = review / "draft-batch.json"
            manifest.write_text(
                coordinator.canonical_json(
                    {
                        "contract": "card-edit-draft-batch-v1",
                        "schema_version": 1,
                        "set_code": "DRK",
                        "base_commit": "a" * 40,
                        "drafts": entries,
                        "rejected": [],
                    }
                ),
                encoding="utf-8",
            )

            output, _ = coordinator.plan_edit_batch(
                database, manifest, review / "edit-batch-02.json", 12, []
            )
            planned = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(
                [entry["job_id"] for entry in planned["drafts"]],
                [second["job_id"]],
            )
            coordinator.admit_batch(database, output)
            connection = sqlite3.connect(database)
            try:
                self.assertEqual(
                    connection.execute(
                        "SELECT status FROM jobs WHERE id=?", (second["job_id"],)
                    ).fetchone()[0],
                    "queued",
                )
            finally:
                connection.close()

    def test_backlog_numbers_batches_after_existing_checkpoints(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "frontload-batch-02.json").touch()
            (root / "frontload-batch-not-a-number.json").touch()
            self.assertEqual(backlog.next_batch_index(root), 3)

    def test_runner_materializes_completed_investigation_before_accepting_it(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            paths = runner.attempt_paths(Path(directory), "drk-investigate-01")
            paths["directory"].mkdir(parents=True)
            job = investigation_job()
            paths["job"].write_text(json.dumps(job), encoding="utf-8")
            paths["result"].write_text(json.dumps(investigation_result()), encoding="utf-8")
            with mock.patch.object(runner, "materialize_investigation") as materialize:
                result = runner.validate_result_handoff(paths, job, {})
            self.assertEqual(result["decision"], "completed")
            materialize.assert_called_once_with(paths)

    def test_runner_allows_one_bounded_result_correction(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            paths = runner.attempt_paths(Path(directory), "drk-investigate-01")
            paths["directory"].mkdir(parents=True)
            job = investigation_job()
            invalid = investigation_result()
            invalid["proposed_changed_paths"].append(
                invalid["proposed_changed_paths"][0]
            )
            paths["result"].write_text(json.dumps(invalid), encoding="utf-8")
            paths["thread"].write_text('{"thread_id":"thread"}', encoding="utf-8")

            def repair(*_args: object) -> None:
                paths["result"].write_text(
                    json.dumps(investigation_result()), encoding="utf-8"
                )

            with (
                mock.patch.object(runner, "correct_result", side_effect=repair) as correct,
                mock.patch.object(runner, "materialize_investigation") as materialize,
            ):
                result = runner.validate_result_handoff(paths, job, {})
            self.assertEqual(result["decision"], "completed")
            correct.assert_called_once()
            materialize.assert_called_once_with(paths)

    def test_runner_corrects_a_nonmaterializable_handoff(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            paths = runner.attempt_paths(Path(directory), "drk-investigate-01")
            paths["directory"].mkdir(parents=True)
            job = investigation_job()
            paths["result"].write_text(json.dumps(investigation_result()), encoding="utf-8")
            paths["thread"].write_text('{"thread_id":"thread"}', encoding="utf-8")
            with (
                mock.patch.object(runner, "correct_result") as correct,
                mock.patch.object(
                    runner,
                    "materialize_investigation",
                    side_effect=[ValueError("bad grant"), None],
                ) as materialize,
            ):
                result = runner.validate_result_handoff(paths, job, {})
            self.assertEqual(result["decision"], "completed")
            correct.assert_called_once()
            self.assertEqual(materialize.call_count, 2)

    def test_runner_records_byte_output_when_result_correction_times_out(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            paths = runner.attempt_paths(Path(directory), "drk-investigate-01")
            paths["directory"].mkdir(parents=True)
            paths["thread"].write_text('{"thread_id":"thread"}', encoding="utf-8")
            job = investigation_job()
            job.update({"model": "gpt-5.6-luna", "reasoning_effort": "max",
                        "runtime": {"backend": "codex"}})
            timeout = subprocess.TimeoutExpired(
                ("codex", "exec"), 180, output=b"partial correction output\n"
            )
            with mock.patch.object(runner, "require_sandbox"), mock.patch.object(runner.subprocess, "run", side_effect=timeout):
                with self.assertRaises(subprocess.TimeoutExpired):
                    runner.correct_result(paths, job, {}, "invalid handoff")
            self.assertEqual(
                paths["correction_log"].read_text(encoding="utf-8"),
                "partial correction output\n",
            )

    def test_implementation_result_correction_supplies_exact_job_contract(self) -> None:
        job = implementation_job("compiler-cluster")
        job["claims"]["semantic"] = []
        job["evidence"]["compiler_tests"] = []
        job["evidence"]["roundtrip_tests"] = []
        prompt = runner.result_correction_prompt(job, "invalid keys")

        self.assertIn("Your card implementation turn is complete", prompt)
        self.assertIn('case_ids = ["set.DRK.example"]', prompt)
        self.assertIn("test_filters = []", prompt)
        self.assertIn("changed_semantics = []", prompt)
        self.assertIn("Always include remaining_clauses", prompt)
        for key in contract.IMPLEMENTATION_RESULT_KEYS:
            self.assertIn(f'"{key}"', prompt)

    def test_investigation_result_correction_retains_investigation_rules(self) -> None:
        prompt = runner.result_correction_prompt(
            investigation_job(), "invalid proposed path"
        )

        self.assertIn("Your read-only investigation is complete", prompt)
        self.assertIn("Route A proposed_changed_paths", prompt)
        self.assertNotIn("Your card implementation turn is complete", prompt)

    def test_executor_provenance_pins_the_trusted_workflow_checkout(self) -> None:
        root = SCRIPTS.parent
        head = subprocess.run(
            ("git", "rev-parse", "HEAD"),
            cwd=root,
            check=True,
            text=True,
            stdout=subprocess.PIPE,
        ).stdout.strip()
        captured = provenance.capture_commit(root, "compiler-cluster", head)
        provenance.validate(captured, root, "compiler-cluster")
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(("git", "clone", "-q", "--bare", "--shared", str(root), directory), check=True)
            successor = subprocess.check_output(
                ("git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "commit-tree", f"{head}^{{tree}}", "-p", head, "-m", "Advance the workflow"),
                cwd=directory, text=True,
            ).strip()
            subprocess.run(("git", "update-ref", "HEAD", successor), cwd=directory, check=True)
            provenance.validate(captured, Path(directory), "compiler-cluster")
        changed = {**captured, "helper_sha256": "0" * 64}
        with self.assertRaisesRegex(ValueError, "differs"):
            provenance.validate(changed, root, "compiler-cluster")

    def test_candidate_history_is_created_only_by_the_trusted_runner(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(("git", "init", "-q"), cwd=root, check=True)
            subprocess.run(("git", "config", "user.name", "Test"), cwd=root, check=True)
            subprocess.run(
                ("git", "config", "user.email", "test@example.invalid"),
                cwd=root,
                check=True,
            )
            path = root / "card.txt"
            path.write_text("base\n", encoding="utf-8")
            subprocess.run(("git", "add", "card.txt"), cwd=root, check=True)
            subprocess.run(("git", "commit", "-qm", "base"), cwd=root, check=True)
            base = subprocess.run(
                ("git", "rev-parse", "HEAD"),
                cwd=root,
                check=True,
                text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()
            path.write_text("agent edit\n", encoding="utf-8")
            subprocess.run(("git", "commit", "-qam", "agent commit"), cwd=root, check=True)
            agent_commit = subprocess.run(
                ("git", "rev-parse", "HEAD"),
                cwd=root,
                check=True,
                text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()

            with self.assertRaisesRegex(ValueError, "changed Git history"):
                runner.commit_candidate(
                    {"worktree": root, "bundle": root / "candidate.bundle"},
                    {
                        "job_id": "job-1",
                        "base_commit": base,
                        "claims": [],
                        "executor_provenance": {},
                    },
                    {"commit_message": "trusted candidate"},
                )
            path.write_text("second agent edit\n", encoding="utf-8")
            subprocess.run(
                ("git", "commit", "-qam", "second agent commit"),
                cwd=root,
                check=True,
            )
            second_agent_commit = subprocess.run(
                ("git", "rev-parse", "HEAD"),
                cwd=root,
                check=True,
                text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()
            verifier.require_candidate_topology(root, agent_commit, base)
            with self.assertRaisesRegex(ValueError, "directly above"):
                verifier.require_candidate_topology(root, second_agent_commit, base)

    def test_candidate_receipt_names_both_sides_of_a_move(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "worktree"
            root.mkdir()
            for command in (
                ("git", "init", "-q"),
                ("git", "config", "user.name", "Test"),
                ("git", "config", "user.email", "test@example.invalid"),
            ):
                subprocess.run(command, cwd=root, check=True)
            source = root / "compiler" / "subtypes.txt"
            source.parent.mkdir()
            source.write_text("".join(f"Subtype{n}\n" for n in range(40)), encoding="utf-8")
            subprocess.run(("git", "add", "--all"), cwd=root, check=True)
            subprocess.run(("git", "commit", "-qm", "base"), cwd=root, check=True)
            base = subprocess.run(
                ("git", "rev-parse", "HEAD"), cwd=root, check=True, text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()
            (root / "content").mkdir()
            source.rename(root / "content" / "subtypes.txt")

            candidate = runner.commit_candidate(
                {"worktree": root, "bundle": Path(directory) / "candidate.bundle"},
                {"job_id": "job-1", "base_commit": base, "claims": [],
                 "executor_provenance": {}},
                {"commit_message": "move subtypes"},
            )

            self.assertEqual(
                candidate["changed_paths"],
                ["compiler/subtypes.txt", "content/subtypes.txt"],
            )
            listed = subprocess.run(
                ("git", "diff", "--no-renames", "--name-only", base, candidate["commit"]),
                cwd=root, check=True, text=True, stdout=subprocess.PIPE,
            ).stdout.splitlines()
            self.assertEqual(candidate["changed_paths"], listed)

    def test_a_cardless_discovery_fix_promotes_nothing(self) -> None:
        """Batch 67786960 (2026-10-06): publication preparation refused cohort_promotions: [] for the card-less
        discovery fix discovery-fix-83cdf6dd3446-ac0ef8066, which the epoch build gives an empty list."""
        discovery = {"job_id": "discovery-fix-x", "set_code": contract.DISCOVERY_SET, "cards": [],
                     "cohort_promotions": []}
        self.assertEqual(card_tools.promotion_specs(discovery), [])
        # A card job, or a discovery job that names cards, still needs one or more entries.
        for job in ({**discovery, "set_code": "TST"},
                    {**discovery, "cards": [{"oracle_id": "11111111-1111-4111-8111-111111111111"}]}):
            with self.subTest(job=job), self.assertRaisesRegex(ValueError, "from one through"):
                card_tools.promotion_specs(job)

    def test_empty_execution_and_validation_queues_return_no_claim(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            connection.close()
            self.assertIsNone(coordinator.claim_job(database, "worker-1", None, 300))
            self.assertIsNone(coordinator.claim_validation(database, "validator-1", 300))

    def test_abandon_restores_only_granted_attempt_edits(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(("git", "init", "-q"), cwd=root, check=True)
            subprocess.run(("git", "config", "user.name", "Test"), cwd=root, check=True)
            subprocess.run(
                ("git", "config", "user.email", "test@example.invalid"), cwd=root, check=True
            )
            tracked = root / "tracked.rs"
            tracked.write_text("before\n", encoding="utf-8")
            subprocess.run(("git", "add", "tracked.rs"), cwd=root, check=True)
            subprocess.run(("git", "commit", "-qm", "base"), cwd=root, check=True)
            base = subprocess.run(
                ("git", "rev-parse", "HEAD"),
                cwd=root,
                check=True,
                text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()
            tracked.write_text("after\n", encoding="utf-8")
            created = root / "created.check"
            created.write_text("legal;\n", encoding="utf-8")
            subprocess.run(("git", "add", "tracked.rs", "created.check"), cwd=root, check=True)
            job = {
                **implementation_job("compiler-cluster"),
                "base_commit": base,
                "allowed_paths": ["tracked.rs", "created.check"],
            }
            with self.assertRaisesRegex(ValueError, "left worktree changes"):
                runner.normalize_terminal_index(root, job)
            index = root / ".git/index"
            original_index = index.read_bytes()
            # The sandbox permits worktree edits, but not shared Git metadata.
            (root / ".git/index.lock").write_text("external owner\n")
            card_tools.abandon_job(root, job, [])
            self.assertEqual(tracked.read_text(encoding="utf-8"), "before\n")
            self.assertFalse(created.exists())
            self.assertEqual(index.read_bytes(), original_index)
            self.assertEqual((root / ".git/index.lock").read_text(), "external owner\n")
            self.assertTrue(runner.git(root, *("status", "--short")))
            (root / ".git/index.lock").unlink()
            with self.assertRaisesRegex(ValueError, "exceeds the exact grant"):
                runner.normalize_terminal_index(root, {**job, "allowed_paths": []})
            runner.normalize_terminal_index(root, job)
            self.assertEqual(runner.git(root, *("status", "--short")), "")

    def test_green_base_report_requires_production_gate_provenance(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "green.json"
            value = {
                "contract": "card-edit-green-base-report-v1",
                "schema_version": 1,
                "status": "passed",
                "base_commit": "a" * 40,
                "base_tree": "b" * 40,
                "log_sha256": "c" * 64,
                "verify_sha256": "d" * 64,
            }
            report.write_text(json.dumps(value), encoding="utf-8")
            self.assertTrue(coordinator.validate_green_report(report, "a" * 40))
            value.pop("verify_sha256")
            report.write_text(json.dumps(value), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "does not prove"):
                coordinator.validate_green_report(report, "a" * 40)

    def test_base_proof_materializes_every_pinned_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source_snapshots = root / "source" / "research" / "snapshots"
            source_snapshots.mkdir(parents=True)
            for name in snapshots.SNAPSHOTS:
                (source_snapshots / name).write_bytes(name.encode())
            worktree = root / "worktree"
            worktree.mkdir()
            original_root = base_proof.ROOT
            base_proof.ROOT = root / "source"
            try:
                base_proof.link_snapshots(worktree)
            finally:
                base_proof.ROOT = original_root
            for name in snapshots.SNAPSHOTS:
                materialized = worktree / "research" / "snapshots" / name
                self.assertFalse(materialized.is_symlink())
                self.assertEqual(
                    materialized.read_bytes(), (source_snapshots / name).read_bytes()
                )
                self.assertEqual(materialized.stat().st_mode & 0o222, 0)

    def test_investigations_reuse_one_clean_base_checkout(self) -> None:
        # This fixture checks Git checkout semantics independently of the host's
        # optional CoW worktree shim, which copies ignored build artifacts.
        original_path = os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", original_path)
        os.environ["PATH"] = "/usr/bin:/bin"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            source.mkdir()
            subprocess.run(("git", "init", "-q"), cwd=source, check=True)
            subprocess.run(("git", "config", "user.name", "Test"), cwd=source, check=True)
            subprocess.run(
                ("git", "config", "user.email", "test@example.invalid"),
                cwd=source,
                check=True,
            )
            (source / "tracked.txt").write_text("base\n", encoding="utf-8")
            (source / ".gitignore").write_text("/research/snapshots/*\n/target/\n", encoding="utf-8")
            subprocess.run(("git", "add", "tracked.txt", ".gitignore"), cwd=source, check=True)
            subprocess.run(("git", "commit", "-qm", "base"), cwd=source, check=True)
            base = subprocess.run(
                ("git", "rev-parse", "HEAD"),
                cwd=source,
                check=True,
                text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()
            source_snapshots = source / "research" / "snapshots"
            source_snapshots.mkdir(parents=True)
            for name in snapshots.SNAPSHOTS:
                (source_snapshots / name).write_bytes(name.encode())
            original_root = runner.ROOT
            runner.ROOT = source
            worktree = root / "cache" / base / "worktree"
            try:
                first = runner.prepare_readonly_base(root / "cache", base)
                second = runner.prepare_readonly_base(root / "cache", base)
                self.assertEqual(first, worktree)
                self.assertEqual(second, worktree)
                materialized = worktree / "research/snapshots/default-cards.jsonl.gz"
                self.assertFalse(materialized.is_symlink())
                self.assertEqual(
                    materialized.read_bytes(),
                    (source_snapshots / "default-cards.jsonl.gz").read_bytes(),
                )
            finally:
                if worktree.exists():
                    subprocess.run(
                        ("git", "worktree", "remove", "--force", str(worktree)),
                        cwd=source,
                        check=True,
                    )
                runner.ROOT = original_root

    def test_runner_reuses_a_set_specific_source_index(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            snapshots = root / "research/snapshots"
            snapshots.mkdir(parents=True)
            source = snapshots / "default-cards.jsonl.gz"
            rows = [
                {
                    "set": "drk",
                    "lang": "en",
                    "oracle_id": "one",
                    "collector_number": "1a",
                    "name": "One",
                },
                {
                    "set": "drk",
                    "lang": "en",
                    "oracle_id": "one",
                    "collector_number": "1b",
                    "name": "One",
                },
                {
                    "set": "lea",
                    "lang": "en",
                    "oracle_id": "two",
                    "collector_number": "2",
                    "name": "Two",
                },
            ]
            with gzip.open(source, "wt", encoding="utf-8") as stream:
                for row in rows:
                    stream.write(json.dumps(row) + "\n")
            original_root = runner.ROOT
            runner.ROOT = root
            try:
                first = runner.load_set_sources("DRK", root / "cache")
                second = runner.load_set_sources("DRK", root / "cache")
            finally:
                runner.ROOT = original_root
            self.assertEqual(first, {"one": {"1a": rows[0], "1b": rows[1]}})
            self.assertEqual(second, first)
            self.assertEqual(len(list((root / "cache/source-index").glob("*.json"))), 1)

    def test_runner_verifies_the_assigned_printing_for_shared_oracle_identity(self) -> None:
        expected = {
            "set": "FEM",
            "collector_number": "80c",
            "mana_cost": "{1}{G}{G}",
            "type_line": "Creature — Fungus",
            "oracle_text": "At the beginning of your upkeep, put a spore counter on Thorn Thallid.",
            "power": "2",
            "toughness": "2",
            "keywords": [],
        }
        published = {**expected, "collector_number": "80a", "oracle_id": "thorn"}
        pinned = {**expected, "oracle_id": "thorn"}
        job = {
            "set_code": "FEM",
            "cards": [
                {
                    "name": "Thorn Thallid",
                    "oracle_id": "thorn",
                    "source": expected,
                }
            ],
        }
        with (
            mock.patch.object(runner, "git", return_value=json.dumps(published)),
            mock.patch.object(
                runner,
                "load_set_sources",
                return_value={"thorn": {"80c": pinned}},
            ),
        ):
            runner.verify_card_sources(job, "base", Path("cache"))

    def test_runner_detects_drift_in_the_assigned_published_printing(self) -> None:
        expected = {
            "set": "FEM",
            "collector_number": "80c",
            "mana_cost": "{1}{G}{G}",
            "type_line": "Creature — Fungus",
            "oracle_text": "Expected text",
            "power": "2",
            "toughness": "2",
            "keywords": [],
        }
        published = {**expected, "oracle_text": "Changed text", "oracle_id": "thorn"}
        pinned = {**expected, "oracle_id": "thorn"}
        job = {
            "set_code": "FEM",
            "cards": [
                {
                    "name": "Thorn Thallid",
                    "oracle_id": "thorn",
                    "source": expected,
                }
            ],
        }
        with (
            mock.patch.object(runner, "git", return_value=json.dumps(published)),
            mock.patch.object(
                runner,
                "load_set_sources",
                return_value={"thorn": {"80c": pinned}},
            ),
        ):
            with self.assertRaisesRegex(ValueError, "pinned source changed.*oracle_text"):
                runner.verify_card_sources(job, "base", Path("cache"))

    def test_a_double_faced_printing_is_compared_as_the_planner_pinned_it(self) -> None:
        """corpus-fnd-ab03d6f8 (2026-09-26): the planner pins a transform card's face costs and text, the
        printing's own fields are empty, and every uncompiled double-faced exemplar was refused."""
        faces = [
            {"name": "Chosen of Markov", "mana_cost": "{2}{B}", "oracle_text": "{T}, Tap an untapped Vampire you control: Transform this creature."},
            {"name": "Markov's Servant", "mana_cost": "", "oracle_text": ""},
        ]
        printing = {
            "oracle_id": "chosen", "name": "Chosen of Markov // Markov's Servant", "collector_number": "55",
            "set": "dka", "type_line": "Creature \u2014 Human // Creature \u2014 Vampire",
            "power": None, "toughness": None, "keywords": ["Transform"], "card_faces": faces,
        }
        expected = {key: coordinator.printed(printing, key) for key in contract.SOURCE_KEYS}
        expected.update(set="DKA", oracle_text=coordinator.printed(printing, "oracle_text") or "")
        self.assertEqual(expected["mana_cost"], "{2}{B}")
        job = {"set_code": "DKA", "cards": [{"name": printing["name"], "oracle_id": "chosen", "source": expected}]}
        with (
            mock.patch.object(runner, "git", return_value=""),
            mock.patch.object(runner, "load_set_sources", return_value={"chosen": {"55": printing}}),
        ):
            runner.verify_card_sources(job, "base", Path("cache"))
            # A changed face is still a changed source.
            faces[0]["mana_cost"] = "{1}{B}"
            with self.assertRaisesRegex(ValueError, "pinned source changed.*mana_cost"):
                runner.verify_card_sources(job, "base", Path("cache"))

    def test_cleanup_prunes_terminal_worktree_and_retains_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            state_dir = Path(directory)
            job = state_dir / "attempts/attempt/jobs/job"
            worktree = job / "worktree"
            worktree.mkdir(parents=True)
            (job / "agent.log").write_text("diagnostic\n", encoding="utf-8")
            (job / "candidate.bundle").write_bytes(b"bundle")
            (job / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "candidate"}),
                encoding="utf-8",
            )
            with mock.patch.object(cleanup, "remove_worktree") as remove:
                removed = cleanup.prune_attempt_worktrees(
                    state_dir,
                    stale_seconds=4 * 60 * 60,
                    process_commands="",
                )
            remove.assert_called_once_with(worktree.resolve())
            self.assertEqual(removed, [str(worktree.resolve())])
            self.assertEqual(
                (job / "agent.log").read_text(encoding="utf-8"), "diagnostic\n"
            )
            self.assertEqual((job / "candidate.bundle").read_bytes(), b"bundle")
            state = json.loads((job / "state.json").read_text(encoding="utf-8"))
            self.assertFalse(state["worktree_retained"])
            self.assertIn("worktree_pruned_at", state)

    def test_cleanup_preserves_active_and_explicitly_retained_worktrees(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            state_dir = Path(directory)
            active = state_dir / "attempts/active/jobs/job/worktree"
            retained = state_dir / "attempts/retained/jobs/job/worktree"
            active.mkdir(parents=True)
            retained.mkdir(parents=True)
            (active.parent / "state.json").write_text(
                json.dumps({"stage": "editing"}), encoding="utf-8"
            )
            (retained.parent / "state.json").write_text(
                json.dumps({"stage": "candidate", "worktree_retained": True}),
                encoding="utf-8",
            )
            with mock.patch.object(cleanup, "remove_worktree") as remove:
                removed = cleanup.prune_attempt_worktrees(
                    state_dir,
                    stale_seconds=1,
                    now=time.time() + 60,
                    process_commands=str(active.resolve()),
                )
            self.assertEqual(removed, [])
            remove.assert_not_called()

    def test_cleanup_prunes_stale_interrupted_attempt(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            state_dir = Path(directory)
            job = state_dir / "attempts/interrupted/jobs/job"
            worktree = job / "worktree"
            worktree.mkdir(parents=True)
            state = job / "state.json"
            state.write_text(json.dumps({"stage": "editing"}), encoding="utf-8")
            with mock.patch.object(cleanup, "remove_worktree") as remove:
                removed = cleanup.prune_attempt_worktrees(
                    state_dir,
                    stale_seconds=60,
                    now=state.stat().st_mtime + 61,
                    process_commands="",
                )
            self.assertEqual(removed, [str(worktree.resolve())])
            remove.assert_called_once_with(worktree.resolve())

    def test_fresh_audit_uses_published_grammar_inputs_on_the_detached_base(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            snapshots = root / "research/snapshots"
            snapshots.mkdir(parents=True)
            source = snapshots / "oracle-grammar-source.jsonl.gz"
            faces = snapshots / "oracle-faces.jsonl.gz"
            for path in (source, faces):
                path.touch()
            output = root / "evidence/audit.json"
            with (
                mock.patch.object(coordinator, "ROOT", root),
                mock.patch.object(coordinator, "git") as git,
                mock.patch.object(coordinator.subprocess, "run") as run,
                mock.patch.dict(os.environ, {"VIZIER_ORACLE_GRAMMAR_SOURCE": "",
                                             "VIZIER_ORACLE_FACES": ""}),
            ):
                coordinator.generate_fresh_audit("DRK", "base-commit", output)
            add, remove = git.call_args_list
            self.assertEqual(add.args[-1], "base-commit")
            worktree = Path(add.args[-2])
            self.assertEqual(remove.args[-1], str(worktree))
            inventory, refresh = run.call_args_list
            self.assertEqual(inventory.args[0][2:5], ("--set-code", "DRK", "source-inventory"))
            self.assertEqual(inventory.kwargs["cwd"], worktree)
            self.assertEqual(refresh.kwargs["cwd"], worktree)
            self.assertEqual(refresh.args[0][1:5],
                             ("scripts/card_set_refresh.py", "--published-faces", str(faces), str(source)))
            self.assertEqual(refresh.args[0][-1], str(output))

    def test_parsed_jobs_skip_verified_set_identities(self) -> None:
        first = card("Already Verified", "11111111-1111-4111-8111-111111111111")
        second = card("New Card", "22222222-2222-4222-8222-222222222222")
        audited = {
            value["oracle_id"]: {
                "oracle_id": value["oracle_id"],
                "name": value["name"],
                "status": "parsed",
                "blockers": [],
            }
            for value in (first, second)
        }
        sources = {
            value["oracle_id"]: value["source"] | {
                "name": value["name"],
                "oracle_id": value["oracle_id"],
            }
            for value in (first, second)
        }

        jobs = coordinator.parsed_jobs(
            "DRK", "a" * 40, audited, sources, {first["oracle_id"]}
        )

        self.assertEqual(len(jobs), 1)
        self.assertEqual(jobs[0]["cards"][0]["name"], "New Card")

    def test_implementation_context_is_bounded_and_selects_owned_examples(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            owner = root / "crates/vizier-rules/src/example.rs"
            owner.parent.mkdir(parents=True)
            owner.write_text("fn example_destroy_target() {}\n", encoding="utf-8")
            foundation = root / "compliance/cases/foundation/05-effects/example.mtg"
            foundation.parent.mkdir(parents=True)
            foundation.write_text(
                'compliance = 3;\nid = "foundation.effects.example";\n',
                encoding="utf-8",
            )
            similar = root / "compliance/cases/sets/2ED/similar.mtg"
            similar.parent.mkdir(parents=True)
            similar.write_text("continuous example\n", encoding="utf-8")
            similar.with_suffix(".check").write_text("legal;\n", encoding="utf-8")
            rules_text = root / "crates/vizier-content-magic-compiler/src/rules_text_tests.rs"
            rules_text.parent.mkdir(parents=True, exist_ok=True)
            rules_text.write_text("let rendered_again = render();\n", encoding="utf-8")
            artifact = root / "crates/vizier-content-magic-compiler/src/artifact_tests.rs"
            artifact.write_text(
                "fn artifact_round_trip_is_byte_deterministic_without_source_parsing() {}\n",
                encoding="utf-8",
            )
            rendered = context.build_implementation_context(root, implementation_job())
            self.assertLessEqual(len(rendered.encode("utf-8")), 40 * 1024)
            self.assertIn("example.rs", rendered)
            self.assertIn("foundation.effects.example", rendered)
            self.assertIn("similar.mtg", rendered)
            self.assertIn("Use `foundation-cases ORACLE_ID CASE_ID...` to select existing per-card proof", rendered)
            self.assertIn("`check` regenerates evidence hashes", rendered)
            self.assertIn("let rendered_again", rendered)
            self.assertIn("artifact_round_trip_is_byte_deterministic", rendered)

    def test_implementation_context_always_includes_case_grammar_examples(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            simple = root / "compliance/cases/sets/DRK/simple.mtg"
            simple.parent.mkdir(parents=True)
            simple.write_text(
                'compliance = 3;\nid = "set.DRK.simple";\n',
                encoding="utf-8",
            )
            simple.with_suffix(".check").write_text(
                'contains card "Simple";\n', encoding="utf-8"
            )
            job = implementation_job()
            job["set_code"] = "DRK"
            job["capability_id"] = "drk.parsed.vanilla"
            job["cluster"] = {"semantic_fragments": []}
            job["cards"][0]["source"]["oracle_text"] = ""

            rendered = context.build_implementation_context(root, job)

            self.assertIn("simple.mtg", rendered)
            self.assertIn('id = "set.DRK.simple";', rendered)
            self.assertIn("simple.check", rendered)
            self.assertIn('contains card "Simple";', rendered)

    def test_mana_cards_receive_payment_evidence_and_exact_case_ids(self) -> None:
        job = implementation_job("compiler-cluster")
        job["cards"] = [card("Coal Golem")]
        job["cards"][0]["source"]["oracle_text"] = "{3}, Sacrifice this creature: Add {R}{R}{R}."
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            cases = root / "compliance/cases/sets/2ED"
            cases.mkdir(parents=True)
            (cases / "sacrifice.mtg").write_text('creature sacrifices itself; sacrifice sacrifice; A activate $source;')
            (cases / "mana-payment.mtg").write_text('tags = ["mana"]; actions { A cast @spell; }')
            (cases / "mana-payment.check").write_text('legal;\n$spell.zone = battlefield;\n')
            rendered = context.build_implementation_context(root, job)
            self.assertIn("mana-payment.mtg", rendered)
            self.assertIn('id = "set.DRK.coal-golem";', rendered)
            self.assertIn("Prove generated mana by spending it", rendered)

    def test_regeneration_context_uses_observable_existing_facts(self) -> None:
        job = implementation_job()
        job["cards"][0]["source"]["oracle_text"] = "{B}: Regenerate this creature."
        with tempfile.TemporaryDirectory() as directory:
            rendered = context.build_implementation_context(Path(directory), job)
        self.assertIn("foundation.effects.regeneration_replaces_destruction", rendered)
        self.assertIn("cast a typed destruction spell", rendered)
        self.assertIn("`battlefield`, `A.hand`, or `A.graveyard`", rendered)
        self.assertIn("separate card_types and subtypes", rendered)
        self.assertNotIn("Do not hand-edit card support", rendered)

    def test_model_builds_ignore_inherited_shared_validator_target(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            for executor in ("0", None):
                environment = {"CARGO_TARGET_DIR": "/shared/validator-cache"}
                if executor is not None:
                    environment["VIZIER_CARD_AGENT_EXECUTOR"] = executor
                result = resources.check_environment(root, environment)
                self.assertEqual(result["CARGO_TARGET_DIR"], str(root / "target"))
            trusted = resources.check_environment(root, {
                "VIZIER_CARD_AGENT_EXECUTOR": "1", "CARGO_TARGET_DIR": "/shared/validator-cache",
            })
            self.assertEqual(trusted["CARGO_TARGET_DIR"], "/shared/validator-cache")

    def test_model_target_cannot_follow_symlink_to_shared_cache(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "target").symlink_to(root / "other-cache", target_is_directory=True)
            with self.assertRaisesRegex(resources.OperationalFailure, "symlink"):
                resources.check_environment(root, {})

    def test_foundation_context_retains_roundtrip_help_with_many_large_owners(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            job = implementation_job()
            owners = []
            for index in range(20):
                relative = f"crates/vizier-content-magic/src/owner_{index:02d}.rs"
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(
                    (
                        "example semantic owner line with enough detail to exercise the "
                        "global context byte budget deterministically\n"
                    )
                    * 500,
                    encoding="utf-8",
                )
                owners.append(relative)
            job["path_grant"]["exact"] = owners
            rules_text = root / "crates/vizier-content-magic-compiler/src/rules_text_tests.rs"
            rules_text.parent.mkdir(parents=True)
            rules_text.write_text("let rendered_again = render();\n", encoding="utf-8")
            artifact = root / "crates/vizier-content-magic-compiler/src/artifact_tests.rs"
            artifact.write_text(
                "fn artifact_round_trip_is_byte_deterministic_without_source_parsing() {}\n",
                encoding="utf-8",
            )
            rendered = context.build_implementation_context(root, job)
            self.assertLessEqual(len(rendered.encode("utf-8")), 40 * 1024)
            self.assertIn("additional granted Rust owners omitted", rendered)
            self.assertIn("Read-only roundtrip API examples", rendered)
            self.assertIn("let rendered_again", rendered)

    def test_validator_materializes_every_pinned_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source_snapshots = root / "source" / "research" / "snapshots"
            source_snapshots.mkdir(parents=True)
            for name in snapshots.SNAPSHOTS:
                (source_snapshots / name).write_bytes(name.encode())
            worktree = root / "slot" / "worktree"
            worktree.mkdir(parents=True)
            original_root = verifier.ROOT
            verifier.ROOT = root / "source"
            try:
                verifier.link_snapshots(worktree)
                verifier.link_snapshots(worktree)
            finally:
                verifier.ROOT = original_root
            for name in snapshots.SNAPSHOTS:
                link = worktree / "research" / "snapshots" / name
                self.assertFalse(link.is_symlink())
                self.assertEqual(
                    link.read_bytes(), (source_snapshots / name).read_bytes()
                )
                self.assertEqual(link.stat().st_mode & 0o222, 0)

    def test_foundation_validator_runs_only_declared_real_performance_workloads(self) -> None:
        commands = verifier.performance_commands(
            Path("/slot/worktree"), Path("/slot"), ["l200", "o2"]
        )
        self.assertEqual(commands[0][0:4], ("cargo", "build", "--locked", "--release"))
        self.assertEqual([command[-3] for command in commands[1:]], ["l200", "o2"])
        for command in commands[1:]:
            self.assertEqual(command[1], str(verifier.ROOT / "scripts/runtime_performance.py"))
            self.assertEqual(command[2:4], ("--source-root", "/slot/worktree"))
        self.assertEqual(verifier.performance_commands(Path("/w"), Path("/s"), []), [])

    def test_investigation_dossier_is_bounded_and_carries_oracle_handoff(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            owner = root / "crates/vizier-content-magic-compiler/src/compiler_activated.rs"
            owner.parent.mkdir(parents=True)
            owner.write_text(
                "fn parse_activated() { /* DestroyObject and TargetSpec */ }\n",
                encoding="utf-8",
            )
            job = investigation_job()
            job["cluster"] = {
                "rank": 1,
                "semantic_fragments": ["ability:activated", "action:destroy"],
                "ability_clauses": ["destroy target artifact"],
                "likely_primitives": ["ActionKind::DestroyObject", "TargetSpec"],
            }
            rendered = dossier.build_dossier(root, job)
            self.assertLessEqual(len(rendered.encode("utf-8")), 64 * 1024)
            self.assertIn("compiler_activated.rs", rendered)
            self.assertIn("rules_text_decoder", rendered)
            self.assertIn("set.DRK.example", rendered)
            self.assertIn("vizier-content-magic-compiler::compiler_activated_tests::", rendered)

    def test_dossier_prioritizes_composed_activation_owner(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            compiler = root / "crates/vizier-content-magic-compiler/src"
            compiler.mkdir(parents=True)
            for name in (
                "compiler_activated.rs",
                "compiler_activated_cost.rs",
                "compiler_activated_tests.rs",
                "compiler_destruction.rs",
                "rules_text_tests.rs",
            ):
                (compiler / name).write_text("destroy activated target\n", encoding="utf-8")
            job = investigation_job()
            job["cluster"] = {
                "rank": 1,
                "semantic_fragments": ["ability:activated", "action:destroy"],
                "ability_clauses": ["destroy target artifact"],
                "likely_primitives": ["ActionKind::DestroyObject", "TargetSpec"],
            }
            rendered = dossier.build_dossier(root, job)
            owners = rendered.split("# Candidate compiler owners\n", 1)[1].split("\n\n", 1)[0]
            self.assertLess(owners.index("compiler_activated.rs"), owners.index("compiler_destruction.rs"))

    def test_dossier_omits_unreachable_ranked_rust_owner(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates/example/src"
            source.mkdir(parents=True)
            (source / "lib.rs").write_text("mod active;\n", encoding="utf-8")
            (source / "active.rs").write_text("forestwalk keyword\n", encoding="utf-8")
            (source / "dead.rs").write_text("forestwalk keyword\n", encoding="utf-8")
            selected = dossier.ranked_files(
                root / "crates", root, ["forestwalk"], dossier.active_rust_files(root / "crates")
            )
            self.assertIn(Path("crates/example/src/active.rs"), selected)
            self.assertNotIn(Path("crates/example/src/dead.rs"), selected)

    def test_a_file_pulled_in_with_include_is_part_of_its_crate(self) -> None:
        """compiler_static_tail.rs and the tests it includes were called inactive and refused (2026-09-21)."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates/example/src"
            (source / "deep").mkdir(parents=True)
            (source / "lib.rs").write_text('mod active;\n', encoding="utf-8")
            (source / "active.rs").write_text('include!("tail.rs");\n', encoding="utf-8")
            # An include can name a nested path, and what it pulls in may include or declare more in turn.
            (source / "tail.rs").write_text('include!("deep/more.rs");\n#[cfg(test)]\n'
                                            '#[path = "cases.rs"]\nmod tests;\n', encoding="utf-8")
            (source / "deep/more.rs").write_text("// included\n", encoding="utf-8")
            (source / "cases.rs").write_text("// test module\n", encoding="utf-8")
            (source / "dead.rs").write_text("// nobody names this\n", encoding="utf-8")
            active = dossier.active_rust_files(root / "crates")
            for name in ("lib.rs", "active.rs", "tail.rs", "deep/more.rs", "cases.rs"):
                self.assertIn(source / name, active, name)
            self.assertNotIn(source / "dead.rs", active)

    def test_dossier_distinguishes_source_sacrifice_from_selected_cost(self) -> None:
        job = investigation_job()
        job["cluster"] = {
            "rank": 1,
            "semantic_fragments": ["ability:activated", "action:destroy", "action:sacrifice"],
            "ability_clauses": ["sacrifice this creature: destroy target artifact"],
            "likely_primitives": ["ActionKind::DestroyObject"],
        }
        rendered = dossier.build_dossier(SCRIPTS.parent, job)
        self.assertIn("already lowers the Oracle Grammar cost", rendered)
        self.assertIn("ActivationSourceDisposition::Sacrifice", rendered)
        self.assertNotIn("activation.sacrifices_source=true", rendered)
        self.assertNotIn("existing typed representation makes this Route A", rendered)
        self.assertIn("before classifying", rendered)

    def test_dossier_does_not_invent_source_cost_facts_without_matching_owner(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            terms = ["activated", "destroy", "sacrifice"]
            self.assertEqual(dossier.representation_facts(root, terms), [])
            owner = (
                root / "crates/vizier-content-magic-compiler/src/oracle_node/activation.rs"
            )
            owner.parent.mkdir(parents=True)
            owner.write_text("struct OldCost { sacrifices_source: bool }\n", encoding="utf-8")
            self.assertEqual(dossier.representation_facts(root, terms), [])

    def test_dossier_points_color_keyword_grants_at_existing_composition(self) -> None:
        rendered = "\n".join(
            dossier.representation_facts(
                SCRIPTS.parent, ["green", "creatures", "forestwalk"]
            )
        )
        self.assertIn("StaticPowerToughness", rendered)
        self.assertIn("zero/zero contribution", rendered)
        self.assertIn("compiler_static_grant_tests.rs", rendered)

    def test_route_b_dossier_uses_typed_foundation_result_skeleton(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            rendered = dossier.build_dossier(Path(directory), investigation_job())
            completed = rendered.split("Route B completed proposal:\n", 1)[1].split(
                "\n\nRoute C completed proposal:", 1
            )[0]
            self.assertEqual(json.loads(completed)["implementation_kind"], "typed-foundation")

    def test_dossier_exposes_missing_nonbasic_selector_as_route_b(self) -> None:
        job = investigation_job()
        job["route"] = "B"
        job["cluster"]["ability_clauses"] = ["nonbasic lands are mountains."]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            authoring = root / "crates/vizier-content-magic-compiler/src/authoring.rs"
            authoring.parent.mkdir(parents=True)
            authoring.write_text(
                "pub struct StaticPermanentSelector { pub tapped: Option<bool>, }\n",
                encoding="utf-8",
            )
            rendered = dossier.build_dossier(root, job)
        self.assertIn("no basic/nonbasic field", rendered)
        self.assertIn("This is Route B", rendered)
        self.assertIn("StaticPermanentSelector is a struct, not an enum", rendered)
        self.assertIn("basic_land: Option<bool>", rendered)
        self.assertIn("Route A completed proposal", rendered)
        self.assertIn('"implementation_kind": "compiler-cluster"', rendered)

    def test_reference_census_excludes_unreachable_rust_files(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates/example/src"
            source.mkdir(parents=True)
            (source / "lib.rs").write_text("mod active;\n", encoding="utf-8")
            (source / "active.rs").write_text(
                "fn uses() { let _ = StaticPermanentSelector; }\n", encoding="utf-8"
            )
            (source / "dead.rs").write_text(
                "fn stale() { let _ = StaticPermanentSelector; }\n", encoding="utf-8"
            )
            self.assertEqual(
                dossier.reference_files(root, "StaticPermanentSelector"),
                ["crates/example/src/active.rs"],
            )

    def test_generic_unsupported_cluster_is_split_into_single_card_reviews(self) -> None:
        self.assertTrue(
            coordinator.cluster_is_generic(
                {"semantic_fragments": ["ability:unsupported_syntax"], "likely_primitives": []}
            )
        )
        self.assertFalse(
            coordinator.cluster_is_generic(
                {
                    "semantic_fragments": ["action:draw"],
                    "likely_primitives": ["EffectSpec::Draw"],
                }
            )
        )

    def test_completed_investigation_drafts_all_serialization_owners(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            job_path = root / "job.json"
            result_path = root / "result.json"
            job_path.write_text(json.dumps(investigation_job()), encoding="utf-8")
            result_path.write_text(json.dumps(investigation_result()), encoding="utf-8")
            drafted = coordinator.draft_implementation(job_path, result_path)
            self.assertEqual(drafted["job_kind"], "typed-foundation")
            self.assertEqual(
                set(drafted["claims"]["serialized_boundaries"]),
                {
                    "typed-ir",
                    "semantic-hash",
                    "artifact-codec",
                    "rules-text-renderer",
                    "rules-text-decoder",
                    "version-migration",
                },
            )
            self.assertIn("policy/version-migrations.json", drafted["path_grant"]["exact"])
            self.assertIn(
                "compliance/cases/foundation/05-effects/example.check",
                drafted["path_grant"]["required"],
            )

    def test_shared_capability_drafts_retain_distinct_stable_job_ids(self) -> None:
        first_job = investigation_job()
        first_result = investigation_result()
        second_job = investigation_job()
        second_job["job_id"] = "drk-investigate-example-two"
        second_result = investigation_result()
        second_result["job_id"] = second_job["job_id"]
        first = coordinator.draft_implementation_values(first_job, first_result)
        second = coordinator.draft_implementation_values(second_job, second_result)
        self.assertNotEqual(first["job_id"], second["job_id"])
        self.assertEqual(first["claims"]["semantic"], second["claims"]["semantic"])

    def test_foundation_handoff_requires_direct_paired_foundation_evidence(self) -> None:
        result = investigation_result()
        result["proposed_changed_paths"] = [
            path
            for path in result["proposed_changed_paths"]
            if not path.startswith("compliance/cases/foundation/")
        ]
        with self.assertRaisesRegex(ValueError, "identity-independent foundation case"):
            coordinator.draft_implementation_values(investigation_job(), result)

        result = investigation_result()
        result["evidence"]["foundation_cases"] = ["foundation.effects.different_case"]
        with self.assertRaisesRegex(ValueError, "missing from evidence"):
            coordinator.draft_implementation_values(investigation_job(), result)

    def test_characteristics_foundation_requires_l200_workload(self) -> None:
        result = investigation_result()
        result["proposed_changed_paths"].append(
            "crates/vizier-magic-state/src/state/characteristics.rs"
        )
        with self.assertRaisesRegex(ValueError, "l200"):
            coordinator.draft_implementation_values(investigation_job(), result)
        result["evidence"]["performance_workloads"] = ["l200"]
        drafted = coordinator.draft_implementation_values(investigation_job(), result)
        self.assertEqual(drafted["evidence"]["performance_workloads"], ["l200"])

    def test_foundation_path_grant_accepts_active_compliance_content_owner(self) -> None:
        paths = investigation_result()["proposed_changed_paths"] + [
            "crates/vizier-compliance/src/content.rs"
        ]
        self.assertIn(
            "crates/vizier-compliance/src/content.rs",
            coordinator.validate_proposed_paths(paths, "DRK", "B"),
        )

    def test_foundation_path_grant_accepts_active_content_model_and_rejects_dead_one(self) -> None:
        paths = investigation_result()["proposed_changed_paths"] + [
            "crates/vizier-content-magic/src/model_number.rs"
        ]
        self.assertIn(
            "crates/vizier-content-magic/src/model_number.rs",
            coordinator.validate_proposed_paths(paths, "DRK", "B"),
        )
        # The real stale authoring copy was removed during consolidation.
        # Keep this invariant independent of whether any dead file remains.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates/vizier-content-magic/src"
            source.mkdir(parents=True)
            (source / "lib.rs").write_text("// No authoring modules.\n")
            (source / "unwired.rs").write_text("pub struct Unwired;\n")
            paths.append("crates/vizier-content-magic/src/unwired.rs")
            with mock.patch.object(coordinator, "ROOT", root), self.assertRaisesRegex(ValueError, "inactive Rust module"):
                coordinator.validate_proposed_paths(paths, "DRK", "B")

    def test_foundation_path_grant_accepts_active_runtime_submodule(self) -> None:
        paths = investigation_result()["proposed_changed_paths"] + [
            "crates/vizier-magic-state/src/state/characteristics/power_toughness.rs"
        ]
        self.assertIn(
            "crates/vizier-magic-state/src/state/characteristics/power_toughness.rs",
            coordinator.validate_proposed_paths(paths, "DRK", "B"),
        )

    def test_compiler_test_evidence_requires_its_exact_editable_module(self) -> None:
        result = investigation_result()
        result["evidence"]["compiler_tests"] = [
            "vizier-content-magic-compiler::compiler_static_power_toughness::exact_output"
        ]
        owner = "crates/vizier-content-magic-compiler/src/compiler_static_power_toughness.rs"
        with self.assertRaisesRegex(ValueError, "editable owner"):
            coordinator.validate_compiler_test_paths(result, result["proposed_changed_paths"])
        coordinator.validate_compiler_test_paths(
            result, result["proposed_changed_paths"] + [owner]
        )
        result["evidence"]["compiler_tests"] = [
            "vizier-content-magic-compiler::compiler_static_power_toughness::tests::exact_output"
        ]
        coordinator.validate_compiler_test_paths(
            result, result["proposed_changed_paths"] + [owner]
        )

    def test_characteristics_submodule_requires_lingering_static_workload(self) -> None:
        result = investigation_result()
        paths = result["proposed_changed_paths"] + [
            "crates/vizier-magic-state/src/state/characteristics/power_toughness.rs"
        ]
        with self.assertRaisesRegex(ValueError, "l200"):
            coordinator.validate_performance_workloads(result, paths)
        result["evidence"]["performance_workloads"] = ["l200"]
        coordinator.validate_performance_workloads(result, paths)

    def test_dependent_investigation_must_replan_after_foundation_promotion(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            job_path = root / "job.json"
            result_path = root / "result.json"
            job_path.write_text(json.dumps(investigation_job()), encoding="utf-8")
            result = investigation_result()
            result["dependencies"] = ["drk-typed-foundation-parent"]
            result_path.write_text(json.dumps(result), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "fresh wave base"):
                coordinator.draft_implementation(job_path, result_path)

    def test_review_batch_materializes_and_atomically_admits_investigations(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            investigation = investigation_job()
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", investigation)
                connection.execute(
                    "UPDATE jobs SET status='investigated', result_json=? WHERE id=?",
                    (
                        coordinator.canonical_json(investigation_result()),
                        investigation["job_id"],
                    ),
                )
            connection.close()

            manifest_path = coordinator.draft_ready(database, root / "review")
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            self.assertEqual(len(manifest["drafts"]), 1)
            self.assertEqual(manifest["rejected"], [])
            coordinator.admit_batch(database, manifest_path)

            connection = sqlite3.connect(database)
            queued = connection.execute(
                "SELECT id FROM jobs WHERE status='queued'"
            ).fetchall()
            claims = connection.execute(
                "SELECT job_id FROM claims WHERE claim_kind='oracle'"
            ).fetchall()
            connection.close()
            expected_id = coordinator.implementation_job_id(
                "DRK", "typed-foundation", "continuous-example", investigation["job_id"]
            )
            self.assertEqual(queued, [(expected_id,)])
            self.assertEqual(claims, queued)

    def test_draft_rejects_directory_and_unpaired_foundation_paths(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            job_path = root / "job.json"
            result_path = root / "result.json"
            job_path.write_text(json.dumps(investigation_job()), encoding="utf-8")
            result = investigation_result()
            result["proposed_changed_paths"].append(
                "crates/vizier-content-magic/src/rules_text/"
            )
            result_path.write_text(json.dumps(result), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "directory instead of a file"):
                coordinator.draft_implementation(job_path, result_path)

            result = investigation_result()
            result["proposed_changed_paths"].remove(
                "compliance/cases/foundation/05-effects/example.check"
            )
            result_path.write_text(json.dumps(result), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "paired check file"):
                coordinator.draft_implementation(job_path, result_path)

    def test_route_a_draft_rejects_shared_rules_text_test_hotspot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            job = investigation_job()
            job["route"] = "A"
            result = investigation_result()
            result.update(
                {
                    "route": "A",
                    "implementation_kind": "compiler-cluster",
                    "source_domains": ["compiler.activated"],
                    "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
                    "proposed_changed_paths": [
                        "crates/vizier-content-magic-compiler/src/compiler_activated.rs",
                        "crates/vizier-content-magic-compiler/src/rules_text_tests.rs",
                    ],
                }
            )
            job_path = root / "job.json"
            result_path = root / "result.json"
            job_path.write_text(json.dumps(job), encoding="utf-8")
            result_path.write_text(json.dumps(result), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "shared rules-text test hotspot"):
                coordinator.draft_implementation(job_path, result_path)

    def test_unproved_queue_leases_only_investigations(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            jobs = root / "jobs"
            jobs.mkdir()
            investigation = investigation_job()
            parsed = implementation_job("compiler-cluster")
            parsed["job_id"] = "drk-compiler-example"
            parsed["cards"] = [
                card("Other Example", "22222222-2222-4222-8222-222222222222")
            ]
            parsed["evidence"]["set_cases"] = ["set.DRK.other-example"]
            entries = []
            for job in (investigation, parsed):
                path = jobs / f"{job['job_id']}.json"
                path.write_text(coordinator.canonical_json(job), encoding="utf-8")
                entries.append(
                    {
                        "job_id": job["job_id"],
                        "job_kind": job["job_kind"],
                        "route": job["route"],
                        "path": f"jobs/{path.name}",
                        "sha256": coordinator.sha256(path),
                    }
                )
            manifest = root / "wave.json"
            manifest.write_text(
                coordinator.canonical_json(
                    {
                        "contract": "card-edit-wave-v1",
                        "schema_version": 1,
                        "set_code": "DRK",
                        "base_commit": "a" * 40,
                        "jobs": entries,
                    }
                ),
                encoding="utf-8",
            )
            database = root / "queue.sqlite"
            coordinator.initialize_queue(
                database, manifest, green_report=None, investigation_only=True
            )
            claimed = coordinator.claim_job(database, "worker-1", None, 300)
            self.assertEqual(claimed["job_kind"], "investigation")
            connection = sqlite3.connect(database)
            status = connection.execute(
                "SELECT status FROM jobs WHERE id='drk-compiler-example'"
            ).fetchone()[0]
            connection.close()
            self.assertEqual(status, "blocked-base")

    def test_operator_can_release_and_retry_an_exact_investigation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 0, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", investigation_job())
            connection.close()
            coordinator.claim_job(database, "worker-1", "investigation", 300)
            coordinator.store.start_attempt(
                database,
                "drk-investigate-example",
                "worker-1",
                "attempt-released",
                kind="investigation",
                base_commit="a" * 40,
            )
            coordinator.release_lease(
                database, "drk-investigate-example", "worker-1"
            )
            coordinator.claim_job(database, "worker-2", "investigation", 300)
            coordinator.fail_job(
                database, "drk-investigate-example", "worker-2", "executor stopped"
            )
            coordinator.retry_job(database, "drk-investigate-example")
            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, failure_reason FROM jobs WHERE id=?",
                ("drk-investigate-example",),
            ).fetchone()
            attempt_stage = connection.execute(
                "SELECT stage FROM attempts WHERE id='attempt-released'"
            ).fetchone()[0]
            connection.close()
            self.assertEqual(row, ("queued", None))
            self.assertEqual(attempt_stage, "executor-failed")

    def test_automatic_editor_retry_budget_survives_launcher_restart(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            job = investigation_job()
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES('wave', 'DRK', ?, 1, ?)",
                    ("a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='failed' WHERE id=?",
                    (job["job_id"],),
                )
            connection.close()

            coordinator.retry_job(database, job["job_id"], automatic_limit=1)
            connection = sqlite3.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='failed' WHERE id=?",
                    (job["job_id"],),
                )
            connection.close()

            with self.assertRaisesRegex(ValueError, "edit retry budget is exhausted"):
                coordinator.retry_job(database, job["job_id"], automatic_limit=1)
            coordinator.retry_job(database, job["job_id"])

            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, automatic_edit_retries FROM jobs WHERE id=?",
                (job["job_id"],),
            ).fetchone()
            connection.close()
            self.assertEqual(row, ("queued", 1))

    def test_operator_can_retry_a_nonmaterializable_legacy_investigation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            job = investigation_job()
            invalid = investigation_result()
            invalid["proposed_changed_paths"].append(
                "compliance/cases/foundation/05-effects/example.mtg"
            )
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 0, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='investigated', result_json=? WHERE id=?",
                    (coordinator.canonical_json(invalid), job["job_id"]),
                )
            connection.close()

            coordinator.retry_invalid_investigation(database, job["job_id"])
            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, result_json FROM jobs WHERE id=?", (job["job_id"],)
            ).fetchone()
            connection.close()
            self.assertEqual(row, ("queued", None))

    def test_operator_cannot_retry_a_materializable_investigation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            job = investigation_job()
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 0, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='investigated', result_json=? WHERE id=?",
                    (coordinator.canonical_json(investigation_result()), job["job_id"]),
                )
            connection.close()
            with self.assertRaisesRegex(ValueError, "still materializable"):
                coordinator.retry_invalid_investigation(database, job["job_id"])

    def test_validation_release_preserves_candidate_for_another_slot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                job = implementation_job()
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='validating', candidate_json=?, "
                    "validation_worker='validator-1' WHERE id=?",
                    (coordinator.canonical_json({"candidate": "kept"}), job["job_id"]),
                )
            connection.close()
            coordinator.release_lease(
                database, job["job_id"], "validator-1", validation=True
            )
            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, candidate_json FROM jobs WHERE id=?", (job["job_id"],)
            ).fetchone()
            connection.close()
            self.assertEqual(row[0], "candidate-unverified")
            self.assertEqual(json.loads(row[1]), {"candidate": "kept"})

    def test_validation_retry_preserves_candidate_for_another_slot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            job = implementation_job()
            candidate = coordinator.canonical_json({"candidate": "kept"})
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='verification-failed', candidate_json=?, "
                    "failure_reason='validator stopped' WHERE id=?",
                    (candidate, job["job_id"]),
                )
            connection.close()

            coordinator.retry_validation(database, job["job_id"])
            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, candidate_json, failure_reason FROM jobs WHERE id=?",
                (job["job_id"],),
            ).fetchone()
            connection.close()
            self.assertEqual(row, ("candidate-unverified", candidate, None))

    def test_automatic_validation_retry_budget_survives_launcher_restart(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            job = implementation_job()
            candidate = coordinator.canonical_json({"candidate": "kept"})
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES('wave', 'DRK', ?, 1, ?)",
                    ("a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='verification-failed', candidate_json=? "
                    "WHERE id=?",
                    (candidate, job["job_id"]),
                )
            connection.close()

            coordinator.retry_validation(
                database, job["job_id"], automatic_limit=1
            )
            connection = sqlite3.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='verification-failed' WHERE id=?",
                    (job["job_id"],),
                )
            connection.close()

            with self.assertRaisesRegex(
                ValueError, "validation retry budget is exhausted"
            ):
                coordinator.retry_validation(
                    database, job["job_id"], automatic_limit=1
                )
            coordinator.retry_validation(database, job["job_id"])

            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, automatic_validation_retries FROM jobs WHERE id=?",
                (job["job_id"],),
            ).fetchone()
            connection.close()
            self.assertEqual(row, ("candidate-unverified", 1))

    def test_operator_can_retry_a_false_terminal_classification(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            job = implementation_job()
            result = {"decision": "needs_foundation"}
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", job)
                connection.execute(
                    "UPDATE jobs SET status='needs_foundation', result_json=? WHERE id=?",
                    (coordinator.canonical_json(result), job["job_id"]),
                )
            connection.close()

            with self.assertRaisesRegex(ValueError, "paused"):
                coordinator.retry_terminal(database, job["job_id"], "Rust was absent from the host")
            coordinator.store.set_leasing_paused(database, True, "correct terminal classification")
            coordinator.retry_terminal(database, job["job_id"], "Rust was absent from the host")
            connection = sqlite3.connect(database)
            row = connection.execute(
                "SELECT status, result_json FROM jobs WHERE id=?", (job["job_id"],)
            ).fetchone()
            self.assertEqual(row, ("queued", None))
            event = json.loads(connection.execute("SELECT payload_json FROM events WHERE entity_id=? "
                "AND event_type='terminal-retry-authorized'", (job["job_id"],)).fetchone()[0])
            self.assertEqual(json.loads(event["prior_job"]["result_json"]), result)
            self.assertEqual(event["reason"], "Rust was absent from the host")
            with connection:
                connection.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (job["job_id"],))
            connection.close()
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                coordinator.retry_terminal(database, job["job_id"], "do not loop")

    def test_mixed_review_can_be_requeued_as_one_card_investigations(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            jobs = root / "jobs"
            jobs.mkdir()
            parent = investigation_job()
            parent["cards"].append(
                card("Other Example", "22222222-2222-4222-8222-222222222222")
            )
            parent_path = jobs / f"{parent['job_id']}.json"
            parent_path.write_text(coordinator.canonical_json(parent), encoding="utf-8")
            manifest = root / "wave.json"
            manifest.write_text(
                coordinator.canonical_json(
                    {
                        "contract": "card-edit-wave-v1",
                        "schema_version": 1,
                        "set_code": "DRK",
                        "base_commit": "a" * 40,
                        "jobs": [
                            {
                                "job_id": parent["job_id"],
                                "job_kind": parent["job_kind"],
                                "route": parent["route"],
                                "path": f"jobs/{parent_path.name}",
                                "sha256": coordinator.sha256(parent_path),
                            }
                        ],
                    }
                ),
                encoding="utf-8",
            )
            database = root / "queue.sqlite"
            coordinator.initialize_queue(
                database, manifest, green_report=None, investigation_only=True
            )
            coordinator.claim_job(database, "worker-1", "investigation", 300)
            result = investigation_result()
            result.update(
                {
                    "decision": "needs_review",
                    "implementation_kind": "review-only",
                    "capability_id": "",
                    "contract_spec": "",
                    "existing_owner_paths": [],
                    "source_domains": ["review.drk.mixed"],
                    "proposed_changed_paths": [],
                    "serialization": {key: False for key in contract.SERIALIZATION_KEYS},
                    "evidence": {key: [] for key in contract.EVIDENCE_KEYS},
                    "remaining_clauses": ["Example and Other Example require separate owners."],
                }
            )
            result_path = root / "result.json"
            result_path.write_text(coordinator.canonical_json(result), encoding="utf-8")
            coordinator.finish_job(database, parent["job_id"], "worker-1", result_path)
            children = coordinator.split_review(database, parent["job_id"], root / "split")
            self.assertEqual(len(children), 2)
            self.assertTrue(all(len(child["cards"]) == 1 for child in children))
            connection = sqlite3.connect(database)
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM jobs WHERE status='queued'").fetchone()[0],
                2,
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM claims WHERE claim_kind='oracle'").fetchone()[0],
                2,
            )
            connection.close()

    def test_ready_reviews_split_once_at_a_drain_boundary(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            mixed = investigation_job()
            mixed["cards"].append(
                card("Other Example", "22222222-2222-4222-8222-222222222222")
            )
            single = investigation_job()
            single["job_id"] = "drk-investigate-single"
            single["cards"] = [
                card("Single Example", "33333333-3333-4333-8333-333333333333")
            ]
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                for job in (mixed, single):
                    coordinator.insert_job(connection, "wave", job)
                    result = investigation_result()
                    result.update(
                        {
                            "job_id": job["job_id"],
                            "decision": "needs_review",
                            "implementation_kind": "review-only",
                            "capability_id": "",
                            "contract_spec": "",
                            "existing_owner_paths": [],
                            "source_domains": [f"review.{job['job_id']}"],
                            "proposed_changed_paths": [],
                            "serialization": {
                                key: False for key in contract.SERIALIZATION_KEYS
                            },
                            "evidence": {key: [] for key in contract.EVIDENCE_KEYS},
                            "remaining_clauses": ["Requires focused review."],
                        }
                    )
                    connection.execute(
                        "UPDATE jobs SET status='needs_review', result_json=? WHERE id=?",
                        (coordinator.canonical_json(result), job["job_id"]),
                    )
            connection.close()

            first = coordinator.split_ready_reviews(database, root / "split")
            second = coordinator.split_ready_reviews(database, root / "split")

            self.assertEqual(first["parents"], [mixed["job_id"]])
            self.assertEqual(len(first["created"]), 2)
            self.assertEqual(first["single_card_reviews"], [single["job_id"]])
            self.assertEqual(second["parents"], [])
            self.assertEqual(second["created"], [])
            self.assertEqual(second["single_card_reviews"], [single["job_id"]])
            connection = sqlite3.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM jobs WHERE status='queued'"
                ).fetchone()[0],
                2,
            )
            connection.close()

    def test_parsed_consumer_failure_splits_into_independent_card_jobs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            first = card("First Parsed", "66666666-6666-4666-8666-666666666666")
            second = card("Second Parsed", "77777777-7777-4777-8777-777777777777")
            parent = implementation_job("parsed-consumer")
            parent.update(
                {
                    "job_id": "drk-parsed-cluster",
                    "capability_id": "drk.parsed.cluster",
                    "cards": [first, second],
                    "claims": {
                        "semantic": [],
                        "source_domains": ["compliance.set.DRK.cluster"],
                        "serialized_boundaries": [],
                    },
                    "dependencies": [],
                    "evidence": {
                        key: ([first["case_id"], second["case_id"]] if key == "set_cases" else [])
                        for key in contract.EVIDENCE_KEYS
                    },
                }
            )
            exact = sorted(
                {
                    path
                    for item in (first, second)
                    for path in coordinator.implementation_card_paths(
                        {**parent, "cards": [item]}
                    )
                }
            )
            parent["path_grant"] = {
                "exact": exact,
                "required": sorted(
                    path for path in exact if path.endswith((".mtg", ".check"))
                ),
                "max_changed_files": len(exact),
            }
            contract.parse_job(parent)
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", parent)
                connection.execute(
                    "UPDATE jobs SET status='needs_foundation' WHERE id=?",
                    (parent["job_id"],),
                )
            connection.close()

            split = coordinator.split_ready_consumers(database, root / "split")
            repeated = coordinator.split_ready_consumers(database, root / "split")

            self.assertEqual(split["parents"], [parent["job_id"]])
            self.assertEqual(len(split["created"]), 2)
            self.assertEqual(repeated["created"], [])
            connection = sqlite3.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=?", (parent["job_id"],)
                ).fetchone()[0],
                "split",
            )
            children = connection.execute(
                "SELECT job_json FROM jobs WHERE id LIKE 'drk-parsed-cluster-part-%' ORDER BY id"
            ).fetchall()
            connection.close()
            self.assertEqual(len(children), 2)
            self.assertEqual(
                [[card["name"] for card in json.loads(row[0])["cards"]] for row in children],
                [["First Parsed"], ["Second Parsed"]],
            )

    def test_phase_drains_select_only_their_operational_failures(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            first = investigation_job()
            second = investigation_job()
            second["job_id"] = "drk-investigate-failed"
            second["cards"] = [
                card("Failed Example", "44444444-4444-4444-8444-444444444444")
            ]
            editor = implementation_job()
            editor["cards"] = [
                card("Editor Example", "55555555-5555-4555-8555-555555555555")
            ]
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", first)
                coordinator.insert_job(connection, "wave", second)
                coordinator.insert_job(connection, "wave", editor)
                connection.execute(
                    "UPDATE jobs SET status='needs_review' WHERE id=?", (first["job_id"],)
                )
                connection.execute(
                    "UPDATE jobs SET status='failed' WHERE id=?", (second["job_id"],)
                )
                connection.execute(
                    "UPDATE jobs SET status='verification-failed' WHERE id=?",
                    (editor["job_id"],),
                )
            connection.close()

            self.assertFalse(launcher.queued_investigations(database))
            self.assertEqual(
                launcher.failed_jobs(database, "investigation"), [second["job_id"]]
            )
            self.assertEqual(launcher.failed_jobs(database, None), [])
            self.assertEqual(validation_launcher.failed_jobs(database), [editor["job_id"]])

    def test_phase_checkpoint_separates_old_investigation_reviews_from_edit_state(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            investigation = investigation_job()
            editor = implementation_job()
            editor["cards"] = [
                card("Editor Example", "88888888-8888-4888-8888-888888888888")
            ]
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", investigation)
                coordinator.insert_job(connection, "wave", editor)
                connection.execute(
                    "UPDATE jobs SET status='needs_review' WHERE id=?",
                    (investigation["job_id"],),
                )
                connection.execute(
                    "UPDATE jobs SET status='blocked-base' WHERE id=?",
                    (editor["job_id"],),
                )
            connection.close()

            investigation_checkpoint = phase.checkpoint_value(
                database, "investigation", 0, {"draft_manifest": "/state/drafts.json"}
            )
            self.assertEqual(investigation_checkpoint["status"], "review-required")
            connection = sqlite3.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='verified-candidate' WHERE id=?",
                    (editor["job_id"],),
                )
            connection.close()

            checkpoint = phase.checkpoint_value(
                database, "edit", 0, {"promotion_manifest": "/state/cohort.json"}
            )
            self.assertEqual(checkpoint["status"], "promotion-review")
            self.assertEqual(
                checkpoint["jobs"]["verified-candidate"], [editor["job_id"]]
            )
            connection = sqlite3.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='promoted' WHERE id=?",
                    (editor["job_id"],),
                )
            connection.close()

            promotion_checkpoint = phase.checkpoint_value(
                database,
                "promote",
                0,
                {"promotion_report": "/state/cohort-report.json"},
            )
            self.assertEqual(promotion_checkpoint["status"], "publication-review")

            connection = sqlite3.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='failed' WHERE id=?",
                    (editor["job_id"],),
                )
            connection.close()
            promotion_checkpoint = phase.checkpoint_value(
                database,
                "promote",
                0,
                {"promotion_report": "/state/cohort-report.json"},
            )
            self.assertEqual(promotion_checkpoint["status"], "publication-review")

    def test_failed_mixed_cluster_can_be_requeued_by_whole_card(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            parent = investigation_job()
            parent["cards"].append(
                card("Other Example", "22222222-2222-4222-8222-222222222222")
            )
            database = root / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES(?, ?, ?, 0, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                coordinator.insert_job(connection, "wave", parent)
            connection.close()
            coordinator.claim_job(database, "worker-1", "investigation", 300)
            coordinator.fail_job(database, parent["job_id"], "worker-1", "bad owner split")

            children = coordinator.split_review(
                database, parent["job_id"], root / "split"
            )
            self.assertEqual(len(children), 2)
            connection = sqlite3.connect(database)
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM jobs WHERE status='queued'").fetchone()[0],
                2,
            )
            connection.close()

    def test_verified_candidates_form_a_bounded_promotion_cohort(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                job = implementation_job()
                coordinator.insert_job(connection, "wave", job)
                candidate = {
                    "contract": "card-edit-candidate-v1",
                    "job_id": job["job_id"],
                    "base_commit": "a" * 40,
                    "commit": "b" * 40,
                    "bundle": "/tmp/example.bundle",
                    "bundle_sha256": "c" * 64,
                }
                verification = {
                    "status": "passed",
                    "candidate_commit": "b" * 40,
                    "bundle_sha256": "c" * 64,
                }
                connection.execute(
                    "UPDATE jobs SET status='verified-candidate', result_json=?, candidate_json=?, verification_json=? WHERE id=?",
                    (
                        coordinator.canonical_json({"decision": "completed"}),
                        coordinator.canonical_json(candidate),
                        coordinator.canonical_json(verification),
                        job["job_id"],
                    ),
                )
            connection.close()
            report_path = root / "cohort.json"
            cohort = coordinator.plan_promotion(database, report_path, 16)
            self.assertEqual(cohort["card_count"], 1)
            self.assertEqual(cohort["foundation_evidence"], {})
            self.assertEqual(cohort["jobs"][0]["job"]["job_id"], job["job_id"])
            proof = root / "cohort-report.json"
            proof.write_text(
                coordinator.canonical_json(
                    {
                        "contract": "card-edit-cohort-report-v1",
                        "schema_version": 1,
                        "status": "passed",
                        "base_commit": "a" * 40,
                        "set_code": "DRK",
                        "job_ids": [job["job_id"]],
                        "head_commit": "d" * 40,
                        "tree": "e" * 40,
                    }
                ),
                encoding="utf-8",
            )
            coordinator.finish_promotion(database, proof)
            connection = sqlite3.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=?", (job["job_id"],)
                ).fetchone()[0],
                "promoted",
            )
            connection.close()

    def test_promotion_can_select_one_verified_candidate(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            connection = coordinator.connect(database)
            coordinator.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) VALUES(?, ?, ?, 1, ?)",
                    ("wave", "DRK", "a" * 40, coordinator.now()),
                )
                for index, suffix in enumerate(("first", "second"), start=1):
                    job = implementation_job("compiler-cluster")
                    job["job_id"] = f"drk-compiler-{suffix}"
                    job["cards"] = [
                        card(
                            suffix.title(),
                            f"{index}{index}{index}{index}{index}{index}{index}{index}-1111-4111-8111-111111111111",
                        )
                    ]
                    job["capability_id"] = f"continuous.{suffix}"
                    job["claims"]["semantic"] = [f"continuous.{suffix}"]
                    job["claims"]["source_domains"] = [
                        f"rules.continuous.{suffix}"
                    ]
                    unique_path = f"compliance/cases/sets/DRK/{suffix}.mtg"
                    job["path_grant"] = {
                        "exact": [unique_path],
                        "required": [unique_path],
                        "max_changed_files": 1,
                    }
                    job["evidence"]["set_cases"] = [f"set.DRK.{suffix}"]
                    coordinator.insert_job(connection, "wave", job)
                    candidate = {
                        "contract": "card-edit-candidate-v1",
                        "job_id": job["job_id"],
                        "base_commit": "a" * 40,
                        "commit": suffix[0] * 40,
                        "bundle": f"/tmp/{suffix}.bundle",
                        "bundle_sha256": suffix[0] * 64,
                    }
                    verification = {
                        "status": "passed",
                        "candidate_commit": candidate["commit"],
                        "bundle_sha256": candidate["bundle_sha256"],
                    }
                    connection.execute(
                        "UPDATE jobs SET status='verified-candidate', result_json=?, candidate_json=?, verification_json=? WHERE id=?",
                        (
                            coordinator.canonical_json({"decision": "completed"}),
                            coordinator.canonical_json(candidate),
                            coordinator.canonical_json(verification),
                            job["job_id"],
                        ),
                    )
            connection.close()

            cohort = coordinator.plan_promotion(
                database,
                root / "cohort.json",
                16,
                requested_jobs=["drk-compiler-second"],
            )

            self.assertEqual(
                [entry["job"]["job_id"] for entry in cohort["jobs"]],
                ["drk-compiler-second"],
            )

    def test_promotion_review_attaches_foundation_evidence_to_parsed_cards(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            parsed = implementation_job("parsed-consumer")
            oracle_id = parsed["cards"][0]["oracle_id"]
            evidence_path = root / "foundation.json"
            evidence_path.write_text(
                coordinator.canonical_json(
                    {oracle_id: ["foundation.effects.example"]}
                ),
                encoding="utf-8",
            )
            selected = [{"job": parsed}]

            evidence = coordinator.load_foundation_evidence(
                evidence_path, selected
            )
            promotions = cohort_runner.job_promotions(parsed, evidence)

            self.assertEqual(
                promotions,
                [
                    {
                        "oracle_id": oracle_id,
                        "case_ids": [
                            "foundation.effects.example",
                            parsed["cards"][0]["case_id"],
                        ],
                    }
                ],
            )

    def test_promotion_review_requires_every_parsed_card(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "foundation.json"
            path.write_text("{}\n", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "does not match parsed cards"):
                coordinator.load_foundation_evidence(
                    path, [{"job": implementation_job("parsed-consumer")}]
                )

    def test_cohort_links_persistent_target_at_canonical_path(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            worktree = root / "worktree"
            cache = root / "cache"
            worktree.mkdir()
            with mock.patch.dict(
                os.environ,
                {"VIZIER_CARD_AGENT_COHORT_TARGET_DIR": str(cache)},
            ):
                cohort_runner.link_build_cache(worktree)

            self.assertTrue((worktree / "target").is_symlink())
            self.assertEqual((worktree / "target").resolve(), cache.resolve())
            cohort_runner.unlink_build_cache(worktree)
            self.assertFalse((worktree / "target").exists())

    def test_cohort_manifest_requires_reviewed_parsed_foundation_evidence(self) -> None:
        parsed = implementation_job("parsed-consumer")
        candidate = {
            "job_id": parsed["job_id"],
            "base_commit": "a" * 40,
            "commit": "b" * 40,
            "bundle_sha256": "c" * 64,
        }
        verification = {
            "status": "passed",
            "candidate_commit": candidate["commit"],
            "bundle_sha256": candidate["bundle_sha256"],
        }
        with (
            mock.patch.object(cohort_runner.provenance, "validate"),
            self.assertRaisesRegex(ValueError, "cover every parsed card"),
        ):
            cohort_runner.validate_manifest(
                {
                    "contract": "card-edit-cohort-v1",
                    "schema_version": 1,
                    "set_code": "DRK",
                    "base_commit": "a" * 40,
                    "foundation_evidence": {},
                    "jobs": [
                        {
                            "job": parsed,
                            "result": {},
                            "candidate": candidate,
                            "verification": verification,
                        }
                    ],
                }
            )


if __name__ == "__main__":
    unittest.main()
