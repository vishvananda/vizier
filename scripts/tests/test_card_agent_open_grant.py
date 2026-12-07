import copy
from contextlib import closing
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import unittest

import card_agent_contract as contract
import card_agent_optimistic as staging
from card_agent_fixtures import OPTIMISTIC as fixtures

SCRIPTS = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("open_grant_tools", SCRIPTS / "card_agent_tools.py")
tools = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tools)


def opened(job, roots=("crates/",), max_files=40):
    value = copy.deepcopy(job)
    value["path_grant"] = {**value["path_grant"], "roots": list(roots), "max_changed_files": max_files}
    return value


class OpenGrantContractTests(unittest.TestCase):
    def setUp(self):
        self.job = fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                     "crates/vizier-content-magic-compiler/src/oracle/shared.rs")

    def test_an_exact_grant_is_unchanged(self):
        contract.parse_job(self.job)
        self.assertNotIn("roots", self.job["path_grant"])
        self.assertTrue(contract.grant_allows(self.job["path_grant"], self.job["path_grant"]["exact"][0]))
        self.assertFalse(contract.grant_allows(self.job["path_grant"], "crates/vizier-magic/src/game/other.rs"))
        widened = copy.deepcopy(self.job)
        widened["path_grant"]["max_changed_files"] = len(widened["path_grant"]["exact"]) + 1
        with self.assertRaisesRegex(ValueError, "exceeds exact path grant"):
            contract.parse_job(widened)

    def test_an_open_grant_allows_anything_under_its_roots(self):
        job = opened(self.job, roots=("compliance/", "crates/"))
        contract.parse_job(job)
        grant = job["path_grant"]
        self.assertTrue(contract.grant_allows(grant, "crates/vizier-magic/src/game/legend_rule.rs"))
        self.assertTrue(contract.grant_allows(grant, "compliance/cases/sets/LEG/new-case.mtg"))
        self.assertFalse(contract.grant_allows(grant, "scripts/card-agent-tools.py"))
        self.assertFalse(contract.grant_allows(grant, "policy/card-scale-behavior.json"))

    def test_open_roots_are_bounded_and_canonical(self):
        for roots in ([], ["scripts/"], ["crates/", "compliance/"], ["crates/", "crates/"], "crates/"):
            with self.subTest(roots=roots):
                job = copy.deepcopy(self.job)
                job["path_grant"]["roots"] = roots
                with self.assertRaisesRegex(ValueError, "roots|invalid"):
                    contract.parse_job(job)
        with self.assertRaisesRegex(ValueError, "changed-file limit"):
            contract.parse_job(opened(self.job, max_files=contract.OPEN_GRANT_MAX_FILES + 1))
        job = copy.deepcopy(self.job)
        job["path_grant"]["extra"] = []
        with self.assertRaisesRegex(ValueError, "invalid keys"):
            contract.parse_job(job)


class OpenGrantToolTests(unittest.TestCase):
    def test_editor_tools_honor_the_roots_they_are_given(self):
        job = {"allowed_paths": ["crates/a/src/owner.rs"], "allowed_roots": ["crates/"]}
        self.assertTrue(tools.granted(job, "crates/a/src/owner.rs"))
        self.assertTrue(tools.granted(job, "crates/b/src/new_leaf.rs"))
        self.assertFalse(tools.granted(job, "scripts/verify.py"))
        self.assertFalse(tools.granted({"allowed_paths": ["crates/a/src/owner.rs"]}, "crates/b/src/new_leaf.rs"))


