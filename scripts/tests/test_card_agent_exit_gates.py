"""An editor runs the validator's post-return gates, in the same form, before it returns."""

from contextlib import nullcontext, redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
REPO = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


tools = load("exit_gate_tools", SCRIPTS / "card_agent_tools.py")
verify = load("exit_gate_verify", SCRIPTS / "verify.py")
import test_card_agent_draft as drafts  # noqa: E402


class GateScopeTests(unittest.TestCase):
    def scope(self, kind, changed):
        return tools.gate_scope(REPO, {"job_kind": kind}, changed)

    def test_a_parsed_batch_without_rust_changes_lints_and_tests_nothing(self):
        self.assertEqual(self.scope("parsed-consumer", [
            "compliance/cases/sets/LEG/abomination.mtg", "fixtures/card-support/LEG/cards/aa/card.json"]),
            (None, []))

    def test_an_engine_edit_in_a_parsed_batch_lints_and_tests_that_package(self):
        # An open grant may change engine code whatever the job kind.
        self.assertEqual(self.scope("parsed-consumer", [
            "crates/vizier-magic/src/game/legend_rule.rs", "compliance/cases/sets/LEG/abomination.mtg"]),
            (["vizier-magic"], ["vizier-magic"]))

    def test_a_compiler_cluster_keeps_the_validator_crates_and_adds_touched_ones(self):
        lint, packages = self.scope("compiler-cluster", [
            "crates/vizier-content-magic-compiler/src/oracle/shared.rs", "crates/vizier-rules/src/duration.rs"])
        self.assertEqual(lint, ["vizier-content-magic", "vizier-content-magic-compiler", "vizier-rules"])
        self.assertEqual(packages, ["vizier-content-magic-compiler", "vizier-rules"])
        self.assertEqual(self.scope("compiler-cluster", ["compliance/cases/sets/DRK/a.mtg"]),
                         (["vizier-content-magic", "vizier-content-magic-compiler"], []))

    def test_a_typed_foundation_or_workspace_config_lints_the_workspace(self):
        self.assertEqual(self.scope("typed-foundation", ["crates/vizier-rules/src/duration.rs"]),
                         ("workspace", ["vizier-rules"]))
        self.assertEqual(self.scope("parsed-consumer", ["Cargo.lock"]), ("workspace", []))

    def test_a_shared_kernel_crate_edit_runs_the_kernel_rungs(self):
        # Every game runs on the kernel crates: a Magic packet's own package tests never prove them without a game.
        self.assertTrue(tools.kernel_scope(["crates/vizier-engine/src/draw.rs", "compliance/cases/sets/LEG/a.mtg"]))
        self.assertTrue(tools.kernel_scope(["crates/vizier-content-text/src/effect.rs"]))
        self.assertFalse(tools.kernel_scope(["crates/vizier-magic/src/game/legend_rule.rs", "crates/vizier-rules/src/duration.rs"]))
        self.assertFalse(tools.kernel_scope([]))

    def test_package_ownership_uses_the_manifest_directory_not_a_name_prefix(self):
        self.assertEqual(tools.touched_packages(REPO, [
            "crates/vizier-magic-wire/src/wire/checkpoint.rs", "crates/vizier-magic/tests/data/fixture.json",
            "crates/vizier-content-magic-compiler/Cargo.toml"]),
            ["vizier-content-magic-compiler", "vizier-magic", "vizier-magic-wire"])
        self.assertEqual(tools.touched_packages(REPO, []), [])


