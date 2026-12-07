"""A Codex turn the provider ended holds the channel instead of spending the work's attempts."""

import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_backend as backend
import card_agent_profiles as profiles

RUNNER_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_runner_capacity", Path(__file__).resolve().parents[1] / "card-agent-runner.py")
runner = importlib.util.module_from_spec(RUNNER_SPEC)
RUNNER_SPEC.loader.exec_module(runner)

AT_CAPACITY = '{"type":"turn.failed","error":{"message":"Selected model is at capacity. Please try a different model."}}'
USAGE = "ERROR: You've hit your usage limit. Upgrade to Pro or try again at 8:47 AM."


class CodexCapacityTests(unittest.TestCase):
    def test_both_provider_endings_are_capacity_and_ordinary_failures_are_not(self):
        self.assertEqual(backend.codex_capacity(AT_CAPACITY, now=1000)["resets_at"], 1000 + backend.CODEX_AT_CAPACITY_SECONDS)
        self.assertIsNotNone(backend.codex_capacity(USAGE, now=1000)["resets_at"])
        for text in ("error[E0308]: mismatched types", "", "thread panicked at the capacity of a Vec"):
            self.assertIsNone(backend.codex_capacity(text))

    def test_a_refused_codex_login_holds_the_channel_without_quoting_the_key(self):
        """2026-09-25 22:38: every new Codex session got 401 and five minutes of launches spent their attempts."""
        refused = ("ERROR: unexpected status 401 Unauthorized: Incorrect API key provided: sk-svcac****fvMA. "
                   "You can find your API key at https://platform.openai.com/account/api-keys., "
                   "url: https://chatgpt.com/backend-api/codex/responses")
        limit = backend.codex_capacity(refused, now=1000)
        self.assertEqual(limit, {"kind": "authentication", "resets_at": None,
                                 "message": "Codex login refused: unexpected status 401 Unauthorized"})
        with tempfile.TemporaryDirectory() as directory, mock.patch.dict(
                "os.environ", {"VIZIER_OPENAI_CAPACITY_HOLD": str(Path(directory) / "hold.json")}):
            hold = backend.record_capacity_hold(limit, "openai", now=1000)
            self.assertEqual((hold["kind"], hold["until"]), ("authentication", 1000 + backend.CAPACITY_FALLBACK_SECONDS))
            self.assertNotIn("sk-", (Path(directory) / "hold.json").read_text())
            self.assertIsNotNone(backend.capacity_hold("openai", now=1001))
        self.assertIsNone(backend.codex_capacity("HTTP 401 in a compliance fixture name"))

    def test_a_session_whose_account_was_switched_is_a_refused_login(self):
        """2026-10-13 02:35: Codex auth rotated at 02:14 and an editor that had run 86 minutes ended on its
        token refresh; read as an ordinary failure, its packet parked for the repair supervisor."""
        tail = ("2026-10-13T02:35:13.805298Z ERROR codex_api::endpoint::responses_websocket: failed to connect to "
                "websocket: HTTP error: 401 Unauthorized, url: wss://chatgpt.com/backend-api/codex/responses\n"
                "ERROR: Your access token could not be refreshed because you have since logged out or signed in "
                "to another account. Please sign in again.\ntokens used\n586,551")
        self.assertEqual(backend.codex_capacity(tail, now=1000), {
            "kind": "authentication", "resets_at": None,
            "message": "Codex login refused: websocket: HTTP error: 401 Unauthorized"})
        refresh = tail.split("\n")[1]
        self.assertEqual(backend.codex_capacity(refresh, now=1000)["kind"], "authentication")
        self.assertIsNone(backend.codex_capacity("assert_eq!(response.status(), 401); // HTTP error: 401"))

    def test_an_exhausted_account_that_also_refuses_the_login_holds_until_the_stated_reset(self):
        """2026-09-29 21:37: the tail held both the 401 and the usage limit resetting Oct 3; read as the 401 it
        held the channel for 15 minutes."""
        self.addCleanup(time.tzset)
        self.enterContext(mock.patch.dict("os.environ", {"TZ": "UTC"}))
        time.tzset()
        tail = ("ERROR codex_api::endpoint::responses_websocket: failed to connect to websocket: HTTP error: "
                "401 Unauthorized, unexpected status 401 Unauthorized, code: token_revoke\n"
                "ERROR: You\u2019ve hit your usage limit. Visit https://chatgpt.com/codex/settings/usage to "
                "purchase more credits or try again at Oct 3rd, 2026 4:58 PM.")
        now = 1790717872.0   # 2026-09-29 21:37:52 UTC
        limit = backend.codex_capacity(tail, now=now)
        self.assertEqual((limit["kind"], limit["resets_at"]), ("usage-limit", 1791046680.0))
        # A usage limit with no stated reset still yields to the refused login, as before.
        undated = tail.split("\n")[0] + "\nERROR: You've hit your usage limit."
        self.assertEqual(backend.codex_capacity(undated, now=now)["kind"], "authentication")

    def test_a_later_shorter_finding_never_shortens_an_active_hold(self):
        with tempfile.TemporaryDirectory() as directory, mock.patch.dict(
                "os.environ", {"VIZIER_OPENAI_CAPACITY_HOLD": str(Path(directory) / "hold.json")}):
            long = backend.record_capacity_hold({"kind": "usage-limit", "message": "m", "resets_at": 400_000},
                                                "openai", now=1000)
            refused = {"kind": "authentication", "message": "Codex login refused", "resets_at": None}
            self.assertEqual(backend.record_capacity_hold(refused, "openai", now=1007), long)
            self.assertEqual(backend.capacity_hold("openai", now=1007 + 2 * backend.CAPACITY_FALLBACK_SECONDS),
                             long)
            # A longer finding still extends it, and an expired hold is replaced.
            longer = backend.record_capacity_hold({"kind": "usage-limit", "message": "m", "resets_at": 500_000},
                                                  "openai", now=1010)
            self.assertEqual(longer["until"], 500_000 + backend.CAPACITY_BUFFER_SECONDS)
            fresh = backend.record_capacity_hold(refused, "openai", now=600_000)
            self.assertEqual((fresh["kind"], fresh["until"]),
                             ("authentication", 600_000 + backend.CAPACITY_FALLBACK_SECONDS))

    def test_a_usage_limit_holds_until_the_reset_it_states(self):
        """2026-09-25: the message named a reset 33 hours out, the hold lasted 15 minutes, and every Codex launch
        after it would have failed and parked its packet."""
        self.addCleanup(time.tzset)              # runs after the patch below restores TZ
        self.enterContext(mock.patch.dict("os.environ", {"TZ": "UTC"}))
        time.tzset()
        dated = ("ERROR: You\u2019ve hit your usage limit. Visit https://chatgpt.com/codex/settings/usage to "
                 "purchase more credits or try again at Sep 26th, 2026 6:27 PM.")
        now = 1790328709.9   # 2026-09-25 09:31:49 UTC
        self.assertEqual(backend.codex_capacity(dated, now=now)["resets_at"], 1790447220.0)   # 09-26 18:27 UTC
        clock = backend.codex_capacity(USAGE, now=now)["resets_at"]                          # its next 8:47 AM
        self.assertEqual(time.strftime("%Y-%m-%d %H:%M", time.gmtime(clock)), "2026-09-26 08:47")
        relative = "You've hit your usage limit. Please try again in 3 hours."
        self.assertEqual(backend.codex_capacity(relative, now=now)["resets_at"], now + 3 * 3600)
        self.assertIsNone(backend.codex_capacity("You've hit your usage limit.", now=now)["resets_at"])
        with tempfile.TemporaryDirectory() as directory, mock.patch.dict(
                "os.environ", {"VIZIER_OPENAI_CAPACITY_HOLD": str(Path(directory) / "hold.json")}):
            backend.record_capacity_hold(backend.codex_capacity(dated, now=now), "openai", now=now)
            self.assertIsNotNone(backend.capacity_hold("openai", now=now + 30 * 3600))

    def test_codex_spends_a_held_channel_of_its_own(self):
        self.assertEqual(profiles.credential_channel("codex"), "openai")
        self.assertFalse(profiles.shares_channel("codex", "claude"))
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.dict("os.environ", {"VIZIER_OPENAI_CAPACITY_HOLD": str(Path(directory) / "hold.json")}):
            self.assertIsNone(backend.capacity_hold("openai", now=1000))
            backend.record_capacity_hold(backend.codex_capacity(AT_CAPACITY, now=1000), "openai", now=1000)
            held = backend.capacity_hold("openai", now=1000 + 60)
            self.assertEqual((held["channel"], held["until"]), ("openai", 1000 + backend.CODEX_AT_CAPACITY_SECONDS
                                                                + backend.CAPACITY_BUFFER_SECONDS))
            self.assertIsNone(backend.capacity_hold("openai", now=held["until"] + 1))

    def test_a_session_refused_after_the_shared_login_was_replaced_holds_nothing(self):
        """2026-10-24: a 21:36 `codex login` invalidated the earlier sessions' tokens; each that later died on a
        401 re-armed the openai hold, so no Codex editor launched although new sessions authenticated."""
        stale = ("ERROR codex_api::endpoint::responses_websocket: failed to connect to websocket: HTTP error: 401 "
                 "Unauthorized, url: wss://chatgpt.com/backend-api/codex/responses\n"
                 "Encountered invalidated oauth token for user, failing request")
        limit = backend.codex_capacity(stale, now=1000)
        self.assertEqual(limit["kind"], "authentication")
        job = {"runtime": {"backend": "codex"}}
        with tempfile.TemporaryDirectory() as directory, mock.patch.dict("os.environ", {
                "CODEX_HOME": directory, "VIZIER_OPENAI_CAPACITY_HOLD": str(Path(directory) / "hold.json")}):
            login = Path(directory) / "auth.json"
            login.write_text("{}")
            os.utime(login, (2000, 2000))
            self.assertTrue(backend.codex_login_replaced(limit, 1500))
            runner.record_codex_capacity(job, [stale], launched_at=1500)
            self.assertIsNone(backend.capacity_hold("openai"))
            # The same refusal of a session that loaded the current login is the login's own fault and holds.
            self.assertFalse(backend.codex_login_replaced(limit, 2500))
            runner.record_codex_capacity(job, [stale], launched_at=2500)
            self.assertEqual(backend.capacity_hold("openai")["kind"], "authentication")
        with tempfile.TemporaryDirectory() as directory, mock.patch.dict("os.environ", {"CODEX_HOME": directory}):
            # Capacity is the provider's whatever the login, and a missing login is not a replaced one.
            self.assertFalse(backend.codex_login_replaced(backend.codex_capacity(AT_CAPACITY, now=1000), 0))
            self.assertFalse(backend.codex_login_replaced(limit, 0))
            self.assertFalse(backend.codex_login_replaced(None, 0))


if __name__ == "__main__":
    unittest.main()