class OpenGrantBudgetTests(unittest.TestCase):
    def test_an_open_grant_editor_gets_room_to_fix_gate_findings(self):
        import os
        import tempfile
        from unittest import mock
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "tool-state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(state)}):
                exact, opened = {"allowed_paths": ["a"]}, {"allowed_paths": ["a"], "allowed_roots": ["crates/"]}
                for _ in range(tools.MAX_AGENT_CHECKS):
                    tools.claim_agent_check(exact)
                with self.assertRaisesRegex(ValueError, "budget exhausted"):
                    tools.claim_agent_check(exact)
                for _ in range(tools.OPEN_BUDGETS["candidate_checks"] - tools.MAX_AGENT_CHECKS):
                    tools.claim_agent_check(opened)
                with self.assertRaisesRegex(ValueError, "budget exhausted"):
                    tools.claim_agent_check(opened)

    def test_each_spend_says_what_is_left_and_names_the_last_one(self):
        """An editor that cannot see the end spends its last run on exploring.

        ice-cap-57168f36 passed its check, spent eleven successful gate runs,
        then had none for the final verification and abandoned a finished
        69-path draft. The refusal was its first and only signal.
        """
        import io
        import os
        import tempfile
        from contextlib import redirect_stderr
        from unittest import mock
        opened = {"allowed_paths": ["a"], "allowed_roots": ["crates/"]}
        limit = tools.OPEN_BUDGETS["gate_runs"]
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "tool-state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(state)}):
                errors = io.StringIO()
                with redirect_stderr(errors):
                    for _ in range(limit):
                        tools.claim_agent_budget("gate_runs", tools.MAX_GATE_RUNS, opened)
                lines = errors.getvalue().splitlines()
                self.assertEqual(len(lines), limit)
                self.assertIn(f"gate_runs: 1 of {limit} spent, {limit - 1} left", lines[0])
                self.assertIn("this was the last one", lines[-1])
                self.assertNotIn("this was the last one", lines[-2])

    def test_a_continued_attempt_is_told_its_own_budget_not_the_one_that_stopped_its_parent(self):
        import os
        import tempfile
        from unittest import mock
        opened = {"allowed_paths": ["a"], "allowed_roots": ["crates/"]}
        with tempfile.TemporaryDirectory() as directory:
            parent = Path(directory) / "parent-tool-state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(parent)}):
                for _ in range(tools.OPEN_BUDGETS["gate_runs"]):
                    tools.claim_agent_budget("gate_runs", tools.MAX_GATE_RUNS, opened)
                with self.assertRaisesRegex(ValueError, "budget exhausted"):
                    tools.claim_agent_budget("gate_runs", tools.MAX_GATE_RUNS, opened)
                spent = tools.budget_report(opened)
                self.assertEqual(spent["gate_runs"]["remaining"], 0)
            # A continuation forks the parent's session and restores its notes,
            # so the editor remembers that exhaustion. Its own state is fresh,
            # and the report it reads must say so rather than confirm the memory.
            child = Path(directory) / "child-tool-state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(child)}):
                report = tools.budget_report(opened)
                self.assertEqual(report["gate_runs"], {"used": 0, "limit": tools.OPEN_BUDGETS["gate_runs"],
                                                       "remaining": tools.OPEN_BUDGETS["gate_runs"]})
                tools.claim_agent_budget("gate_runs", tools.MAX_GATE_RUNS, opened)
                self.assertEqual(tools.budget_report(opened)["gate_runs"]["used"], 1)

    def test_budget_report_follows_the_grant_and_stays_quiet_for_the_executor(self):
        import os
        import tempfile
        from unittest import mock
        exact, opened = {"allowed_paths": ["a"]}, {"allowed_paths": ["a"], "allowed_roots": ["crates/"]}
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "tool-state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(state)}):
                self.assertEqual(tools.budget_report(exact)["candidate_checks"]["limit"], tools.MAX_AGENT_CHECKS)
                self.assertEqual(tools.budget_report(opened)["candidate_checks"]["limit"],
                                 tools.OPEN_BUDGETS["candidate_checks"])
                with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}):
                    self.assertTrue(tools.budget_report(opened)["gate_runs"]["unmetered"])
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": ""}):
                self.assertTrue(tools.budget_report(opened)["gate_runs"]["unmetered"])

    def test_task_reports_the_budget_that_binds_this_attempt(self):
        import io
        import os
        import tempfile
        from unittest import mock
        job = opened(fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                       "crates/vizier-content-magic-compiler/src/oracle/shared.rs"))
        job["allowed_roots"] = job["path_grant"]["roots"]
        output = io.StringIO()
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "tool-state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(state)}):
                tools.claim_agent_budget("gate_runs", tools.MAX_GATE_RUNS, job)
                with mock.patch("sys.stdout", output):
                    tools.show_task(job)
        budget = json.loads(output.getvalue().split("\n}")[0] + "\n}")["budget"]
        self.assertEqual(budget["gate_runs"]["used"], 1)
        self.assertEqual(budget["gate_runs"]["remaining"], tools.OPEN_BUDGETS["gate_runs"] - 1)

    def test_an_open_grant_packet_checks_through_the_implementation_path(self):
        from unittest import mock
        job = opened(fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                       "crates/vizier-content-magic-compiler/src/oracle/shared.rs"))
        job["allowed_roots"] = job["path_grant"]["roots"]
        with mock.patch.object(tools, "claim_agent_check") as claim, \
                mock.patch.object(tools, "check_implementation_job") as implementation, \
                mock.patch.object(tools, "changed_paths", return_value=[]), \
                mock.patch.object(tools, "checked") as increment:
            tools.check_job_locked(Path("/tmp"), job, [])
        claim.assert_called_once_with(job)
        implementation.assert_called_once()
        increment.assert_not_called()

    def test_an_open_grant_editor_may_name_its_own_tests(self):
        from unittest import mock
        job = opened(fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                       "crates/vizier-content-magic-compiler/src/oracle/shared.rs"))
        job["allowed_roots"] = job["path_grant"]["roots"]
        with mock.patch.object(tools, "claim_agent_budget"), \
                mock.patch.object(tools, "check_exact_rust_tests") as run, \
                mock.patch.object(tools, "check_environment", return_value={}):
            tools.test_job(Path("/tmp"), job, ["vizier-magic::game::legend::tests::keeps_one"])
            self.assertEqual(run.call_args.args[1], ["vizier-magic::game::legend::tests::keeps_one"])
            with self.assertRaisesRegex(ValueError, "invalid declared Rust test filter"):
                tools.test_job(Path("/tmp"), job, ["not a filter"])
            exact = {k: v for k, v in job.items() if k != "allowed_roots"}
            with self.assertRaisesRegex(ValueError, "declared"):
                tools.test_job(Path("/tmp"), exact, ["vizier-magic::game::legend::tests::keeps_one"])