class GateCommandTests(unittest.TestCase):
    """The commands are the validator's own, not a weaker editor variant."""

    def commands(self, kind, changed, only=()):
        calls = []
        job = {"job_kind": kind, "base_commit": "0" * 40, "evidence": {"runtime_tests": ["vizier-magic::proof"]}}
        environment = {"CARGO_TARGET_DIR": str(REPO / "target")}
        with mock.patch.object(tools, "changed_paths", return_value=changed), \
                mock.patch.object(tools, "checked", side_effect=lambda command, cwd, env=None: calls.append((command, env))), \
                mock.patch.object(tools.gate_characterization, "rerecorded", return_value=nullcontext()), \
                mock.patch.object(tools.gate_bench_keys, "rerecorded", return_value=nullcontext()), \
                mock.patch.object(tools, "run_package_tests") as package_tests, redirect_stdout(io.StringIO()):
            tools.run_gates(REPO, job, environment, REPO / "target", only=only)
        return calls, package_tests

    def test_a_kernel_crate_edit_runs_the_trees_kernel_check_after_clippy(self):
        dependencies = ("python3", str(REPO / "scripts" / "check-dependencies.py"))
        calls, _ = self.commands("typed-foundation", ["crates/vizier-engine/src/draw.rs"])
        self.assertEqual([command[1] for command, _ in calls][:2], ["check", "clippy"])
        self.assertEqual(calls[2][0], dependencies)   # verify.py's dependency-policy stage, in the turn
        kernel, environment = calls[3]
        self.assertEqual(kernel, ("bash", str(REPO / "scripts" / "check-kernel.sh")))   # both rungs
        self.assertEqual(environment["CARGO_TARGET_DIR"], str(REPO / "target" / tools.LINT_TARGET))
        calls, _ = self.commands("typed-foundation", ["crates/vizier-engine/src/draw.rs"], only=tools.LINT_STAGES)
        self.assertEqual(calls[3][0], ("bash", str(REPO / "scripts" / "check-kernel.sh"), "--fast"))   # rung 1
        calls, _ = self.commands("typed-foundation", ["crates/vizier-magic/src/game/legend_rule.rs"])
        self.assertEqual([command[0] for command, _ in calls], ["cargo", "cargo"])   # no kernel crate changed

    def test_a_manifest_edit_checks_the_dependency_policy_without_the_kernel_rungs(self):
        # A game crate that starts depending on the kernel's test kit, or the kernel on a game, is refused here
        # rather than by the full gate's dependency-policy stage after the packet returned.
        calls, _ = self.commands("typed-foundation", ["crates/vizier-magic/Cargo.toml", "crates/vizier-magic/src/lib.rs"])
        self.assertEqual([command[0] for command, _ in calls], ["cargo", "cargo", "python3"])
        self.assertEqual(calls[2][0][1], str(REPO / "scripts" / "check-dependencies.py"))

    def verify_stage(self, name):
        stage = next(stage for stage in verify.stages() if stage.name == name)
        return tuple(stage.command), stage.environment

    def test_structure_and_workspace_clippy_match_verify_py(self):
        calls, package_tests = self.commands("typed-foundation", ["crates/vizier-rules/src/duration.rs"])
        structure, clippy = calls
        self.assertEqual(structure[0], self.verify_stage("structure")[0])
        command, environment = self.verify_stage("clippy-all-features")
        self.assertEqual(clippy[0], command)
        self.assertEqual(clippy[1]["CARGO_TARGET_DIR"], environment["CARGO_TARGET_DIR"])
        package_tests.assert_called_once()
        self.assertEqual(package_tests.call_args.args[1], ["vizier-rules"])
        self.assertEqual(package_tests.call_args.args[3], ["vizier-magic::proof"])

    def test_compiler_cluster_clippy_matches_the_lane_validator(self):
        source = (SCRIPTS / "card-agent-verify.py").read_text()
        block = source[source.index('job["job_kind"] == "compiler-cluster"'):source.index('job["job_kind"] == "typed-foundation"')]
        tokens = re.findall(r'"([^"]+)"', block)
        validator = tuple(tokens[tokens.index("cargo"):])
        calls, _ = self.commands("compiler-cluster", ["crates/vizier-content-magic-compiler/src/oracle/shared.rs"])
        clippy = list(calls[1][0])
        index = clippy.index("--manifest-path")
        del clippy[index:index + 2]
        self.assertEqual(tuple(clippy), validator)

    def test_a_rust_free_parsed_batch_runs_only_the_structure_check(self):
        calls, package_tests = self.commands("parsed-consumer", ["compliance/cases/sets/LEG/a.mtg"])
        self.assertEqual([command[1] for command, _ in calls], ["check"])
        package_tests.assert_not_called()


