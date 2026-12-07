from __future__ import annotations

from datetime import datetime, timezone
import gzip
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_contract as contract
import card_agent_store as store

GLOBAL_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_global_tests", SCRIPTS / "card_agent_global.py"
)
assert GLOBAL_SPEC is not None and GLOBAL_SPEC.loader is not None
global_queue = importlib.util.module_from_spec(GLOBAL_SPEC)
sys.modules[GLOBAL_SPEC.name] = global_queue
GLOBAL_SPEC.loader.exec_module(global_queue)


class CardAgentGlobalTests(unittest.TestCase):
    def test_selection_fills_safe_slots_before_maximizing_weight(self) -> None:
        jobs = [
            selectable_job("large", 100, ["semantic:x", "semantic:y"]),
            selectable_job("left", 10, ["semantic:x"]),
            selectable_job("right", 10, ["semantic:y"]),
        ]

        selected = global_queue.select_jobs(jobs, 2)

        self.assertEqual(
            {job["job_id"] for job in selected}, {"left", "right"}
        )

    def test_selection_repairs_a_greedy_underfill(self) -> None:
        jobs = [
            selectable_job("block-bc", 100, ["semantic:b", "semantic:c"]),
            selectable_job("block-ac", 99, ["semantic:a", "semantic:c"]),
            selectable_job("block-ab", 98, ["semantic:a", "semantic:b"]),
            selectable_job("a", 3, ["semantic:a"]),
            selectable_job("b", 2, ["semantic:b"]),
            selectable_job("c", 1, ["semantic:c"]),
        ]

        selected = global_queue.select_jobs(jobs, 3)

        self.assertEqual({job["job_id"] for job in selected}, {"a", "b", "c"})

    def test_selection_limits_foundation_and_compiler_slots(self) -> None:
        jobs = [
            selectable_job(
                f"foundation-{index}",
                100 - index,
                [f"semantic:foundation-{index}"],
                job_kind="typed-foundation" if index < 2 else "compiler-cluster",
            )
            for index in range(4)
        ] + [
            selectable_job(
                f"consumer-{index}", 10 - index, [f"oracle:consumer-{index}"]
            )
            for index in range(3)
        ]

        selected = global_queue.select_jobs(jobs, 4)

        self.assertEqual(len(selected), 4)
        self.assertEqual(
            sum(global_queue.is_foundation_job(job) for job in selected), 3
        )

    def test_planner_counts_active_foundation_slots(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            active = implementation_job(
                "DRK", "dark-one", ORACLES[0], "compiler.dark"
            )
            foundation = implementation_job(
                "FEM", "fallen-one", ORACLES[1], "compiler.fallen"
            )
            consumer = implementation_job(
                "HML", "home-one", ORACLES[2], "compiler.home"
            )
            candidate = implementation_job(
                "ICE",
                "ice-one",
                "44444444-4444-4444-8444-444444444444",
                "compiler.other",
            )
            seed_proposals(
                database, root, [active, foundation, consumer, candidate]
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET kind='typed-foundation', status='queued' "
                    "WHERE id=?",
                    (active["job_id"],),
                )
                foundation_value = json.loads(
                    connection.execute(
                        "SELECT job_json FROM jobs WHERE id=?",
                        (foundation["job_id"],),
                    ).fetchone()[0]
                )
                foundation_value["job_kind"] = "compiler-cluster"
                connection.execute(
                    "UPDATE jobs SET kind='compiler-cluster', job_json=? WHERE id=?",
                    (store.canonical_json(foundation_value), foundation["job_id"]),
                )
                second_active = json.loads(
                    connection.execute(
                        "SELECT job_json FROM jobs WHERE id=?",
                        (consumer["job_id"],),
                    ).fetchone()[0]
                )
                second_active["job_kind"] = "compiler-cluster"
                connection.execute(
                    "UPDATE jobs SET kind='compiler-cluster', status='queued', "
                    "job_json=? WHERE id=?",
                    (store.canonical_json(second_active), consumer["job_id"]),
                )
            connection.close()
            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=4,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            self.assertEqual(
                {row["job_id"] for row in report["selected"]},
                {foundation["job_id"], candidate["job_id"]},
            )
            self.assertEqual(
                report["scheduling_policy"]["active_foundation_slots"], 2
            )
            self.assertEqual(
                report["scheduling_policy"]["available_foundation_slots"], 1
            )
            self.assertEqual(report["scheduling_policy"]["selected_foundation_slots"], 1)

    def test_selection_bounds_horizon_by_cards_not_jobs(self) -> None:
        jobs = [
            selectable_job(
                "large", 100, ["semantic:large"], card_count=2
            ),
            selectable_job("small-a", 10, ["semantic:a"]),
            selectable_job("small-b", 9, ["semantic:b"]),
        ]

        selected = global_queue.select_jobs(jobs, 3, card_capacity=2)

        self.assertEqual(
            {job["job_id"] for job in selected}, {"small-a", "small-b"}
        )
        self.assertEqual(sum(len(job["cards"]) for job in selected), 2)

    def test_selection_reserves_fairness_within_maximum_occupancy(self) -> None:
        jobs = [
            selectable_job("new-a", 100, ["semantic:a"], set_code="DRK"),
            selectable_job("new-b", 90, ["semantic:b"], set_code="DRK"),
            selectable_job("old", 1, ["semantic:c"], set_code="FEM"),
        ]

        selected = global_queue.select_jobs(jobs, 2, fairness_set="FEM")

        self.assertEqual(len(selected), 2)
        self.assertIn("old", {job["job_id"] for job in selected})

    def test_fairness_does_not_leave_a_safe_slot_idle(self) -> None:
        jobs = [
            selectable_job("new-a", 100, ["semantic:a"], set_code="DRK"),
            selectable_job("new-b", 90, ["semantic:b"], set_code="DRK"),
            selectable_job(
                "old", 1, ["semantic:a", "semantic:b"], set_code="FEM"
            ),
        ]

        selected = global_queue.select_jobs(jobs, 2, fairness_set="FEM")

        self.assertEqual(
            {job["job_id"] for job in selected}, {"new-a", "new-b"}
        )

    def test_fairness_prefers_oldest_set_outside_completion_leader(self) -> None:
        jobs = [
            fairness_job("leader-old", "DRK", "2026-01-01T00:00:00+00:00", 8.0),
            fairness_job("outside-new", "FEM", "2026-03-01T00:00:00+00:00", 2.0),
            fairness_job("outside-old", "HML", "2026-02-01T00:00:00+00:00", 1.0),
        ]

        selected_set = global_queue.fairness_set_for_jobs(jobs)

        self.assertEqual(selected_set, "HML")

    def test_slot_repair_collapses_equivalent_contention_groups(self) -> None:
        jobs = [
            selectable_job(
                f"group-{group}-{index}",
                100 - index,
                [f"oracle:{group}-{index}", f"semantic:{group}"],
            )
            for group in range(10)
            for index in range(10)
        ]

        selected = global_queue.fill_independent_slots(jobs, 12)

        self.assertIsNone(selected)

    def test_slot_repair_preserves_distinct_capacity_profiles(self) -> None:
        jobs = [
            selectable_job(
                "foundation-two", 73, ["semantic:a"],
                job_kind="typed-foundation", card_count=2,
            ),
            selectable_job(
                "foundation-three", 88, ["semantic:d"],
                job_kind="typed-foundation", card_count=3,
            ),
            selectable_job("consumer-three", 87, [], card_count=3),
            selectable_job(
                "compiler-one", 30, ["semantic:b", "semantic:c", "semantic:e"],
                job_kind="compiler-cluster", card_count=1,
            ),
        ]

        selected = global_queue.select_jobs(jobs, 3, card_capacity=6, foundation_capacity=2)

        self.assertEqual(
            {job["job_id"] for job in selected},
            {"foundation-two", "consumer-three", "compiler-one"},
        )

    def test_inventory_takes_the_importers_playable_paper_printings(self) -> None:
        """A reversible card's identity is on its faces; a digital-only printing is no member."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "cards.jsonl.gz"
            reversible = source_card("TDM", ORACLES[0], "Face", "1", "printing-a")
            del reversible["oracle_id"]
            reversible.update(layout="reversible_card", card_faces=[
                {"oracle_id": ORACLES[0], "name": "Face"}, {"oracle_id": ORACLES[0], "name": "Face"}])
            digital = {**source_card("TDM", ORACLES[1], "Arena Only", "A-2", "printing-b"), "games": ["arena"]}
            with gzip.open(source, "wt", encoding="utf-8") as stream:
                for row in (reversible, digital):
                    stream.write(json.dumps(row) + "\n")
            audit_root = root / "audits"
            write_audit(audit_root, "TDM", [(ORACLES[0], "Face", "unsupported")])

            result = global_queue.import_inventory(root / "queue.sqlite", source, ["TDM"], audit_root,
                                                   root / "support", released_by="2026-08-27")

            self.assertEqual(result["sets"]["TDM"]["cards"], 1)
            connection = store.connect(root / "queue.sqlite")
            self.assertEqual([tuple(row) for row in connection.execute("SELECT oracle_id, name FROM card_identities")],
                             [(ORACLES[0], "Face")])
            connection.close()

    def test_inventory_deduplicates_oracle_identity_across_sets(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "cards.jsonl.gz"
            rows = [
                source_card("DRK", ORACLES[0], "Shared", "1", "printing-a"),
                source_card("FEM", ORACLES[0], "Shared", "2", "printing-b"),
                source_card("HML", ORACLES[1], "Home", "3", "printing-c"),
            ]
            with gzip.open(source, "wt", encoding="utf-8") as stream:
                for row in rows:
                    stream.write(json.dumps(row) + "\n")
            audit_root = root / "audits"
            write_audit(audit_root, "DRK", [(ORACLES[0], "Shared", "parsed")])
            write_audit(audit_root, "FEM", [(ORACLES[0], "Shared", "unsupported")])
            write_audit(audit_root, "HML", [(ORACLES[1], "Home", "unsupported")])
            support_root = root / "support"
            write_support(support_root, "DRK", ORACLES[0], "verified")
            write_support(support_root, "FEM", ORACLES[0], "pending")

            result = global_queue.import_inventory(
                root / "queue.sqlite",
                source,
                ["DRK", "FEM", "HML"],
                audit_root,
                support_root,
            )

            self.assertEqual(set(result["sets"]), {"DRK", "FEM", "HML"})
            self.assertEqual(result["sets"]["DRK"]["implemented"], 1)
            self.assertEqual(result["sets"]["FEM"]["implemented"], 0)
            self.assertIsNone(
                global_queue.global_status(root / "queue.sqlite")["queue"][
                    "lease_authority"
                ]
            )
            connection = store.connect(root / "queue.sqlite")
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM card_identities").fetchone()[0],
                2,
            )
            self.assertEqual(
                connection.execute(
                    "SELECT implementation_status FROM card_identities WHERE oracle_id=?",
                    (ORACLES[0],),
                ).fetchone()[0],
                "verified",
            )
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM card_sets WHERE oracle_id=?", (ORACLES[0],)
                ).fetchone()[0],
                2,
            )
            connection.close()

    def test_planner_selects_conflict_free_jobs_from_three_sets(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            jobs = [
                implementation_job("DRK", "dark-one", ORACLES[0], "compiler.shared"),
                implementation_job("FEM", "fallen-one", ORACLES[1], "compiler.shared"),
                implementation_job("HML", "home-one", ORACLES[2], "compiler.home"),
            ]
            seed_proposals(database, root, jobs)

            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=3,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            selected = {row["job_id"] for row in report["selected"]}
            self.assertEqual(len(selected), 2)
            self.assertIn("hml-parsed-consumer-home-one", selected)
            self.assertEqual(
                len(selected & {"drk-parsed-consumer-dark-one", "fem-parsed-consumer-fallen-one"}),
                1,
            )
            selected_claims = [
                claim for row in report["selected"] for claim in row["claims"]
            ]
            self.assertEqual(len(selected_claims), len(set(selected_claims)))
            self.assertEqual(
                report["scheduling_policy"]["foundation_slot_limit"], 3
            )
            self.assertLessEqual(
                report["scheduling_policy"]["selected_foundation_slots"], 3
            )
            self.assertEqual(
                report["scheduling_policy"]["selected_cards"],
                sum(row["card_count"] for row in report["selected"]),
            )
            self.assertIn("pipeline_obligation_cards", report["horizon"])

    def test_oldest_set_receives_fairness_bonus(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            jobs = [
                implementation_job("DRK", "dark-one", ORACLES[0], "compiler.shared"),
                implementation_job("FEM", "fallen-one", ORACLES[1], "compiler.shared"),
            ]
            seed_proposals(database, root, jobs)
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE job_planning SET available_at=? WHERE job_id=?",
                    (
                        (datetime(2026, 8, 1, tzinfo=timezone.utc)).isoformat(),
                        "fem-parsed-consumer-fallen-one",
                    ),
                )
            connection.close()

            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=1,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            self.assertEqual(
                report["selected"][0]["job_id"], "fem-parsed-consumer-fallen-one"
            )

    def test_owner_reservation_and_horizon_limit_selection(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            jobs = [
                implementation_job("DRK", "dark-one", ORACLES[0], "compiler.dark"),
                implementation_job("FEM", "fallen-one", ORACLES[1], "compiler.fallen"),
            ]
            seed_proposals(database, root, jobs)
            global_queue.reserve_owner(
                database,
                "source-domain:compiler.dark",
                "future-foundation",
                "hold the hot compiler owner",
                None,
            )
            global_queue.set_policy(
                database, horizon_epochs=1, epoch_candidate_limit=1
            )

            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=12,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            self.assertEqual(
                [row["job_id"] for row in report["selected"]],
                ["fem-parsed-consumer-fallen-one"],
            )
            dark = next(
                row
                for row in report["deferred"]
                if row["job_id"] == "drk-parsed-consumer-dark-one"
            )
            self.assertEqual(dark["reason"], "blocked-owner")

    def test_active_multi_card_job_consumes_each_horizon_identity(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            active = append_card(
                implementation_job(
                    "DRK", "dark-one", ORACLES[0], "compiler.dark"
                ),
                "Dark Two",
                "44444444-4444-4444-8444-444444444444",
                "dark-two",
            )
            waiting = implementation_job(
                "FEM", "fallen-one", ORACLES[1], "compiler.fallen"
            )
            seed_proposals(database, root, [active, waiting])
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='queued' WHERE id=?",
                    (active["job_id"],),
                )
            connection.close()
            global_queue.set_policy(
                database, horizon_epochs=1, epoch_candidate_limit=2
            )

            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=12,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            self.assertEqual(report["selected"], [])
            self.assertEqual(report["horizon"]["pipeline_obligations"], 1)
            self.assertEqual(report["horizon"]["pipeline_obligation_cards"], 2)
            self.assertEqual(report["horizon"]["available_cards"], 0)

    def test_blocked_base_consumes_horizon_but_not_an_editor_slot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            blocked = implementation_job(
                "DRK", "dark-one", ORACLES[0], "compiler.dark"
            )
            waiting = implementation_job(
                "FEM", "fallen-one", ORACLES[1], "compiler.fallen"
            )
            seed_proposals(database, root, [blocked, waiting])
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='blocked-base' WHERE id=?",
                    (blocked["job_id"],),
                )
            connection.close()
            global_queue.set_policy(
                database, horizon_epochs=1, epoch_candidate_limit=2
            )

            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=1,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            self.assertEqual(
                [row["job_id"] for row in report["selected"]],
                [waiting["job_id"]],
            )
            self.assertEqual(report["horizon"]["pipeline_obligations"], 1)
            self.assertEqual(report["horizon"]["available_cards"], 1)

    def test_full_editor_pool_is_distinct_from_a_full_horizon(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            active = implementation_job(
                "DRK", "dark-one", ORACLES[0], "compiler.dark"
            )
            waiting = implementation_job(
                "FEM", "fallen-one", ORACLES[1], "compiler.fallen"
            )
            seed_proposals(database, root, [active, waiting])
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='queued' WHERE id=?",
                    (active["job_id"],),
                )
            connection.close()
            global_queue.set_policy(
                database, horizon_epochs=2, epoch_candidate_limit=2
            )

            report = global_queue.plan(
                database,
                root / "plan.json",
                slots=1,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            self.assertEqual(report["selected"], [])
            self.assertEqual(report["horizon"]["available_cards"], 3)
            self.assertEqual(
                report["scheduling_policy"]["available_editor_slots"], 0
            )
            self.assertEqual(report["deferred"][0]["reason"], "editor-slots-full")

    def test_every_retained_claim_blocks_planning_without_consuming_horizon(
        self,
    ) -> None:
        for status in (
            "failed",
            "verification-failed",
            "needs_foundation",
            "needs_review",
            "refused",
        ):
            with (
                self.subTest(status=status),
                tempfile.TemporaryDirectory() as directory,
            ):
                root = Path(directory)
                database = root / "queue.sqlite"
                owner = implementation_job(
                    "DRK", "dark-one", ORACLES[0], "compiler.shared"
                )
                waiting = implementation_job(
                    "FEM", "fallen-one", ORACLES[1], "compiler.shared"
                )
                seed_proposals(database, root, [owner, waiting])
                connection = store.connect(database)
                with connection:
                    connection.execute(
                        "UPDATE jobs SET status=? WHERE id=?",
                        (status, owner["job_id"]),
                    )
                    connection.execute(
                        "INSERT INTO claims(claim_key, job_id, claim_kind) "
                        "VALUES('source-domain:compiler.shared', ?, 'source-domain')",
                        (owner["job_id"],),
                    )
                connection.close()

                report = global_queue.plan(
                    database,
                    root / "plan.json",
                    slots=1,
                    at=datetime(2026, 9, 4, tzinfo=timezone.utc),
                )

                self.assertEqual(report["selected"], [])
                self.assertEqual(
                    report["horizon"]["pipeline_obligation_cards"], 0
                )
                self.assertEqual(report["deferred"][0]["reason"], "blocked-owner")
                self.assertEqual(
                    report["deferred"][0]["blockers"],
                    ["source-domain:compiler.shared"],
                )

    def test_activation_transfers_investigation_claim_and_is_single_use(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            job = implementation_job(
                "DRK",
                "dark-one",
                ORACLES[0],
                "compiler.dark",
                dependency="drk-investigate-dark-one",
            )
            seed_proposals(database, root, [job], investigations=True)
            report_path = root / "plan.json"
            report = global_queue.plan(
                database,
                report_path,
                slots=1,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )

            result = global_queue.activate(database, report_path)

            self.assertEqual(result["activated"], [job["job_id"]])
            connection = store.connect(database)
            owner = connection.execute(
                "SELECT job_id FROM claims WHERE claim_key=?",
                (f"oracle:{ORACLES[0]}",),
            ).fetchone()[0]
            status = connection.execute(
                "SELECT status FROM jobs WHERE id=?", (job["job_id"],)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(owner, job["job_id"])
            self.assertEqual(status, "queued")
            with self.assertRaisesRegex(ValueError, "already activated"):
                global_queue.activate(database, report_path)
            saved = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(report["input_digest"], saved["input_digest"])

    def test_activation_rejects_a_stale_planner_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            job = implementation_job("DRK", "dark-one", ORACLES[0], "compiler.dark")
            seed_proposals(database, root, [job])
            report_path = root / "plan.json"
            global_queue.plan(
                database,
                report_path,
                slots=1,
                at=datetime(2026, 9, 4, tzinfo=timezone.utc),
            )
            global_queue.reserve_owner(
                database,
                "source-domain:compiler.other",
                "another-job",
                "input changed",
                None,
            )

            with self.assertRaisesRegex(ValueError, "inputs changed"):
                global_queue.activate(database, report_path)

    def test_import_rejects_a_second_live_job_for_one_oracle_identity(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            first = implementation_job(
                "DRK", "dark-one", ORACLES[0], "compiler.dark"
            )
            seed_proposals(database, root / "first", [first])
            second = implementation_job(
                "FEM", "fallen-one", ORACLES[0], "compiler.fallen"
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES('fem-wave', 'FEM', ?, 1, ?)",
                    ("a" * 40, store.now()),
                )
            connection.close()
            manifest = write_manifest(root / "second" / "FEM", [second])

            with self.assertRaisesRegex(ValueError, "already has a job"):
                global_queue.import_drafts(database, [manifest])

    def test_import_adopts_semantically_identical_legacy_json(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            job = implementation_job(
                "DRK", "dark-one", ORACLES[0], "compiler.dark"
            )
            manifest = write_manifest(root / "DRK", [job])
            connection = store.connect(database)
            store.create_schema(connection)
            with connection:
                connection.execute(
                    "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                    "VALUES('drk-wave', 'DRK', ?, 1, ?)",
                    ("a" * 40, store.now()),
                )
                connection.execute(
                    "INSERT INTO jobs(id, wave_id, kind, route, priority, status, "
                    "job_json, created_at, updated_at) VALUES(?, 'drk-wave', "
                    "'parsed-consumer', 'A', 30, 'queued', ?, ?, ?)",
                    (
                        job["job_id"],
                        json.dumps(job, indent=2),
                        store.now(),
                        store.now(),
                    ),
                )
            connection.close()

            result = global_queue.import_drafts(database, [manifest])

            self.assertEqual(result, {"imported": 0, "existing": 1})
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM job_planning WHERE job_id=?",
                    (job["job_id"],),
                ).fetchone()[0],
                1,
            )
            connection.close()


ORACLES = (
    "11111111-1111-4111-8111-111111111111",
    "22222222-2222-4222-8222-222222222222",
    "33333333-3333-4333-8333-333333333333",
)


def selectable_job(
    job_id: str,
    score: float,
    claims: list[str],
    *,
    set_code: str = "DRK",
    job_kind: str = "parsed-consumer",
    card_count: int = 1,
) -> dict:
    return {
        "job_id": job_id,
        "score": score,
        "cards": [{"name": f"{job_id}-{index}"} for index in range(card_count)],
        "set_code": set_code,
        "job_kind": job_kind,
        "requirement_keys": claims,
    }


def fairness_job(
    job_id: str, set_code: str, available_at: str, completion: float
) -> dict:
    return {
        "job_id": job_id,
        "set_code": set_code,
        "available_at": available_at,
        "score_components": {"set_completion": completion},
    }


def append_card(job: dict, name: str, oracle_id: str, slug: str) -> dict:
    value = json.loads(json.dumps(job))
    card = json.loads(json.dumps(value["cards"][0]))
    card.update(
        {
            "name": name,
            "oracle_id": oracle_id,
            "case_id": f"set.{value['set_code']}.{slug}",
            "case_path": f"compliance/cases/sets/{value['set_code']}/{slug}.mtg",
        }
    )
    value["cards"].append(card)
    value["path_grant"]["exact"].append(card["case_path"])
    value["path_grant"]["required"].append(card["case_path"])
    value["path_grant"]["max_changed_files"] += 1
    value["evidence"]["set_cases"].append(card["case_id"])
    return contract.parse_job(value)


def source_card(
    set_code: str, oracle_id: str, name: str, collector: str, printing: str
) -> dict:
    return {
        "id": printing,
        "oracle_id": oracle_id,
        "name": name,
        "set": set_code,
        "collector_number": collector,
        "lang": "en",
        # A released paper printing of a legal card, as the set importer selects.
        "layout": "normal",
        "games": ["paper"],
        "released_at": "1994-01-01",
        "legalities": {"vintage": "legal"},
    }


def write_audit(
    root: Path, set_code: str, cards: list[tuple[str, str, str]]
) -> None:
    path = root / set_code / "audit.json"
    path.parent.mkdir(parents=True)
    path.write_text(
        json.dumps(
            {
                "cards": [
                    {"oracle_id": oracle_id, "name": name, "status": status}
                    for oracle_id, name, status in cards
                ]
            }
        ),
        encoding="utf-8",
    )


def write_support(
    root: Path, set_code: str, oracle_id: str, verification_status: str
) -> None:
    path = root / set_code / "cards" / oracle_id[:2] / f"{oracle_id}.json"
    path.parent.mkdir(parents=True)
    path.write_text(
        json.dumps(
            {
                "oracle_id": oracle_id,
                "verification_status": verification_status,
            }
        ),
        encoding="utf-8",
    )


def implementation_job(
    set_code: str,
    suffix: str,
    oracle_id: str,
    source_domain: str,
    *,
    dependency: str | None = None,
) -> dict:
    slug = suffix.replace("-one", "")
    case_id = f"set.{set_code}.{slug}"
    case_path = f"compliance/cases/sets/{set_code}/{slug}.mtg"
    value = {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": f"{set_code.lower()}-parsed-consumer-{suffix}",
        "base_ref": "a" * 40,
        "set_code": set_code,
        "job_kind": "parsed-consumer",
        "route": "A",
        "delivery_scope": "card-local",
        "cards": [
            {
                "name": suffix.title(),
                "oracle_id": oracle_id,
                "case_id": case_id,
                "case_path": case_path,
                "proof": "Resolve the card and assert its visible result.",
                "source": {
                    "set": set_code,
                    "collector_number": "1",
                    "mana_cost": "{1}",
                    "type_line": "Sorcery",
                    "oracle_text": "Draw a card.",
                    "power": None,
                    "toughness": None,
                    "keywords": [],
                },
                "blockers": [],
            }
        ],
        "examples": [],
        "capability_id": f"{set_code.lower()}.parsed.{slug}",
        "contract_spec": "Use the existing parsed operation.",
        "claims": {
            "semantic": [],
            "source_domains": [source_domain],
            "serialized_boundaries": [],
        },
        "path_grant": {
            "exact": [case_path],
            "required": [case_path],
            "max_changed_files": 1,
        },
        "evidence": {
            "compiler_tests": [],
            "foundation_cases": [],
            "set_cases": [case_id],
            "roundtrip_tests": [],
            "runtime_tests": [],
            "performance_workloads": [],
        },
        "dependencies": [dependency] if dependency else [],
    }
    return contract.parse_job(value)


def seed_proposals(
    database: Path,
    root: Path,
    jobs: list[dict],
    *,
    investigations: bool = False,
) -> None:
    connection = store.connect(database)
    store.create_schema(connection)
    with connection:
        for set_code in sorted({job["set_code"] for job in jobs}):
            connection.execute(
                "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                "VALUES(?, ?, ?, 1, ?)",
                (f"{set_code.lower()}-wave", set_code, "a" * 40, store.now()),
            )
        if investigations:
            for job in jobs:
                dependency = job["dependencies"][0]
                investigation = investigation_job(
                    job["set_code"], dependency, job["cards"][0]
                )
                connection.execute(
                    "INSERT INTO jobs(id, wave_id, kind, route, priority, status, "
                    "job_json, created_at, updated_at) "
                    "VALUES(?, ?, 'investigation', 'A', 40, 'investigated', ?, ?, ?)",
                    (
                        dependency,
                        f"{job['set_code'].lower()}-wave",
                        store.canonical_json(investigation),
                        store.now(),
                        store.now(),
                    ),
                )
                store.record_job_metadata(connection, investigation)
                connection.execute(
                    "INSERT INTO claims(claim_key, job_id, claim_kind) "
                    "VALUES(?, ?, 'oracle')",
                    (f"oracle:{job['cards'][0]['oracle_id']}", dependency),
                )
    connection.close()
    manifests = []
    for set_code in sorted({job["set_code"] for job in jobs}):
        selected = [job for job in jobs if job["set_code"] == set_code]
        manifests.append(write_manifest(root / set_code, selected))
    global_queue.import_drafts(database, manifests)


def write_manifest(manifest_root: Path, jobs: list[dict]) -> Path:
    jobs_root = manifest_root / "jobs"
    jobs_root.mkdir(parents=True)
    entries = []
    for job in jobs:
        path = jobs_root / f"{job['job_id']}.json"
        path.write_text(json.dumps(job), encoding="utf-8")
        entries.append(
            {
                "investigation_job_id": job["dependencies"][0]
                if job["dependencies"]
                else f"{job['set_code'].lower()}-investigate-unused",
                "job_id": job["job_id"],
                "job_kind": job["job_kind"],
                "route": job["route"],
                "card_count": len(job["cards"]),
                "path": f"jobs/{path.name}",
                "sha256": store.sha256(path),
            }
        )
    manifest = manifest_root / "draft-batch.json"
    manifest.write_text(
        json.dumps(
            {
                "contract": "card-edit-draft-batch-v1",
                "schema_version": 1,
                "set_code": jobs[0]["set_code"],
                "base_commit": "a" * 40,
                "drafts": entries,
                "rejected": [],
            }
        ),
        encoding="utf-8",
    )
    return manifest


def investigation_job(set_code: str, job_id: str, card: dict) -> dict:
    return {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": job_id,
        "base_ref": "a" * 40,
        "set_code": set_code,
        "job_kind": "investigation",
        "route": "A",
        "delivery_scope": "review",
        "cards": [card],
        "examples": [],
        "cluster": {
            "rank": 1,
            "semantic_fragments": ["action:draw"],
            "ability_clauses": ["Draw a card."],
            "likely_primitives": ["EffectSpec::Draw"],
        },
        "questions": ["Can the card use the existing draw operation?"],
    }


if __name__ == "__main__":
    unittest.main()