class OpenGrantStagingTests(unittest.TestCase):
    setUp = fixtures.OptimisticTests.setUp
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job

    def candidate_with(self, job, extra):
        self.git("checkout", "--detach", self.base)
        (self.repo / self.path).write_text("changed\n")
        path = self.repo / extra
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("new capability\n")
        self.git("add", ".")
        self.git("commit", "-qm", job["job_id"])
        sha = self.git("rev-parse", "HEAD")
        bundle = self.root / (job["job_id"] + ".bundle")
        self.git("bundle", "create", str(bundle), "HEAD", "^" + self.base)
        return {"job_id": job["job_id"], "base_commit": self.base, "commit": sha,
                "tree": self.git("rev-parse", "HEAD^{tree}"), "bundle": str(bundle),
                "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest()}

    def test_a_candidate_may_touch_new_files_under_its_open_roots(self):
        job = opened(self.job())
        staging.admit(self.db, job)
        staging.candidate(self.db, job["job_id"], self.candidate_with(job, "crates/vizier-magic/src/game/new_leaf.rs"))

    def test_a_draft_keeps_new_files_under_open_roots(self):
        import card_agent_draft as draft
        job = {**opened(self.job()), "attempt_id": "alpha-attempt"}
        (self.repo / self.path).write_text("draft\n")
        leaf = self.repo / "crates/vizier-magic/src/game/new_leaf.rs"
        leaf.parent.mkdir(parents=True, exist_ok=True)
        leaf.write_text("draft leaf\n")
        paths = {item["path"] for item in draft.snapshot(self.repo, job)["files"]}
        self.assertEqual(paths, {self.path, "crates/vizier-magic/src/game/new_leaf.rs"})
        exact = {**self.job(), "attempt_id": "alpha-attempt"}
        with self.assertRaisesRegex(ValueError, "exceed"):
            draft.snapshot(self.repo, exact)

    def test_a_parked_packet_may_be_superseded_by_its_opened_grant(self):
        job = self.job()
        staging.admit(self.db, job)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?", (job["job_id"],))
        successor = {**opened(job, roots=list(contract.OPEN_GRANT_ROOTS), max_files=contract.OPEN_GRANT_MAX_FILES),
                     "job_id": job["job_id"] + "-open", "contract_spec": "Make the card work end to end."}
        staging.supersede(self.db, job["job_id"], successor, "Open the grant so the editor can fix the renderer.")
        with closing(staging.connect(self.db)) as db:
            statuses = dict(db.execute("SELECT id,status FROM packets").fetchall())
        self.assertEqual(statuses, {job["job_id"]: "released", successor["job_id"]: "queued"})
        narrowed = {**opened(job), "job_id": job["job_id"] + "-wide",
                    "path_grant": {**job["path_grant"], "max_changed_files": contract.OPEN_GRANT_MAX_FILES}}
        with self.assertRaisesRegex(ValueError, "changed-file limit|file budget"):
            staging.successor_job(job, narrowed)

    def test_an_open_draft_keeps_its_work_and_drops_a_stray_file(self):
        import card_agent_draft as draft
        job = {**opened(self.job()), "attempt_id": "alpha-attempt"}
        (self.repo / self.path).write_text("engine work\n")
        tracker = self.repo / "design/early-expansions/ICE-tracker.md"
        tracker.parent.mkdir(parents=True, exist_ok=True)
        tracker.write_text("tracker edit\n")
        paths = {item["path"] for item in draft.snapshot(self.repo, job)["files"]}
        self.assertEqual(paths, {self.path})
        exact = {**self.job(), "attempt_id": "alpha-attempt"}
        with self.assertRaisesRegex(ValueError, "exceed"):
            draft.snapshot(self.repo, exact)

    def test_a_wide_open_draft_is_retained_up_to_what_its_grant_allows(self):
        """Retention must keep whatever the grant would accept as a candidate.

        A packet granted 256 files added two fields to a struct built all over
        the tree. The edit that follows is mechanical and wide, and a separate
        96-file retention bound threw the whole attempt away at its timeout.
        """
        import card_agent_draft as draft
        job = {**opened(self.job(), max_files=contract.OPEN_GRANT_MAX_FILES),
               "attempt_id": "alpha-attempt"}
        for index in range(120):
            path = self.repo / f"crates/vizier-magic/src/game/construction_site_{index}.rs"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f"// initializer widened for field {index}\n")
        retained = draft.snapshot(self.repo, job)["files"]
        self.assertEqual(len(retained), 120)
        # The grant still binds: a narrower one refuses, and says by how much.
        narrow = {**opened(self.job(), max_files=40), "attempt_id": "alpha-attempt"}
        with self.assertRaisesRegex(ValueError, r"120 changed, 40 allowed"):
            draft.snapshot(self.repo, narrow)

    def test_an_editor_builds_into_its_own_worktree_target(self):
        from test_card_agent_workflow import runner
        from unittest import mock
        paths = {key: Path("/attempt") / key for key in ("job", "prompt", "thread", "goal", "runtime_tool_state", "worktree")}
        job = {"job_kind": "parsed-consumer", "model": "gpt-5.6-luna", "reasoning_effort": "max"}
        with mock.patch.object(runner, "build_environment", return_value={"PATH": "/bin"}):
            environment = runner.agent_environment(paths, job)
        self.assertEqual(environment["CARGO_TARGET_DIR"], "/attempt/worktree/target")

    def test_the_capability_prompt_steers_narrow_reads_and_notes_outside_the_worktree(self):
        text = (SCRIPTS / "card-agent-open-prompt-v1.txt").read_text()
        for phrase in ("rg -n", "sed -n START,ENDp", "/tmp/vizier-notes-", "first edit", "working-directory argument"):
            self.assertIn(phrase, text)

    def test_a_review_object_survives_prose_and_a_code_fence(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location("card_review_cli", SCRIPTS / "card-agent-review.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        fenced = 'I have completed the review.\n\n```json\n{"decision": "repair"}\n```\n'
        self.assertEqual(module.review_object(fenced), {"decision": "repair"})
        self.assertEqual(module.review_object('{"decision": "approve"}'), {"decision": "approve"})
        self.assertEqual(module.review_object('note {"a": 1} then {"decision": "refused"}'), {"decision": "refused"})
        with self.assertRaisesRegex(ValueError, "no JSON object"):
            module.review_object("the tree looks fine to me")
        # A receipt's own findings are objects too. Scanning to the end of the
        # text returned the last finding, and an approval with two follow-ups
        # was recorded as a rejected review holding the wrong keys.
        receipt = {"decision": "approve", "summary": "checked", "evidence": ["validation"],
                   "findings": [{"owner": "a.rs", "severity": "follow-up", "counterexample": "x", "repair": "y"},
                                {"owner": "b.rs", "severity": "follow-up", "counterexample": "x", "repair": "y"}]}
        wrapped = "Here is the receipt:\n\n```json\n" + json.dumps(receipt) + "\n```\n"
        self.assertEqual(module.review_object(wrapped), receipt)

    def test_a_long_review_is_clipped_rather_than_rejected(self):
        import card_agent_review as review
        job = {"job_id": "review-1", "evidence": [{"label": "validation", "content": "x",
                                                   "sha256": hashlib.sha256(b"x").hexdigest()}]}
        value = {"decision": "approve", "summary": "s" * (review.SUMMARY_LIMIT + 500),
                 "findings": [{"owner": "crates/a.rs", "severity": "follow-up",
                               "counterexample": "c" * (review.NARRATIVE_LIMIT + 100), "repair": "r"}],
                 "evidence": ["validation"]}
        with self.assertRaisesRegex(ValueError, "summary is invalid"):
            review.parse_result(copy.deepcopy(value), job)
        clipped = review.parse_result(review.clipped(copy.deepcopy(value)), job)
        self.assertEqual(len(clipped["summary"]), review.SUMMARY_LIMIT)
        self.assertEqual(len(clipped["findings"][0]["counterexample"]), review.NARRATIVE_LIMIT)
        self.assertEqual(clipped["decision"], "approve")
        wrong = review.clipped({**value, "decision": "sort-of"})
        with self.assertRaisesRegex(ValueError, "decision"):
            review.parse_result(wrong, job)

    def test_an_open_grant_finisher_gets_six_hours_and_the_first_pass_editor_ninety_minutes(self):
        from test_card_agent_workflow import runner
        job = opened(self.job())
        self.assertEqual(runner.execution_timeout(job), 90 * 60)
        self.assertEqual(runner.execution_timeout({**job, "execution_profile": "opus-packet-review"}), 6 * 60 * 60)
        self.assertEqual(runner.execution_timeout(self.job()), runner.TIMEOUTS["parsed-consumer"])

    def test_an_open_grant_packet_has_more_editor_attempts(self):
        import card_agent_optimistic_execution as execution
        job = opened(self.job())
        staging.admit(self.db, job)
        for attempt in range(2, execution.OPEN_MAX_ATTEMPTS + 1):
            with closing(staging.connect(self.db)) as db, db:
                db.execute("UPDATE packets SET status='parked' WHERE id=?", (job["job_id"],))
            self.assertEqual(execution.retry(self.db, "editor", job["job_id"], "operational")["attempt_number"], attempt)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?", (job["job_id"],))
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            execution.retry(self.db, "editor", job["job_id"], "operational")
        exact = self.job("beta", 2)
        staging.admit(self.db, exact)
        for _ in range(execution.MAX_ATTEMPTS - 1):
            with closing(staging.connect(self.db)) as db, db:
                db.execute("UPDATE packets SET status='parked' WHERE id=?", (exact["job_id"],))
            execution.retry(self.db, "editor", exact["job_id"], "operational")
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?", (exact["job_id"],))
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            execution.retry(self.db, "editor", exact["job_id"], "operational")

    def test_an_exact_candidate_still_cannot_leave_its_grant(self):
        job = self.job()
        staging.admit(self.db, job)
        with self.assertRaisesRegex(ValueError, "exact write grant"):
            staging.candidate(self.db, job["job_id"], self.candidate_with(job, "crates/vizier-magic/src/game/new_leaf.rs"))


class OpenEditorTests(unittest.TestCase):
    def setUp(self):
        self.job = opened(fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                            "crates/vizier-content-magic-compiler/src/oracle/shared.rs"))

    def result(self, job, **changes):
        return {"contract": contract.RESULT_CONTRACT, "schema_version": 1, "job_id": job["job_id"],
                "decision": "completed", "summary": "Implemented the card.", "reason": "",
                "case_ids": job["evidence"]["set_cases"], "test_filters": [], "changed_semantics": [],
                "changed_serialization": [], "remaining_clauses": [], "commit_message": "Implement Alpha",
                **changes}

    def test_an_open_job_runs_the_capability_prompt_and_goal(self):
        import card_agent_provenance as provenance
        from test_card_agent_workflow import runner
        exact = fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                  "crates/vizier-content-magic-compiler/src/oracle/shared.rs")
        self.assertEqual(provenance.prompt_kind(self.job), provenance.OPEN)
        self.assertEqual(provenance.prompt_kind(exact), "parsed-consumer")
        self.assertEqual(runner.prompt_path(self.job).name, "card-agent-open-prompt-v1.txt")
        self.assertEqual(runner.prompt_path(exact).name, "card-agent-consumer-prompt-v1.txt")
        self.assertEqual(runner.GOALS[provenance.prompt_kind(self.job)].name, "card-agent-open-goal-v1.txt")
        captured = provenance.capture(SCRIPTS.parent, provenance.OPEN)
        self.assertEqual(captured["prompt_sha256"],
                         hashlib.sha256((SCRIPTS / "card-agent-open-prompt-v1.txt").read_bytes()).hexdigest())

    def test_an_open_result_reports_the_semantics_it_touched(self):
        touched = {"changed_semantics": ["combat.end-of-combat-destroy"], "changed_serialization": ["semantic-hash"]}
        contract.parse_result(self.result(self.job, **touched), self.job)
        with self.assertRaisesRegex(ValueError, "unknown serialization"):
            contract.parse_result(self.result(self.job, changed_serialization=["wire-format"]), self.job)
        exact = fixtures.make_job("DRK", "alpha", "00000000-0000-4000-8000-000000000001",
                                  "crates/vizier-content-magic-compiler/src/oracle/shared.rs")
        with self.assertRaisesRegex(ValueError, "differ from the job"):
            contract.parse_result(self.result(exact, **touched), exact)