class GateAggregationTests(unittest.TestCase):
    """One run reports every finding, so each repair does not cost a gate run."""

    def test_every_stage_runs_and_failures_are_reported_together(self):
        import subprocess
        job = {"job_kind": "parsed-consumer", "base_commit": "0" * 40, "evidence": {}}
        calls = []

        def stage(command, cwd, env=None):
            calls.append(command[1])
            if command[1] in ("check", "clippy"):
                raise subprocess.CalledProcessError(1, command)

        with mock.patch.object(tools, "changed_paths", return_value=["crates/vizier-magic/src/game.rs"]), \
                mock.patch.object(tools, "checked", side_effect=stage), \
                mock.patch.object(tools.gate_characterization, "rerecorded", return_value=nullcontext()), \
                mock.patch.object(tools.gate_bench_keys, "rerecorded", return_value=nullcontext()), \
                mock.patch.object(tools, "run_package_tests", side_effect=ValueError("undeclared test")), \
                redirect_stdout(io.StringIO()):
            with self.assertRaises(ValueError) as failure:
                tools.run_gates(REPO, job, {}, REPO / "target")
        self.assertEqual(calls, ["check", "clippy"])
        message = str(failure.exception)
        for name in ("structure", "clippy", "package tests"):
            self.assertIn(name, message)


class GateBudgetTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.state = Path(temporary.name) / "tool-state.json"
        self.state.write_text(json.dumps({"candidate_checks": 2}))
        environment = mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(self.state),
                                                   "VIZIER_CARD_AGENT_EXECUTOR": "0"})
        environment.start()
        self.addCleanup(environment.stop)

    def run_gates(self):
        job = {"job_kind": "parsed-consumer"}
        with mock.patch.object(tools.check_status, "track", return_value=nullcontext()), \
                mock.patch.object(tools, "check_environment", return_value={}), \
                mock.patch.object(tools, "exclusive_check_lock", return_value=nullcontext()), \
                mock.patch.object(tools, "format_job") as formatted, \
                mock.patch.object(tools, "run_gates") as gates:
            tools.gates_job(Path("/fixture"), job, [])
        return formatted, gates

    def test_gates_never_spend_a_candidate_check_and_have_their_own_ceiling(self):
        for _ in range(tools.MAX_GATE_RUNS):
            formatted, gates = self.run_gates()
            formatted.assert_called_once()
            gates.assert_called_once()
        state = json.loads(self.state.read_text())
        self.assertEqual(state["candidate_checks"], 2)
        self.assertEqual(state["gate_runs"], tools.MAX_GATE_RUNS)
        with self.assertRaisesRegex(ValueError, "gate_runs budget exhausted"):
            self.run_gates()

    def test_lint_runs_the_two_fast_stages_and_buys_no_credit(self):
        """A full gates run spends 215 s of 275 s compiling and running the touched packages' tests."""
        job = {"job_kind": "parsed-consumer"}
        with mock.patch.object(tools.check_status, "track") as track, \
                mock.patch.object(tools, "check_environment", return_value={}), \
                mock.patch.object(tools, "exclusive_check_lock", return_value=nullcontext()), \
                mock.patch.object(tools, "format_job") as formatted, \
                mock.patch.object(tools, "run_gates") as gates, redirect_stdout(io.StringIO()) as out:
            tools.gates_job(Path("/fixture"), job, ["--lint"])
        self.assertEqual(gates.call_args.kwargs["only"], tools.LINT_STAGES)
        self.assertNotIn("package tests", tools.LINT_STAGES)
        track.assert_not_called()                      # it records no pass, so it cannot certify a result
        formatted.assert_not_called()
        self.assertIn("records no pass", out.getvalue())
        self.assertEqual(json.loads(self.state.read_text()).get("gate_runs"), None)   # and spends no run

    def test_investigations_and_arguments_are_refused(self):
        with self.assertRaisesRegex(ValueError, "takes no arguments"):
            tools.gates_job(Path("/fixture"), {"job_kind": "parsed-consumer"}, ["--fast"])
        with self.assertRaisesRegex(ValueError, "takes no arguments"):
            tools.gates_job(Path("/fixture"), {"job_kind": "parsed-consumer"}, ["--lint", "--lint"])
        with self.assertRaisesRegex(ValueError, "investigation"):
            tools.gates_job(Path("/fixture"), {"job_kind": "investigation"}, [])


