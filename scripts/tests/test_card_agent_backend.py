import json
import os
from dataclasses import replace
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_backend as backend
import card_agent_profiles as profiles
import card_agent_sandbox as sandbox
import card_agent_usage as usage

SESSION = "00000000-0000-4000-8000-00000000c1a0"


def model_usage(model, fresh=10, read=100, write=20, output=30, thinking=5, cost=0.25):
    return {model: {"inputTokens": fresh, "outputTokens": output, "thinkingTokens": thinking,
                    "cacheReadInputTokens": read, "cacheCreationInputTokens": write,
                    "webSearchRequests": 0, "costUSD": cost, "contextWindow": 1000000,
                    "maxOutputTokens": 128000}}


def assistant(ident, model="claude-opus-5", output=30):
    return {"type": "assistant", "session_id": SESSION, "message": {
        "id": ident, "model": model, "content": [{"type": "text", "text": "working"}],
        "usage": {"input_tokens": 10, "cache_read_input_tokens": 100, "cache_creation_input_tokens": 20,
                  "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 20},
                  "output_tokens": output, "output_tokens_details": {"thinking_tokens": 5}}}}


def init(model="claude-opus-5", tools=("Bash", "Read"), mode="acceptEdits", **fields):
    return {"type": "system", "subtype": "init", "session_id": SESSION, "model": model,
            "tools": list(tools), "permissionMode": mode, "mcp_servers": [], "plugins": [], **fields}