class IntegratorFreedomTests(unittest.TestCase):
    setUp = fixtures.OptimisticTests.setUp
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job
    candidate = fixtures.OptimisticTests.candidate

    def test_review_scope_names_every_change_within_its_limit(self):
        self.assertEqual(staging.review_scope(["b/x.rs", "a.rs"]), ["a.rs", "b/x.rs"])
        many = [f"crates/vizier-magic/src/game/leaf_{i}.rs" for i in range(40)] + ["compliance/a.mtg"]
        self.assertEqual(staging.review_scope(many), ["compliance/a.mtg", "crates/vizier-magic/src/game/"])
        wide = [f"top{i}/leaf.rs" for i in range(33)]
        with self.assertRaisesRegex(ValueError, "too many"):
            staging.review_scope(wide)

    def test_a_batch_may_span_more_than_thirty_two_grant_paths(self):
        a, b = self.job(), self.job("beta", 2)
        for index, job in enumerate((a, b)):
            extra = [f"compliance/cases/sets/DRK/extra-{index}-{i}.mtg" for i in range(20)]
            job["path_grant"]["exact"] = sorted(set(job["path_grant"]["exact"]) | set(extra))
            staging.admit(self.db, job)
        self.candidate(a, "helper_a\n")
        self.candidate(b, "helper_b\n")
        staging.freeze(self.db, [a["job_id"], b["job_id"]], self.base, self.root / "merge")

    def test_the_integrator_may_edit_outside_the_union_grant(self):
        import card_agent_optimistic_handoff as handoff
        job = self.job()
        staging.admit(self.db, job)
        self.candidate(job, "implementation\n")
        root = self.root / "merge"
        batch = staging.freeze(self.db, [job["job_id"]], self.base, root)
        prepared = staging.prepare(self.db, batch)
        owner = root / "crates/vizier-magic/src/game/shared_owner.rs"
        owner.parent.mkdir(parents=True, exist_ok=True)
        owner.write_text("one canonical owner\n")
        staging.git(root, "add", ".")
        staging.git(root, "commit", "-qm", "Move the helper to its canonical owner")
        manifest = json.loads(Path(prepared["packet"]).read_text())
        report = {"target": staging.git(root, "rev-parse", "HEAD"), "manifest_digest": staging.digest(manifest),
                  "obligations": manifest["obligations"], "resolutions": {}, "remaining_duplication": []}
        receipt = staging.seal(self.db, batch, report)
        self.assertEqual(receipt["scope"], [self.path, "crates/vizier-magic/src/game/shared_owner.rs"])
        receipt["proposal_commit"] = receipt["commit"]
        self.assertEqual(handoff.proposal_proof(receipt, manifest, self.repo)["scope"], receipt["scope"])
        receipt["scope"] = [self.path]
        with self.assertRaisesRegex(ValueError, "review scope"):
            handoff.proposal_proof(receipt, manifest, self.repo)


if __name__ == "__main__":
    unittest.main()
