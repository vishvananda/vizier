from contextlib import closing
import importlib.util
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from card_agent_usage import parse_rollout, collect, estimate, counts
import card_agent_usage as usage
from card_agent_dashboard import summarize
from card_agent_dashboard_read import read
from test_card_agent_dashboard import snapshot
from test_card_agent_store import seed_job
import card_agent_store as store

spec = importlib.util.spec_from_file_location("usage_cli", SCRIPTS / "card-agent-usage.py")
cli = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cli)
THREAD = "00000000-0000-4000-8000-000000000001"


def token_event(value):
    return {"type": "event_msg", "payload": {"type": "token_count", "info": {
        "last_token_usage": value, "total_token_usage": value}}}


def write_rollout(path, value):
    rows = [{"type": "session_meta", "payload": {"id": THREAD}},
            {"type": "turn_context", "payload": {"model": "gpt-6-astra", "effort": "xhigh"}},
            token_event(value), token_event(value)]
    path.write_text("\n".join(json.dumps(e) for e in rows) + '\n{"unfinished":')


class UsageTests(unittest.TestCase):
    def test_fresh_foundation_review_cost_is_split_across_its_source_cards(self):
        data = snapshot()
        review = {**data["tables"]["jobs"][0], "id": "foundation-review", "kind": "supervisor",
                  "cards": [], "cost_source_job_ids": ["batch", "batch", "missing"]}
        data["tables"]["jobs"].append(review)
        usage = dict(status="recorded", estimated_usd=8, input_tokens=1000, output_tokens=100,
                     models=[dict(model="gpt-6-astra", estimated_usd=8, input_tokens=1000, output_tokens=100)])
        data["tables"]["attempts"].append({**data["tables"]["attempts"][0], "id": "review-attempt",
            "job_id": "foundation-review", "execution": {"model": "gpt-6-astra", "usage": usage}})
        result = summarize(data)
        self.assertEqual(result["cost"]["estimated_usd"], 8)
        self.assertIsNone(result["cost"]["unallocated"]["estimated_usd"])
        self.assertEqual([card["cost"]["estimated_usd"] for card in result["cards"]], [4, 4])
        self.assertEqual(next(job for job in result["jobs"] if job["id"] == "foundation-review")["cost_card_ids"], ["one", "two"])

    def test_foundation_cost_export_exposes_source_id_without_review_payload(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            with closing(sqlite3.connect(database)) as db, db:
                db.execute("CREATE TABLE jobs(id TEXT,job_json TEXT)")
                for label, fields in (("foundation-context", {"source_id": "original-source"}),
                                      ("retirement-context", {"source_job_ids": ["original-source"]})):
                    db.execute("INSERT INTO jobs VALUES(?,?)", (label, json.dumps({"job_kind": "supervisor",
                        "evidence": [{"label": label, "content": json.dumps({
                            **fields, "private_detail": "not-for-browser"})}]})))
            exported = read(database)
            self.assertEqual([row["cost_source_job_ids"] for row in exported["tables"]["jobs"]], [["original-source"]] * 2)
            self.assertNotIn("not-for-browser", json.dumps(exported))

    def test_supervisor_failure_preserves_usage_and_execution_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed_job(database)
            state = {"stage": "running", "usage": {"estimated_usd": 1.25},
                     "model": "gpt-5.6-luna", "thread_id": THREAD}
            with closing(store.connect(database)) as db, db:
                job_id = db.execute("SELECT id FROM jobs LIMIT 1").fetchone()[0]
                stage = sorted(store.LIVE_ATTEMPT_STATES)[0]
                db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at) VALUES('a',?,1,'parsed-consumer',?,'worker',?,?,'start','update')",
                           (job_id, stage, "a" * 40, json.dumps(state)))
                store.fail_attempt_if_live(db, "a", "canary stopped")
                after = json.loads(db.execute("SELECT state_json FROM attempts WHERE id='a'").fetchone()[0])
                self.assertEqual(after, dict(state, schema_version=1, stage="executor-failed", reason="canary stopped"))

    def test_cache_write_and_reasoning_are_not_double_charged(self):
        value = counts(dict(input_tokens=1000000, cached_input_tokens=400000,
                            cache_write_input_tokens=200000, output_tokens=100000,
                            reasoning_output_tokens=80000))
        self.assertAlmostEqual(estimate(value, "gpt-6-astra"), 11.9)
        self.assertAlmostEqual(estimate(value, "gpt-6-astra", True), 21.3)
        self.assertIsNone(estimate(value, "unknown-model"))

    def test_gpt_6_1_sol_is_priced_at_the_owner_rates(self):
        """2026-09-29: GPT-6.1 Sol is $2 in, $10 out and $0.10 for cache reads; a write keeps the 1.25x ratio."""
        value = counts(dict(input_tokens=1000000, cached_input_tokens=400000,
                            cache_write_input_tokens=200000, output_tokens=100000,
                            reasoning_output_tokens=80000))
        self.assertAlmostEqual(estimate(value, "gpt-6.1-sol"), 0.8 + 0.04 + 0.5 + 1.0)
        self.assertEqual(usage.RATES["gpt-6-sol"], (2, .20, 2.50, 10))   # the prior model's row never changes

    def test_gpt6_and_opus_5_5_are_priced_and_old_receipts_stay_valid(self):
        """2026-09-22: GPT-6 Sol and Luna cost half of GPT-5.6 in and out; Claude Opus 5.5 is $4 in, $20 out."""
        value = counts(dict(input_tokens=1000000, cached_input_tokens=400000,
                            cache_write_input_tokens=200000, output_tokens=100000,
                            reasoning_output_tokens=80000))
        # 400k ordinary input, 400k cache reads, 200k cache writes and 100k output.
        self.assertAlmostEqual(estimate(value, "gpt-6-sol"), 0.8 + 0.08 + 0.5 + 1.0)
        self.assertAlmostEqual(estimate(value, "gpt-6-sol") * 2, estimate(value, "gpt-5.6-sol"))
        self.assertAlmostEqual(estimate(value, "gpt-6-luna"), 0.04 + 0.004 + 0.025 + 0.05)
        split = {"cache_creation": {"ephemeral_5m_input_tokens": 150000, "ephemeral_1h_input_tokens": 50000}}
        self.assertAlmostEqual(usage.claude_estimate(value, split, "claude-opus-5-5"),
                               1.6 + 0.08 + 0.75 + 0.4 + 2.0)
        # New rows leave the price version alone: receipts carry it, and a bump would orphan every retained one.
        self.assertTrue(usage.valid_source({"source": "codex-rollout", "price_version": "openai-standard-2026-09-07",
                                            "price_source": usage.PRICE_SOURCE, "basis": usage.CODEX_BASIS}))
        self.assertTrue(usage.valid_source({"source": usage.CLAUDE_SOURCE,
                                            "price_version": "anthropic-standard-2026-09-10",
                                            "price_source": usage.CLAUDE_PRICE_SOURCE, "basis": usage.CLAUDE_BASIS}))

    def test_repeated_notifications_and_torn_tail_keep_one_charge(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rollout.jsonl"
            write_rollout(path, dict(input_tokens=1000, cached_input_tokens=800,
                                    output_tokens=100, reasoning_output_tokens=80))
            usage = parse_rollout(path, THREAD)
            self.assertEqual(usage["input_tokens"], 1000)
            self.assertAlmostEqual(usage["estimated_usd"], .0078)
            self.assertEqual(usage["status"], "recorded")
            self.assertNotIn("rollout.jsonl", json.dumps(usage))
            with self.assertRaisesRegex(ValueError, "another thread"):
                parse_rollout(path, "another")

    def test_a_notification_covering_several_requests_is_priced_and_marked_partial(self):
        """Reporting nothing for the merged ones dropped a fifth of real spend on 2026-09-20/21."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rollout.jsonl"
            write_rollout(path, dict(input_tokens=1000, output_tokens=100))
            event = token_event(dict(input_tokens=5000, output_tokens=500))
            event["payload"]["info"]["last_token_usage"] = dict(input_tokens=2000, output_tokens=200)
            with path.open("a") as output:
                output.write("\n" + json.dumps(event))
            usage = parse_rollout(path, THREAD)
            self.assertEqual(usage["input_tokens"], 5000)
            # The first delta is one exact request; the second covers several and is priced at the same bands.
            self.assertAlmostEqual(usage["estimated_usd"], .015 + .06)
            self.assertEqual(usage["status"], "partial")     # the total is an estimate, and says so
            self.assertEqual(usage["unpriced_requests"], 0)  # nothing was left without a price

    def test_usage_recorded_before_the_model_is_named_belongs_to_that_model(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rollout.jsonl"
            early = token_event(dict(input_tokens=1000, output_tokens=100))
            rows = [{"type": "session_meta", "payload": {"id": THREAD}}, early,
                    {"type": "turn_context", "payload": {"model": "gpt-6-astra", "effort": "xhigh"}},
                    token_event(dict(input_tokens=2000, output_tokens=200))]
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
            usage = parse_rollout(path, THREAD)
            self.assertEqual([model["model"] for model in usage["models"]], ["gpt-6-astra"])
            self.assertEqual(usage["input_tokens"], 2000)
            self.assertAlmostEqual(usage["estimated_usd"], .03)   # both deltas, at the model it named
            self.assertEqual(usage["unpriced_requests"], 0)

    def test_a_rollout_that_never_names_a_model_still_prices_nothing(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rollout.jsonl"
            rows = [{"type": "session_meta", "payload": {"id": THREAD}},
                    token_event(dict(input_tokens=1000, output_tokens=100))]
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
            usage = parse_rollout(path, THREAD)
            self.assertIsNone(usage["models"][0]["model"])
            self.assertEqual(usage["unpriced_requests"], 1)
            self.assertEqual(usage["estimated_usd"], 0)
            self.assertEqual(usage["input_tokens"], 1000)

    def test_a_forked_session_counts_only_its_own_requests(self):
        """A draft continuation's counter starts at its parent's total, which the parent's receipt holds."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rollout.jsonl"
            parent = dict(input_tokens=68_000_000, cached_input_tokens=66_000_000, output_tokens=250_000)
            first = {"type": "event_msg", "payload": {"type": "token_count", "info": {
                "total_token_usage": {**parent, "input_tokens": 68_001_000, "cached_input_tokens": 66_000_800,
                                      "output_tokens": 250_100},
                "last_token_usage": dict(input_tokens=1000, cached_input_tokens=800, output_tokens=100)}}}
            second = {"type": "event_msg", "payload": {"type": "token_count", "info": {
                "total_token_usage": {**parent, "input_tokens": 68_003_000, "cached_input_tokens": 66_002_400,
                                      "output_tokens": 250_300},
                "last_token_usage": dict(input_tokens=2000, cached_input_tokens=1600, output_tokens=200)}}}
            rows = [{"type": "session_meta", "payload": {"id": THREAD, "forked_from_id": "parent"}},
                    {"type": "turn_context", "payload": {"model": "gpt-6-sol", "effort": "high"}}, first, second]
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
            receipt = parse_rollout(path, THREAD)
            self.assertEqual((receipt["input_tokens"], receipt["cached_input_tokens"], receipt["output_tokens"]),
                             (3000, 2400, 300))
            self.assertEqual(receipt["status"], "recorded")
            self.assertAlmostEqual(receipt["estimated_usd"], (600 * 2 + 2400 * .2 + 300 * 10) / 1e6)
            # The same notification before the model is named (as on 2026-09-21) charges nothing to no model.
            rows[1], rows[2] = rows[2], rows[1]
            first["payload"]["info"]["last_token_usage"] = dict(input_tokens=0, output_tokens=0)
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
            receipt = parse_rollout(path, THREAD)
            self.assertEqual([model["model"] for model in receipt["models"]], ["gpt-6-sol"])
            self.assertEqual(receipt["input_tokens"], 2000)
            # An unforked session still counts its first notification in full.
            rows[0] = {"type": "session_meta", "payload": {"id": THREAD}}
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
            self.assertEqual(parse_rollout(path, THREAD)["input_tokens"], 68_003_000)

    def test_failed_and_shared_work_is_split_once_with_overhead_separate(self):
        data = snapshot()
        usage = dict(status="recorded", estimated_usd=8, input_tokens=1000, output_tokens=100,
                     models=[dict(model="gpt-6-astra", estimated_usd=8, input_tokens=1000, output_tokens=100)])
        data["tables"]["attempts"][0]["execution"]["usage"] = usage
        data["tables"]["attempts"].append(dict(data["tables"]["attempts"][0],
            id="retry", stage="agent-failed", execution={"usage": dict(usage, estimated_usd=2)}))
        data["tables"]["attempts"].append(dict(data["tables"]["attempts"][0], id="missing", execution={}))
        overhead = dict(data["tables"]["jobs"][0], id="workflow-review", cards=[], kind="semantic-review")
        data["tables"]["jobs"].append(overhead)
        data["tables"]["attempts"].append(dict(data["tables"]["attempts"][0], id="overhead", job_id="workflow-review"))
        result = summarize(data)
        self.assertEqual(result["cost"]["estimated_usd"], 18)
        self.assertEqual(result["cost"]["unallocated"]["estimated_usd"], 8)
        self.assertEqual(result["cost"]["unknown_attempts"], 1)
        for card in result["cards"]:
            self.assertEqual(card["cost"]["estimated_usd"], 5)
            self.assertEqual(card["cost"]["unknown_attempts"], 1)
        self.assertEqual(summarize(data)["cost"], result["cost"])

    def test_import_is_idempotent_and_preserves_outcomes_and_timing(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            with closing(store.connect(database)) as db, db:
                job_id = db.execute("SELECT id FROM jobs LIMIT 1").fetchone()[0]
                db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at,finished_at) VALUES('a',?,1,'parsed-consumer','candidate','worker',?,'{}','start','update','finish')", (job_id, "a" * 40))
            usage = dict(contract="card-agent-usage-v1", thread_id=THREAD,
                         **counts(dict(input_tokens=100, output_tokens=10)), models=[])
            envelope = dict(contract="card-agent-usage-import-v1", receipts=[dict(attempt_id="a", job_id=job_id, usage=usage)])
            path = root / "receipt.json"
            path.write_text(json.dumps(envelope))
            self.assertEqual(cli.ingest(database, path)["updated_attempts"], 1)
            self.assertEqual(cli.ingest(database, path)["updated_attempts"], 0)
            with closing(store.connect(database)) as db:
                row = db.execute("SELECT stage,started_at,updated_at,finished_at FROM attempts WHERE id='a'").fetchone()
                self.assertEqual(tuple(row), ("candidate", "start", "update", "finish"))

    def test_collect_reads_only_the_assigned_session(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "thread.json").write_text(json.dumps({"thread_id": THREAD}))
            sessions = root / "sessions/2026/09/07"
            sessions.mkdir(parents=True)
            write_rollout(sessions / f"rollout-{THREAD}.jsonl", dict(input_tokens=100, output_tokens=10))
            (sessions / "unrelated.jsonl").write_text("PRIVATE")
            self.assertEqual(collect(root, root / "sessions")["input_tokens"], 100)