class ProfileTests(unittest.TestCase):
    def test_deployment_binding_changes_model_and_host_without_changing_lane_receipt(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "bindings.json"
            path.write_text(json.dumps({
                "contract": profiles.BINDING_CONTRACT,
                "bindings": {"astra-review": {
                    "backend": "codex", "model": "gpt-5.6-sol",
                    "reasoning_effort": "xhigh", "placement": "ralph",
                }},
            }))
            before = profiles.lane_receipt("astra-review")
            configured = profiles.resolve("astra-review", environ={profiles.BINDINGS_ENV: str(path)})
            after = profiles.lane_receipt("astra-review")
        self.assertEqual((configured.model, configured.reasoning_effort, configured.placement),
                         ("gpt-5.6-sol", "xhigh", "ralph"))
        self.assertEqual(before, after)
        self.assertNotIn("model", after)
        self.assertNotIn("host", after)

    def test_checked_in_binding_is_the_default(self):
        self.assertEqual(profiles.resolve("astra-review"), profiles.PROFILES["astra-review"])
        value = profiles.invocation("astra-review")
        self.assertEqual(value["backend"], "codex")
        self.assertEqual((value["model"], value["reasoning_effort"]), ("gpt-6-astra", "low"))

    def test_checked_in_packet_review_binding_is_claude(self):
        value = profiles.resolve("opus-packet-review")
        receipt = profiles.invocation("opus-packet-review")
        self.assertEqual((value.placement, value.backend, value.model, value.reasoning_effort),
                         ("ralph", "claude", "claude-opus-5-5", "high"))
        self.assertEqual(receipt["profile"], "opus-packet-review")
        self.assertEqual(receipt["backend"], "claude")

    def test_only_exact_lane_receipts_are_semantic_evidence(self):
        receipt = profiles.lane_receipt("astra-implement")
        self.assertTrue(profiles.trusted_role_execution("astra-implement", receipt))
        self.assertFalse(profiles.trusted_role_execution("luna-edit", receipt))
        self.assertFalse(profiles.trusted_role_execution(
            "astra-implement", {"model": "gpt-6-astra", "reasoning_effort": "xhigh"}))
        self.assertFalse(profiles.trusted_role_execution(
            "astra-implement", {**receipt, "host": "old-host"}))

    def test_a_retained_receipt_from_before_telemetry_left_is_judged_on_its_role_facts(self):
        current = profiles.lane_receipt("opus-packet-review")
        retained = {"backend": "claude", "host": "staging-host", "model": "claude-opus-5", "placement": "ralph",
                    "profile": "opus-packet-review", "prompt": current["prompt"],
                    "reasoning_effort": "high", "timeout_seconds": current["timeout_seconds"]}
        self.assertTrue(profiles.trusted_role_execution("opus-packet-review", retained))
        # Any model or host is acceptable, as it is for a current receipt.
        self.assertTrue(profiles.trusted_role_execution(
            "opus-packet-review", {**retained, "backend": "codex", "model": "gpt-5.6-sol", "host": "x"}))
        for change in ({"timeout_seconds": 1}, {"prompt": "other.txt"}, {"profile": "luna-edit"}):
            with self.subTest(change=change):
                self.assertFalse(profiles.trusted_role_execution("opus-packet-review", {**retained, **change}))
        partial = {key: value for key, value in retained.items() if key != "host"}
        self.assertFalse(profiles.trusted_role_execution("opus-packet-review", partial))
        self.assertFalse(profiles.trusted_role_execution("opus-packet-review", {**retained, "extra": 1}))

    def test_gateway_model_slug_is_accepted_and_its_bare_form_is_not_a_different_model(self):
        # The provider rejects the bare slug as an invalid model ID, so the
        # gateway spelling is what a binding and receipt must carry. The
        # leading marker is allowed only there, never mid-slug.
        self.assertTrue(profiles.valid_model("~deepseek/deepseek-flash-latest"))
        self.assertTrue(profiles.valid_model("deepseek/deepseek-flash-latest"))
        self.assertTrue(profiles.valid_model("gpt-6-astra"))
        self.assertFalse(profiles.valid_model("a~b/c"))
        self.assertFalse(profiles.valid_model("~~deepseek/x"))
        self.assertFalse(profiles.valid_model("~"))
        self.assertFalse(profiles.valid_model(""))

    def test_gateway_binding_is_admissible_and_keeps_the_lane_receipt(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "bindings.json"
            path.write_text(json.dumps({
                "contract": profiles.BINDING_CONTRACT,
                "bindings": {"astra-review": {
                    "backend": "openrouter", "model": "~deepseek/deepseek-flash-latest",
                    "reasoning_effort": "high", "placement": "local",
                }},
            }))
            before = profiles.lane_receipt("astra-review")
            configured = profiles.resolve("astra-review", environ={profiles.BINDINGS_ENV: str(path)})
            after = profiles.lane_receipt("astra-review")
        self.assertEqual((configured.backend, configured.model, configured.reasoning_effort),
                         ("openrouter", "~deepseek/deepseek-flash-latest", "high"))
        self.assertEqual(before, after)
        self.assertNotIn("model", after)

    def test_every_backend_spends_a_credential_that_can_be_held(self):
        self.assertTrue(profiles.holds_capacity("claude"))
        self.assertTrue(profiles.holds_capacity("openrouter"))
        self.assertTrue(profiles.holds_capacity("claude-openrouter"))
        self.assertTrue(profiles.holds_capacity("codex"))  # a weekly limit, and a model at capacity for minutes

    def test_harness_membership_is_independent_of_the_credential(self):
        self.assertTrue(profiles.uses_codex_harness("codex"))
        self.assertTrue(profiles.uses_codex_harness("openrouter"))
        self.assertFalse(profiles.uses_codex_harness("claude"))
        self.assertTrue(profiles.uses_claude_harness("claude"))
        self.assertTrue(profiles.uses_claude_harness("claude-openrouter"))
        self.assertFalse(profiles.uses_claude_harness("openrouter"))

    def test_the_two_gateway_backends_share_one_channel(self):
        """A gateway limit must hold both gateway lanes and neither subscription lane.

        Capacity keyed by backend name let an exhausted Anthropic subscription
        hold a lane that spends OpenRouter credit, which is the confusion that
        parked the packet backlog.
        """
        self.assertEqual(profiles.credential_channel("openrouter"),
                         profiles.credential_channel("claude-openrouter"))
        self.assertTrue(profiles.shares_channel("openrouter", "claude-openrouter"))
        self.assertFalse(profiles.shares_channel("claude", "claude-openrouter"))
        self.assertFalse(profiles.shares_channel("claude", "codex"))
        self.assertEqual(profiles.credential_channel("codex"), "openai")
        self.assertEqual(set(profiles.BACKENDS),
                         {name for name in profiles.BACKENDS})
        # Every harness is claimed by exactly one predicate.
        for name in profiles.BACKENDS:
            self.assertNotEqual(profiles.uses_codex_harness(name),
                                profiles.uses_claude_harness(name))


class CommandTests(unittest.TestCase):
    def test_codex_review_argv_is_unchanged(self):
        command = backend.review_command(profiles.PROFILES["astra-review"], Path("/r/out.json"), Path("/r/thread.json"), "ENV")
        self.assertEqual(command, ["codex", "exec", "--model", "gpt-6-astra", "--config", "model_reasoning_effort=low",
                                   "--sandbox", "read-only", "--ignore-user-config", "--skip-git-repo-check",
                                   "--config", "shell_environment_policy.inherit=none", "--config", "ENV",
                                   "--output-last-message", "/r/out.json", "--color", "never", "-"])

    def test_resume_keeps_each_backend_shape_and_limits(self):
        codex = backend.review_command(profiles.PROFILES["astra-review"], Path("/r/out.json"), Path("/r/t.json"), "ENV")
        resumed = backend.resume_command(codex, "thread-1", Path("/r/corrected.json"))
        self.assertEqual(resumed[-3:], ["resume", "thread-1", "-"])
        self.assertEqual(resumed[resumed.index("--output-last-message") + 1], "/r/corrected.json")
        profile = replace(profiles.resolve("astra-supervise"), backend="claude",
                          model="claude-opus-5", reasoning_effort="high")
        claude = backend.review_command(profile, Path("/r/out.json"), Path("/r/t.json"), "ENV")
        self.assertEqual(claude[2:4], ["exec", "--model"])
        again = backend.resume_command(claude, SESSION, Path("/r/corrected.json"))
        self.assertEqual(again[-3:], ["--resume", SESSION, "-"])
        self.assertEqual(again[again.index("--output") + 1], "/r/corrected.json")
        self.assertIsNone(backend.resume_command(again, SESSION, Path("/r/x")))
        self.assertIsNone(backend.resume_command(["other", "exec", "-"], "t", Path("/r/x")))

    def test_codex_correction_argv_is_unchanged_and_claude_uses_no_tools(self):
        paths = {"result": Path("/a/result.json"), "thread": Path("/a/thread.json")}
        job = {"model": "gpt-6-astra", "reasoning_effort": "low",
               "runtime": {"backend": "codex"}}
        self.assertEqual(backend.correction_command(job, paths, "t", "ENV"), (
            "codex", "exec", "--model", "gpt-6-astra", "--sandbox", "read-only", "--skip-git-repo-check",
            "--ignore-user-config", "--config", "features.goals=true", "--config", "model_reasoning_effort=low",
            "--config", "sandbox_workspace_write.network_access=false", "--config",
            "shell_environment_policy.inherit=none", "--config", "ENV", "--output-last-message",
            "/a/result.json", "--color", "never", "resume", "t", "-"))
        claude = backend.correction_command({**job, "model": "claude-opus-5", "reasoning_effort": "high",
                                             "runtime": {"backend": "claude"}}, paths, SESSION, "ENV")
        self.assertIn("--no-tools", claude)
        self.assertIn("--clear-goal", claude)
        self.assertEqual(claude[-3:], ("--resume", SESSION, "-"))
        self.assertEqual(backend.editor_agent({"runtime": {"backend": "claude"}}), backend.CLAUDE_AGENT)
        self.assertEqual(backend.editor_agent({"runtime": {"backend": "codex"}}), backend.CODEX_AGENT)
        with self.assertRaisesRegex(ValueError, "explicit backend"):
            backend.editor_agent({"execution": {"backend": "claude"}})


class StreamTests(unittest.TestCase):
    def test_only_graded_goal_verdicts_count(self):
        installed = {"type": "attachment", "attachment": {"type": "goal_status", "met": False, "sentinel": True}}
        rejected = {"type": "user", "message": {"content": "Stop hook feedback:\n[goal]: checks still fail"}}
        met = {"type": "attachment", "attachment": {"type": "goal_status", "met": True, "reason": "done"}}
        failed = {"type": "attachment", "attachment": {"type": "goal_status", "met": False, "failed": True}}
        self.assertEqual(backend.goal_status([installed])["status"], "unverified")
        self.assertEqual(backend.goal_status([installed, rejected]), {"status": "active", "reason": "checks still fail"})
        self.assertEqual(backend.goal_status([installed, rejected, met])["status"], "complete")
        self.assertEqual(backend.goal_status([met, rejected])["status"], "active")
        self.assertEqual(backend.goal_status([failed])["status"], "blocked")

    def test_usage_limits_and_throttling_are_capacity_not_model_failure(self):
        limit = [{"type": "rate_limit_event", "rate_limit_info": {"resetsAt": 1800000000}},
                 {"type": "result", "subtype": "success", "is_error": True,
                  "result": "You've hit your usage limit. Try again at 3am."}]
        self.assertEqual(backend.capacity(limit), {"kind": "usage-limit", "resets_at": 1800000000,
                                                   "message": "You've hit your usage limit. Try again at 3am."})
        throttled = [{"type": "result", "subtype": "error_during_execution", "is_error": True, "result": "",
                      "errors": ["Server is temporarily limiting requests"]}]
        self.assertEqual(backend.capacity(throttled)["kind"], "throttled")
        overloaded = [{"type": "result", "subtype": "error_during_execution", "is_error": True, "result": "",
                       "errors": [], "api_error_status": 529}]
        self.assertEqual(backend.capacity(overloaded)["kind"], "throttled")
        self.assertIsNone(backend.capacity([{"type": "result", "subtype": "error_max_turns", "is_error": True,
                                             "result": "", "errors": ["max turns"]}]))
        self.assertEqual(backend.capacity([], "You've hit your usage limit")["kind"], "usage-limit")

    def test_init_event_must_prove_isolating_flags(self):
        tools = ("Bash", "Read")
        self.assertEqual(backend.isolation_errors(init(), model="claude-opus-5", tools=tools,
                                                  permission_mode="acceptEdits"), [])
        self.assertEqual(backend.isolation_errors(init(model="claude-haiku-4-5-20251001"), model="claude-haiku-4-5",
                                                  tools=tools, permission_mode="acceptEdits"), [])
        errors = backend.isolation_errors(init(tools=("Bash", "WebFetch"), mode="bypassPermissions",
                                               mcp_servers=[{"name": "x"}], plugins=[{"name": "p"}]),
                                          model="claude-sonnet-5", tools=tools, permission_mode="acceptEdits")
        self.assertEqual(len(errors), 5)
        self.assertEqual(backend.isolation_errors(init(apiKeySource="ANTHROPIC_API_KEY"), model="claude-opus-5",
                                                  tools=tools, permission_mode="acceptEdits"),
                         ["authenticated with an API key (ANTHROPIC_API_KEY), not the subscription"])
        self.assertEqual(backend.isolation_errors(init(apiKeySource="none"), model="claude-opus-5",
                                                  tools=tools, permission_mode="acceptEdits"), [])

    def test_supervisor_turn_usage_is_codex_shaped_with_reported_cost(self):
        value = backend.turn_usage({"modelUsage": {**model_usage("claude-opus-5"), **model_usage("claude-haiku-4-5", cost=0.01)},
                                    "total_cost_usd": 0.26})
        self.assertEqual(value["input_tokens"], 260)
        self.assertEqual(value["cached_input_tokens"], 200)
        self.assertEqual(value["total_cost_usd"], 0.26)
        self.assertIsNone(backend.turn_usage({"modelUsage": {}}))


class CapacityHoldTests(unittest.TestCase):
    def test_only_usage_limits_hold_the_host_until_reset(self):
        with tempfile.TemporaryDirectory() as root, \
                patch.dict(os.environ, {"VIZIER_CLAUDE_CAPACITY_HOLD": str(Path(root) / "hold.json")}):
            self.assertIsNone(backend.capacity_hold())
            self.assertIsNone(backend.record_capacity_hold({"kind": "throttled", "message": "x"}, now=100))
            self.assertIsNone(backend.capacity_hold(now=100))
            value = backend.record_capacity_hold({"kind": "usage-limit", "message": "m", "resets_at": 1000}, now=100)
            self.assertEqual(value["until"], 1120)
            self.assertEqual(backend.capacity_hold(now=500)["until"], 1120)
            self.assertIsNone(backend.capacity_hold(now=1200))
            fallback = backend.record_capacity_hold({"kind": "usage-limit", "message": "m", "resets_at": None}, now=1200)
            self.assertEqual(fallback["until"], 1200 + backend.CAPACITY_FALLBACK_SECONDS)


class ClaudeUsageTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)

    def tearDown(self):
        self.temporary.cleanup()

    def write(self, *events):
        path = self.root / backend.EVENTS
        path.write_text("".join(json.dumps(event) + "\n" for event in events))
        (self.root / "thread.json").write_text(json.dumps({"thread_id": SESSION, "backend": "claude",
                                                           "events": backend.EVENTS, "reasoning_effort": "high"}))
        return path

    def test_sums_processes_from_their_last_results_and_labels_helpers(self):
        self.write(
            {"type": "vizier.invocation", "session_id": SESSION},
            init(), assistant("m1"), assistant("m1"), assistant("m2"),
            {"type": "result", "subtype": "success", "session_id": SESSION, "total_cost_usd": 1.0,
             "modelUsage": {**model_usage("claude-opus-5", cost=0.9), **model_usage("claude-haiku-4-5-20251001", cost=0.1)}},
            {"type": "vizier.invocation", "session_id": SESSION},
            init(), assistant("m3"),
            {"type": "result", "subtype": "success", "session_id": SESSION,
             "modelUsage": model_usage("claude-opus-5", cost=0.5)},
        )
        value = usage.collect(self.root)
        self.assertEqual(value["status"], "recorded")
        self.assertEqual(value["source"], "claude-stream")
        self.assertTrue(usage.valid_source(value))
        self.assertAlmostEqual(value["estimated_usd"], 1.5)
        self.assertEqual(value["input_tokens"], 3 * 130)
        self.assertEqual(value["cached_input_tokens"], 300)
        self.assertEqual(value["reasoning_output_tokens"], 15)
        models = {(m["model"], m["reasoning_effort"]): m for m in value["models"]}
        self.assertEqual(models[("claude-opus-5", "high")]["requests"], 3)
        self.assertEqual(models[("claude-haiku-4-5-20251001", "auxiliary")]["requests"], 0)
        self.assertIsNotNone(usage.counts(value))
        self.assertTrue(usage.trusted_models(value))

    def test_running_process_is_estimated_partial_and_unknown_split_is_unpriced(self):
        running = assistant("m1")
        unknown = assistant("m2")
        del unknown["message"]["usage"]["cache_creation"]
        self.write(init(), running, unknown)
        value = usage.collect(self.root)
        self.assertEqual(value["status"], "partial")
        self.assertEqual(value["unpriced_requests"], 1)
        expected = (10 * 5 + 100 * 0.5 + 20 * 10 + 30 * 25) / 1_000_000
        self.assertAlmostEqual(value["estimated_usd"], expected)

    def test_foreign_session_and_invalid_usage_models_are_rejected(self):
        self.write(init(), {**assistant("m1"), "session_id": "00000000-0000-4000-8000-0000000000ff"})
        self.assertIsNone(usage.collect(self.root))
        with self.assertRaises(ValueError):
            usage.parse_claude_events(self.root / backend.EVENTS, SESSION, "high")
        value = {"source": "claude-stream", "models": [{"model": "claude-sonnet-4-6", "reasoning_effort": "high"}]}
        self.assertTrue(usage.trusted_models(value), "deployment-selected primary models are accepted")
        value["models"] = [{"model": "claude-opus-5", "reasoning_effort": "invalid"}]
        self.assertFalse(usage.trusted_models(value))
        value["models"] = [{"model": "claude-opus-5", "reasoning_effort": "auxiliary"}]
        self.assertFalse(usage.trusted_models(value))
        value["models"] = [{"model": "claude-haiku-4-5", "reasoning_effort": "auxiliary"}]
        self.assertFalse(usage.trusted_models(value), "a helper alone is not trusted model work")

    def test_thread_events_name_cannot_escape_the_attempt_directory(self):
        (self.root / "thread.json").write_text(json.dumps({"thread_id": SESSION, "backend": "claude",
                                                           "events": "../elsewhere.jsonl"}))
        self.assertIsNone(usage.collect(self.root))


class SandboxPolicyTests(unittest.TestCase):
    def test_read_only_denies_the_working_tree_and_hides_credentials(self):
        with tempfile.TemporaryDirectory() as home, patch.dict(os.environ, {"HOME": home}):
            (Path(home) / ".vizier").mkdir()
            (Path(home) / ".vizier" / "collection-admin-token").write_text("secret")
            (Path(home) / ".vizier" / "attempts").mkdir()
            cwd = Path(home) / "work"
            cwd.mkdir()
            policy = sandbox.claude_policy(cwd, "read-only")
        self.assertEqual(policy["filesystem"]["allowWrite"], [])
        self.assertEqual(policy["filesystem"]["denyWrite"], [str(cwd.resolve())])
        self.assertIn(str(Path(home) / ".vizier" / "collection-admin-token"), policy["filesystem"]["denyRead"])
        self.assertNotIn(str(Path(home) / ".vizier"), policy["filesystem"]["denyRead"])
        self.assertIn(str(Path(home) / ".ssh"), policy["filesystem"]["denyRead"])
        self.assertEqual(policy["network"], {"allowedDomains": [], "deniedDomains": []})

    def test_workspace_write_matches_codex_roots(self):
        with tempfile.TemporaryDirectory() as root:
            policy = sandbox.claude_policy(Path(root), "workspace-write")
        allow = policy["filesystem"]["allowWrite"]
        self.assertEqual(allow[0], str(Path(root).resolve()))
        self.assertIn(str(Path("/tmp").resolve()), allow)
        self.assertEqual(policy["filesystem"]["denyWrite"], [])

    def test_settings_use_only_schema_checked_keys(self):
        # -p silently ignores settings that fail validation, which would drop
        # the sandbox. Adding a key here must be checked against the CLI first.
        with tempfile.TemporaryDirectory() as root:
            value = sandbox.claude_settings(Path(root), "workspace-write")
        self.assertEqual(set(value), {"sandbox", "env"})
        self.assertEqual(set(value["sandbox"]), {"enabled", "failIfUnavailable", "autoAllowBashIfSandboxed",
                                                 "allowUnsandboxedCommands", "excludedCommands", "network", "filesystem"})
        self.assertEqual(set(value["sandbox"]["network"]), {"allowedDomains", "deniedDomains", "strictAllowlist"})
        self.assertEqual(set(value["sandbox"]["filesystem"]), {"allowWrite", "denyWrite", "denyRead"})
        self.assertIs(value["sandbox"]["failIfUnavailable"], True)
        self.assertIs(value["sandbox"]["allowUnsandboxedCommands"], False)

    def test_claude_preflight_fails_closed_without_the_runtime(self):
        with tempfile.TemporaryDirectory() as root, patch.dict(os.environ, {"VIZIER_SRT_PATH": ""}), \
                patch.object(sandbox.shutil, "which", return_value=None):
            with self.assertRaises(sandbox.OperationalFailure):
                sandbox.require_sandbox(Path(root), "read-only", backend="claude")

    def test_claude_preflight_requires_the_probe_success_line(self):
        with tempfile.TemporaryDirectory() as root:
            fake = Path(root) / "srt"
            fake.write_text("#!/bin/sh\necho 'escape allowed'\n")
            fake.chmod(0o700)
            with patch.dict(os.environ, {"VIZIER_SRT_PATH": str(fake)}):
                with self.assertRaises(sandbox.OperationalFailure):
                    sandbox.require_sandbox(Path(root), "read-only", backend="claude")
            fake.write_text("#!/bin/sh\necho vizier-sandbox-ok\n")
            with patch.dict(os.environ, {"VIZIER_SRT_PATH": str(fake)}):
                self.assertEqual(sandbox.require_sandbox(Path(root), "read-only", backend="claude")["backend"], "claude")




class TerminalFenceTests(unittest.TestCase):
    """A fenced terminal result must not cost the one format correction."""

    def test_only_a_fence_around_valid_json_is_unwrapped(self):
        body = '{"decision": "repair", "summary": "s"}'
        for text in (f"```json\n{body}\n```", f"```\n{body}\n```", f"  ```JSON\n{body}```  "):
            self.assertEqual(json.loads(backend.unfenced(text)), json.loads(body))
        for text in (body, f"Here it is:\n```json\n{body}\n```", "```\nnot json\n```", "```json\n{\n```", ""):
            self.assertEqual(backend.unfenced(text), text)


class GatewayBackendTests(unittest.TestCase):
    """The OpenRouter backend is the Codex harness with an explicit provider.

    Every Codex launch passes --ignore-user-config, which discards the
    config.toml that would otherwise name the gateway. Without the injected
    provider the run silently falls back to api.openai.com and 401s, so the
    provider arguments are contract, not convenience.
    """

    def setUp(self):
        self.root = tempfile.TemporaryDirectory()
        self.addCleanup(self.root.cleanup)
        self.home = Path(self.root.name) / "home"
        self.home.mkdir()
        self.key = Path(self.root.name) / "gateway-key"
        self.key.write_text("secret-key-value\n")
        self.environ = {
            "VIZIER_CARD_AGENT_GATEWAY_HOME": str(self.home),
            "VIZIER_CARD_AGENT_GATEWAY_KEY_FILE": str(self.key),
        }

    def arguments(self, **overrides):
        with patch.dict(os.environ, {**self.environ, **overrides}):
            return backend.gateway_arguments()

    def test_gateway_provider_is_named_explicitly(self):
        arguments = self.arguments()
        self.assertEqual(arguments[0], "--config")
        self.assertEqual(arguments[1], 'model_provider="openrouter"')
        table = arguments[3]
        self.assertIn("model_providers.openrouter=", table)
        self.assertIn('base_url="https://openrouter.ai/api/v1"', table)
        self.assertIn('wire_api="responses"', table)

    def test_credentials_are_read_from_a_file_never_inlined(self):
        table = self.arguments()[3]
        self.assertIn(f'args=["{self.key}"]', table)
        self.assertIn('command="cat"', table)
        self.assertNotIn(self.key.read_text().strip(), table)
        self.assertNotIn("OPENROUTER_API_KEY", table)

    def test_the_key_value_never_enters_the_model_environment(self):
        self.assertNotIn("OPENROUTER_API_KEY", backend.PASSTHROUGH_ENVIRONMENT)
        self.assertIn("VIZIER_CARD_AGENT_GATEWAY_KEY_FILE", backend.PASSTHROUGH_ENVIRONMENT)

    def test_missing_or_unsafe_configuration_is_refused(self):
        for name in ("VIZIER_CARD_AGENT_GATEWAY_HOME", "VIZIER_CARD_AGENT_GATEWAY_KEY_FILE"):
            with self.subTest(missing=name):
                environ = {key: value for key, value in self.environ.items() if key != name}
                with patch.dict(os.environ, environ, clear=True):
                    with self.assertRaisesRegex(ValueError, "requires"):
                        backend.gateway_arguments()
        with self.assertRaisesRegex(ValueError, "absolute non-symlink"):
            self.arguments(VIZIER_CARD_AGENT_GATEWAY_HOME="relative/home")
        with self.assertRaisesRegex(ValueError, "https"):
            self.arguments(VIZIER_CARD_AGENT_GATEWAY_BASE_URL="http://insecure.example/v1")

    def test_only_the_gateway_backend_gains_provider_arguments(self):
        with patch.dict(os.environ, self.environ):
            self.assertEqual(backend.gateway_arguments_for("codex"), [])
            self.assertEqual(backend.gateway_arguments_for("claude"), [])
            self.assertTrue(backend.gateway_arguments_for("openrouter"))

    def test_codex_argv_is_unchanged_for_the_native_backend(self):
        profile = profiles.PROFILES["astra-review"]
        with patch.dict(os.environ, self.environ):
            self.assertEqual(
                backend.review_command(profile, Path("/r/out.json"), Path("/r/t.json"), "ENV"),
                ["codex", "exec", "--model", "gpt-6-astra", "--config", "model_reasoning_effort=low",
                 "--sandbox", "read-only", "--ignore-user-config", "--skip-git-repo-check",
                 "--config", "shell_environment_policy.inherit=none", "--config", "ENV",
                 "--output-last-message", "/r/out.json", "--color", "never", "-"])

    def test_gateway_review_argv_carries_the_provider_before_the_output_flag(self):
        profile = replace(profiles.PROFILES["astra-review"], backend="openrouter",
                          model="~deepseek/deepseek-flash-latest")
        with patch.dict(os.environ, self.environ):
            command = backend.review_command(profile, Path("/r/out.json"), Path("/r/t.json"), "ENV")
        self.assertIn('model_provider="openrouter"', command)
        self.assertLess(command.index('model_provider="openrouter"'),
                        command.index("--output-last-message"))
        self.assertEqual(command[-3:], ["--color", "never", "-"])

    def test_resume_keeps_the_gateway_provider(self):
        profile = replace(profiles.PROFILES["astra-review"], backend="openrouter",
                          model="~deepseek/deepseek-flash-latest")
        with patch.dict(os.environ, self.environ):
            command = backend.review_command(profile, Path("/r/out.json"), Path("/r/t.json"), "ENV")
            resumed = backend.resume_command(command, "thread-9", Path("/r/corrected.json"))
        self.assertIn('model_provider="openrouter"', resumed)
        self.assertEqual(resumed[-3:], ["resume", "thread-9", "-"])
        self.assertEqual(resumed[resumed.index("--output-last-message") + 1], "/r/corrected.json")

    def test_gateway_correction_keeps_the_provider(self):
        paths = {"result": Path("/a/result.json"), "thread": Path("/a/thread.json")}
        job = {"model": "~deepseek/deepseek-flash-latest", "reasoning_effort": "high",
               "runtime": {"backend": "openrouter"}}
        with patch.dict(os.environ, self.environ):
            command = backend.correction_command(job, paths, "t", "ENV")
        self.assertIn('model_provider="openrouter"', command)
        self.assertEqual(command[-3:], ("resume", "t", "-"))

    def test_gateway_backend_uses_the_codex_editor_wrapper(self):
        self.assertEqual(backend.editor_agent({"runtime": {"backend": "openrouter"}}),
                         backend.CODEX_AGENT)
        self.assertEqual(backend.editor_agent({"runtime": {"backend": "codex"}}), backend.CODEX_AGENT)
        self.assertEqual(backend.editor_agent({"runtime": {"backend": "claude"}}), backend.CLAUDE_AGENT)


if __name__ == "__main__":
    unittest.main()


class GatewayChannelTests(unittest.TestCase):
    """Capacity is keyed by credential channel, never by backend name.

    An exhausted Anthropic subscription must not hold a lane that spends
    OpenRouter credit. Keying on the name did exactly that, which is the same
    name-versus-credential confusion that parked the packet backlog.
    """

    def setUp(self):
        self.root = tempfile.TemporaryDirectory()
        self.addCleanup(self.root.cleanup)
        self.environ = {
            "VIZIER_CLAUDE_CAPACITY_HOLD": str(Path(self.root.name) / "anthropic.json"),
            "VIZIER_OPENAI_CAPACITY_HOLD": str(Path(self.root.name) / "openai.json"),
            "VIZIER_OPENROUTER_CAPACITY_HOLD": str(Path(self.root.name) / "openrouter.json"),
        }

    def test_channels_keep_independent_holds(self):
        with patch.dict(os.environ, self.environ):
            self.assertIsNone(backend.record_capacity_hold({"kind": "throttled"}, "anthropic"))
            self.assertIsNone(backend.capacity_hold("openrouter"))
            recorded = backend.record_capacity_hold(
                {"kind": "usage-limit", "message": "weekly", "resets_at": 10_000}, "anthropic", now=100)
            self.assertEqual(recorded["channel"], "anthropic")
            self.assertIsNotNone(backend.capacity_hold("anthropic", now=500))
            self.assertIsNone(backend.capacity_hold("openrouter", now=500))

    def test_the_anthropic_hold_leaves_both_gateway_lanes_runnable(self):
        with patch.dict(os.environ, self.environ):
            backend.record_capacity_hold(
                {"kind": "usage-limit", "message": "weekly", "resets_at": 10_000}, "anthropic", now=100)
            held = {name: backend.capacity_hold(profiles.credential_channel(name), now=500)
                    for name in profiles.BACKENDS}
        self.assertIsNotNone(held["claude"])
        self.assertIsNone(held["claude-openrouter"])
        self.assertIsNone(held["openrouter"])
        self.assertIsNone(held["codex"])

    def test_a_gateway_hold_reaches_both_gateway_lanes_and_no_other(self):
        with patch.dict(os.environ, self.environ):
            backend.record_capacity_hold(
                {"kind": "usage-limit", "message": "gateway", "resets_at": 10_000}, "openrouter", now=100)
            held = {name: backend.capacity_hold(profiles.credential_channel(name), now=500)
                    for name in profiles.BACKENDS}
        self.assertIsNotNone(held["openrouter"])
        self.assertIsNotNone(held["claude-openrouter"])
        self.assertIsNone(held["claude"])
        self.assertIsNone(held["codex"])

    def test_the_historical_hold_path_and_override_are_unchanged(self):
        """Existing deployments keep the file and variable they already set."""
        with patch.dict(os.environ, {"VIZIER_CLAUDE_CAPACITY_HOLD": "/tmp/legacy-hold.json"}):
            self.assertEqual(str(backend.capacity_hold_path("anthropic")), "/tmp/legacy-hold.json")
        self.assertEqual(backend.capacity_hold_path("anthropic").name, "claude-capacity-hold.json")
        self.assertEqual(backend.capacity_hold_path("openrouter").name, "openrouter-capacity-hold.json")
