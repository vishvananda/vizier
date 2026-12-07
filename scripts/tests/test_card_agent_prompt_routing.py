from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_provenance as provenance
from test_card_agent_store import parsed_job
from test_card_agent_workflow import implementation_job, runner


class PromptRoutingTests(unittest.TestCase):
    def prepared(self, source):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        path = root / "source.json"
        path.write_text(json.dumps(source))
        # Resolve the role and prepare it under the same isolated bindings.
        with mock.patch.dict(os.environ, {}, clear=True):
            placement = runner.resolve_profile(source.get("execution_profile", "luna-edit")).placement
            with mock.patch.object(runner, "logical_host", return_value=placement), \
                    mock.patch.object(runner, "git", return_value=source["base_ref"]), \
                    mock.patch.object(runner, "validate_set_suite"), \
                    mock.patch.object(runner, "verify_card_sources"), \
                    mock.patch.object(runner, "link_snapshots"):
                paths = runner.prepare(path, root / "state")
        return paths, json.loads(paths["job"].read_text()), paths["prompt"].read_text()

    def assert_role(self, source, prompt_name, model, effort):
        paths, job, rendered = self.prepared(source)
        self.assertEqual(runner.prompt_path(job), SCRIPTS / prompt_name)
        self.assertEqual(job["execution"]["prompt"], prompt_name)
        self.assertEqual((job["model"], job["reasoning_effort"]), (model, effort))
        self.assertEqual((job["runtime"]["model"], job["runtime"]["reasoning_effort"]), (model, effort))
        self.assertEqual(job["claims"], source["claims"])
        self.assertEqual(job["path_grant"], source["path_grant"])
        self.assertEqual(job["evidence"], source["evidence"])
        self.assertEqual(job["base_commit"], source["base_ref"])
        self.assertIn(str(paths["job"]), rendered)
        self.assertNotIn("{{CARD_AGENT_TOOL}}", rendered)
        environment = runner.agent_environment(paths, job)
        self.assertEqual(environment["VIZIER_CARD_AGENT_GOAL_FILE"], str(runner.GOALS[source["job_kind"]]))
        self.assertEqual(environment["VIZIER_CARD_AGENT_MODEL"], model)
        self.assertEqual(environment["VIZIER_CARD_AGENT_REASONING_EFFORT"], effort)
        self.assertEqual(json.loads(paths["state"].read_text())["prompt"], prompt_name)
        return job, rendered

    def test_escalated_four_file_consumer_keeps_consumer_prompt_and_goal(self):
        source = parsed_job()
        source["execution_profile"] = "astra-implement"
        oracle_id = source["cards"][0]["oracle_id"]
        source["path_grant"] = {
            "exact": ["compliance/cases/sets/DRK/example.mtg", "compliance/cases/sets/DRK/example.check",
                      f"fixtures/card-support/DRK/cards/11/{oracle_id}.json",
                      "fixtures/cardpacks/sets/DRK-playtest.evidence"],
            "required": ["compliance/cases/sets/DRK/example.mtg", "compliance/cases/sets/DRK/example.check"],
            "max_changed_files": 4,
        }
        source["evidence"]["foundation_cases"] = ["foundation.effects.draw_one"]
        self.assertEqual(len(source["path_grant"]["exact"]), 4)
        self.assertEqual(source["claims"]["semantic"], [])
        self.assertEqual(source["evidence"]["compiler_tests"], [])
        job, prompt = self.assert_role(source, "card-agent-consumer-prompt-v1.txt", "gpt-6-astra", "low")
        self.assertEqual(job["runtime"]["placement"], "local")
        self.assertIn("Do not change semantics", " ".join(prompt.split()))
        self.assertIn("foundation-cases ORACLE_ID CASE_ID...", prompt)
        self.assertNotIn("structural repair worker", prompt)
        self.assertNotIn("then test until all declared Rust evidence passes", prompt)

    def test_astra_structural_jobs_keep_structural_prompt(self):
        for kind in ("compiler-cluster", "typed-foundation"):
            with self.subTest(kind=kind):
                source = implementation_job(kind)
                source["execution_profile"] = "astra-implement"
                source["evidence"]["performance_workloads"] = ["l200"]
                _, prompt = self.assert_role(source, "card-agent-astra-implement-prompt-v1.txt", "gpt-6-astra", "low")
                self.assertIn("structural repair worker", prompt)
                self.assertIn("then test until all declared Rust evidence passes", prompt)
                self.assertIn("submit unverified work", prompt)
                self.assertIn("performance_workloads lists independent-validator obligations", prompt)
                self.assertIn("unless contract_spec explicitly assigns editor", prompt)
                self.assertIn("same budgets", prompt)

    def test_astra_optimization_keeps_measured_workload_duties(self):
        source = implementation_job()
        source["execution_profile"] = "astra-optimize"
        source["evidence"]["performance_workloads"] = ["l200"]
        _, prompt = self.assert_role(source, "card-agent-astra-optimize-prompt-v1.txt", "gpt-6-astra", "low")
        self.assertIn("First reproduce the retained workload at the pinned baseline", prompt)
        self.assertIn("Retain baseline/after evidence", prompt)
        self.assertNotIn("performance_workloads lists independent-validator obligations", prompt)

    def test_luna_routes_and_goals_are_unchanged(self):
        for source in (parsed_job(), implementation_job("compiler-cluster"), implementation_job()):
            with self.subTest(kind=source["job_kind"]):
                self.assert_role(source, runner.PROMPTS[source["job_kind"]].name, "gpt-6-luna", "max")

    def test_consumer_corrects_helper_usage_without_weakening_checks(self):
        _, prompt = self.assert_role(parsed_job(), "card-agent-consumer-prompt-v1.txt", "gpt-6-luna", "max")
        prompt = " ".join(prompt.split())
        self.assertIn("read `--help` and correct the invocation once", prompt)
        self.assertIn("documented usage, permissions or the check budget still block work", prompt)
        self.assertIn("A failed or still-running check is not success", prompt)
        self.assertIn("never rerun a pending check", prompt)
        self.assertIn("Do not change semantics", prompt)

    def test_selected_prompts_remain_bound_to_immutable_workflow_provenance(self):
        for source, digest_key in ((parsed_job(), "prompt_sha256"),
                                   (implementation_job(), "astra_implement_prompt_sha256")):
            with self.subTest(kind=source["job_kind"]):
                source["execution_profile"] = "astra-implement"
                resolved = runner.resolve_job(source, source["base_ref"])
                captured = resolved["executor_provenance"]
                expected = hashlib.sha256(runner.prompt_path(source).read_bytes()).hexdigest()
                self.assertEqual(captured[digest_key], expected)
                frozen = provenance.capture_commit(SCRIPTS.parent, source["job_kind"], captured["workflow_commit"])
                self.assertEqual(frozen[digest_key], expected)
                provenance.validate(frozen, SCRIPTS.parent, source["job_kind"])
                with self.assertRaisesRegex(ValueError, "differs"):
                    provenance.validate({**frozen, digest_key: "0" * 64}, SCRIPTS.parent, source["job_kind"])


if __name__ == "__main__":
    unittest.main()