class AuditExitCheckTests(unittest.TestCase):
    """The audit sees what the committed candidate will contain."""

    def setUp(self):
        import card_agent_characterization as characterization
        from test_card_agent_characterization import example_baseline
        self.characterization = characterization
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.git("init", "-q")
        self.git("config", "user.name", "Audit Test")
        self.git("config", "user.email", "audit@example.invalid")
        self.write(characterization.BASELINE, json.dumps(example_baseline(), indent=2) + "\n")
        self.write("compliance/cases/sets/2ED/case-0.mtg", "accepted case\n")
        self.write("crates/vizier-core/src/lib.rs", "pub fn core() {}\n")
        self.write("Cargo.toml", "[workspace]\n")
        name, self.signature = next(iter(characterization.RULE_QUERY_PROOF_SOURCES.items()))
        self.query = name
        self.write(name, "// state declarations\n" + self.signature.decode() + "    false\n}\n// sibling\n")
        self.write("compliance/cases/sets/LEG/granted.mtg", "granted case\n")
        self.git("add", ".")
        self.git("commit", "-qm", "Fixture base")
        self.base = self.git("rev-parse", "HEAD").strip()
        self.job = {"base_commit": self.base, "claims": {"serialized_boundaries": []}}

    def git(self, *arguments):
        import subprocess
        return subprocess.check_output(("git", *arguments), cwd=self.root, text=True)

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def sources(self, job=None):
        with redirect_stdout(io.StringIO()) as output:
            tools.check_characterization_sources(self.root, job or self.job)
        return output.getvalue()

    def whitespace(self):
        import subprocess
        with redirect_stdout(io.StringIO()), mock.patch.dict(os.environ, {"PYTHONPATH": str(SCRIPTS)}):
            try:
                tools.check_whitespace(self.root)
            except subprocess.CalledProcessError as error:
                return error.cmd
        return None

    def test_whitespace_in_a_new_file_fails_like_the_candidate_audit(self):
        import card_agent_new_file_whitespace as new_files
        self.write("compliance/cases/sets/LEG/new-clean.mtg", "clean\n")
        self.assertIsNone(self.whitespace())
        self.assertEqual(new_files.problems(self.root), [])
        self.write("compliance/cases/sets/LEG/new-case.check", "legal; \n")
        self.assertEqual(self.whitespace()[-1], str(tools.NEW_FILE_WHITESPACE))
        self.assertIn("trailing whitespace", new_files.problems(self.root)[0])
        (self.root / "compliance/cases/sets/LEG/new-case.check").write_text("legal;\n\n")
        self.assertIn("new blank line at EOF", new_files.problems(self.root)[0])

    def test_whitespace_in_a_tracked_change_still_fails(self):
        self.write("compliance/cases/sets/LEG/granted.mtg", "granted case \n")
        self.assertEqual(self.whitespace()[:3], ("git", "diff", "--check"))

    def test_protected_source_edits_fail_before_the_editor_returns(self):
        self.assertIn("unchanged", self.sources())
        for relative, text in (("crates/vizier-core/src/new_leaf.rs", "pub fn leaf() {}\n"),
                               ("Cargo.toml", "[workspace]\nmembers = []\n"),
                               ("compliance/cases/sets/2ED/case-0.mtg", "edited accepted case\n")):
            with self.subTest(relative=relative):
                original = (self.root / relative).read_text() if (self.root / relative).exists() else None
                self.write(relative, text)
                with self.assertRaisesRegex(ValueError, "characterization proof source.*" + re.escape(relative)):
                    self.sources()
                if original is None:
                    (self.root / relative).unlink()
                else:
                    self.write(relative, original)
        self.assertIn("unchanged", self.sources())

    def test_only_the_reviewed_rule_query_body_may_change(self):
        text = (self.root / self.query).read_text()
        self.write(self.query, text.replace("    false", "    true"))
        self.assertIn("unchanged", self.sources())
        self.write(self.query, text.replace("// sibling", "// changed sibling"))
        with self.assertRaisesRegex(ValueError, "outside reviewed rule query"):
            self.sources()

    def test_serialized_boundary_jobs_defer_to_their_codec_authority(self):
        self.write("crates/vizier-core/src/new_leaf.rs", "pub fn leaf() {}\n")
        output = self.sources({**self.job, "claims": {"serialized_boundaries": ["artifact-codec"]}})
        self.assertIn("codec authority", output)

    def test_open_grant_jobs_defer_to_the_integration_proof_source_authority(self):
        self.write("crates/vizier-core/src/new_leaf.rs", "pub fn leaf() {}\n")
        output = self.sources({**self.job, "path_grant": {"roots": ["crates/"]}})
        self.assertIn("integration proof-source authority", output)

    def test_audit_rejects_a_protected_source_edit_end_to_end(self):
        job = {"job_kind": "compiler-cluster", "contract": None, "base_commit": self.base,
               "allowed_paths": ["compliance/cases/sets/LEG/granted.mtg"], "allowed_roots": ["crates/"],
               "claims": {"serialized_boundaries": []}, "cards": []}
        self.write("crates/vizier-core/src/new_leaf.rs", "pub fn leaf() {}\n")
        with redirect_stdout(io.StringIO()), self.assertRaisesRegex(ValueError, "characterization proof source"):
            tools.audit_job(self.root, job, [])

    def test_no_baseline_at_the_base_means_no_fence(self):
        self.git("rm", "-q", self.characterization.BASELINE)
        self.git("commit", "-qm", "No characterization baseline")
        self.job["base_commit"] = self.git("rev-parse", "HEAD").strip()
        self.write("crates/vizier-core/src/new_leaf.rs", "pub fn leaf() {}\n")
        self.assertEqual(self.sources(), "")


class ResultCheckTests(unittest.TestCase):
    """The editor runs the runner's result rules on its own result first."""

    git = drafts.DraftTests.git
    paths_for = drafts.DraftTests.paths_for

    def setUp(self):
        drafts.DraftTests.setUp(self)
        self.paths = self.paths_for("result-check")
        self.worktree = self.paths["worktree"].resolve()
        self.state = self.paths["runtime_tool_state"]
        environment = mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(self.state),
                                                   "VIZIER_CARD_AGENT_EXECUTOR": "0"})
        environment.start()
        self.addCleanup(environment.stop)
        self.draft = Path(tempfile.mkdtemp(prefix="card-result-")) / "result.json"
        self.addCleanup(lambda: self.draft.unlink(missing_ok=True))

    def result(self, decision="completed", **changes):
        from test_card_agent_terminal_result import blocked, template
        value = template(self.job, decision) if decision == "completed" else blocked(self.job, decision)
        if decision == "completed":
            value["summary"] = "Implemented the assigned example and passed its checks."
        return {**value, **changes}

    def check(self, value, argument=None):
        self.draft.write_text(json.dumps(value))
        with redirect_stdout(io.StringIO()) as output:
            tools.result_check(self.worktree, self.job, [argument or str(self.draft)])
        return output.getvalue()

    def edit(self):
        for relative in self.job["path_grant"]["required"]:
            (self.worktree / relative).write_text("implemented fixture\n")

    def passes(self):
        import card_agent_check_status as status
        for kind in ("check", "gates"):
            with redirect_stdout(io.StringIO()), status.track(self.worktree, self.job, kind):
                pass

    def test_completed_needs_a_current_check_and_gates(self):
        self.edit()
        with self.assertRaisesRegex(ValueError, "check-status=not-run.*gates-status=not-run"):
            self.check(self.result())
        self.passes()
        output = self.check(self.result())
        self.assertIn("authority audit passed", output)
        returned = json.loads(output[output.index("{"):])
        self.assertEqual(returned["decision"], "completed")
        (self.worktree / self.job["path_grant"]["required"][0]).write_text("edited after the gates\n")
        with self.assertRaisesRegex(ValueError, "check-status=stale.*gates-status=stale"):
            self.check(self.result())

    def test_a_spent_budget_still_allows_the_one_gates_run_that_ends_the_attempt(self):
        """Finishing always needs a gates run that postdates the last check.

        ice-cap-0fff4e51 was told `16 of 16 spent, 0 left; this was the last
        one`, ran check and audit, both passing, and died needing exactly that
        run. The grant is once per attempt and only while check is passed and
        gates is not, so it can only buy the run that ends the attempt.
        """
        import card_agent_check_status as status
        self.edit()
        with redirect_stdout(io.StringIO()), status.track(self.worktree, self.job, "check"):
            pass
        state = json.loads(self.state.read_text())
        state["gate_runs"] = tools.OPEN_BUDGETS["gate_runs"]
        self.state.write_text(json.dumps(state))
        job = {**self.job, "allowed_roots": self.job["path_grant"].get("roots", ["crates/"])}

        # check passed and gates has not: the closing run is granted, once.
        self.assertTrue(tools.claim_closing_gate_run(self.worktree, job))
        self.assertTrue(json.loads(self.state.read_text())["closing_gate_run"])
        self.assertFalse(tools.claim_closing_gate_run(self.worktree, job))

        # With gates already passing there is nothing to close, and a fresh
        # attempt whose check has not passed gets nothing either.
        fresh = self.paths_for("closing-gates")
        other = fresh["runtime_tool_state"]
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(other)}):
            other.write_text(json.dumps({"gate_runs": tools.OPEN_BUDGETS["gate_runs"]}))
            self.assertFalse(tools.claim_closing_gate_run(fresh["worktree"].resolve(), job))

    def test_an_accepted_completed_result_is_told_to_mark_the_goal_first(self):
        # A completed result that leaves the goal active is rejected once the
        # run ends and the attempt parks with no candidate, however well it
        # went. This output is the last thing the editor reads before it
        # returns, so the requirement has to appear here.
        blocked = self.check(self.result("needs_review"))
        self.assertIn("result-check passed", blocked)
        self.assertNotIn("mark it complete", blocked)
        self.edit()
        self.passes()
        accepted = self.check(self.result())
        self.assertIn("mark it complete BEFORE you return", accepted)
        self.assertIn("parked without a candidate", accepted)

    def test_the_runner_accepts_what_result_check_accepted(self):
        self.edit()
        self.passes()
        self.check(self.result())
        drafts.runner.require_exit_criteria(self.paths, self.job, self.result())

    def test_an_executor_checked_packet_needs_no_editor_record(self):
        # A no-model class packet's executor runs check and gates with
        # EXECUTOR=1, which records nothing; the refusal parked every class
        # packet that got past promotion (2026-09-24 e2e on 5DN Tyrranax).
        import card_agent_check_status as status
        self.edit()
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}), redirect_stdout(io.StringIO()):
            for kind in ("check", "gates"):
                with status.track(self.worktree, self.job, kind):
                    pass
        with self.assertRaisesRegex(ValueError, "check-status=not-run.*gates-status=not-run"):
            drafts.runner.package_completed(self.paths, self.job, {}, self.result(), True)
        with mock.patch.object(drafts.runner, "run_tools") as run_tools, \
                mock.patch.object(drafts.runner, "commit_candidate", return_value={"commit": "c"}):
            returned = drafts.runner.package_completed(
                self.paths, self.job, {}, self.result(), True, {"generated_without_model": True},
                executor_checked=True)
        run_tools.assert_called_once_with(self.paths, {}, "audit")
        self.assertEqual(returned["status"], "candidate")

    def test_an_overlong_summary_is_clipped_and_a_contract_error_still_fails(self):
        self.edit()
        self.passes()
        output = self.check(self.result(summary="Implemented. " * 400))
        self.assertIn("result-check clipped summary", output)
        returned = json.loads(output[output.index("{"):])
        self.assertLessEqual(len(returned["summary"]), 2048)
        with self.assertRaisesRegex(ValueError, "invalid commit message"):
            self.check(self.result(commit_message="x" * 73))

    def test_a_blocked_result_needs_a_clean_worktree(self):
        self.edit()
        with self.assertRaisesRegex(ValueError, "non-completed attempt has edits"):
            self.check(self.result("needs_review"))
        for relative in self.job["path_grant"]["required"]:
            (self.worktree / relative).write_text("base fixture\n")
        self.assertIn('"needs_review"', self.check(self.result("needs_review")))

    def test_a_draft_result_inside_the_worktree_or_from_stdin(self):
        inside = self.worktree / "result.json"
        inside.write_text(json.dumps(self.result("needs_review")))
        with self.assertRaisesRegex(ValueError, "outside the worktree"):
            tools.result_check(self.worktree, self.job, [str(inside)])
        inside.unlink()
        with mock.patch.object(sys, "stdin", io.TextIOWrapper(io.BytesIO(json.dumps(self.result("needs_review")).encode()))), \
                redirect_stdout(io.StringIO()) as output:
            tools.result_check(self.worktree, self.job, ["-"])
        self.assertIn("result-check passed", output.getvalue())


if __name__ == "__main__":
    unittest.main()
