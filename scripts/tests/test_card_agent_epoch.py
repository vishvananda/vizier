from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_contract as contract
import card_agent_store as store

EPOCH_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_epoch_tests", SCRIPTS / "card_agent_epoch.py"
)
assert EPOCH_SPEC is not None and EPOCH_SPEC.loader is not None
epoch = importlib.util.module_from_spec(EPOCH_SPEC)
sys.modules[EPOCH_SPEC.name] = epoch
EPOCH_SPEC.loader.exec_module(epoch)


class CardAgentEpochTests(unittest.TestCase):
    def test_freeze_adds_dependency_closure_in_foundation_first_order(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            first = parsed_job("foundation", ORACLES[0], shared_path="cards/first.txt")
            second = parsed_job(
                "consumer",
                ORACLES[1],
                shared_path="cards/second.txt",
                dependency=first["job_id"],
            )
            first_candidate = seed_candidate(database, repo, base, first, "cards/first.txt")
            second_candidate = seed_candidate(database, repo, base, second, "cards/second.txt")

            manifest = epoch.freeze_epoch(
                database,
                base,
                {"prompt": "v5", "planner": "v1"},
                root / "epoch.json",
                candidate_ids=[second_candidate],
                max_cards=4,
            )

            self.assertEqual(
                [value["candidate_id"] for value in manifest["candidates"]],
                [first_candidate, second_candidate],
            )
            self.assertEqual(manifest["source_digests"], {})

    def test_freeze_rejects_candidate_past_two_epoch_lifetime(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            job = parsed_job("old", ORACLES[0], shared_path="cards/old.txt")
            candidate_id = seed_candidate(database, repo, base, job, "cards/old.txt")
            connection = store.connect(database)
            with connection:
                for number in (1, 2):
                    connection.execute(
                        "INSERT INTO epochs(id, epoch_number, status, base_commit, "
                        "source_digests_json, workflow_versions_json, created_at, updated_at) "
                        "VALUES(?, ?, 'completed', ?, '{}', '{}', ?, ?)",
                        (f"prior-{number}", number, base, store.now(), store.now()),
                    )
                connection.execute(
                    "UPDATE candidate_lifecycle SET created_epoch=1, expires_after_epoch=2 "
                    "WHERE candidate_id=?",
                    (candidate_id,),
                )
            connection.close()

            with self.assertRaisesRegex(ValueError, "two-epoch lifetime"):
                epoch.freeze_epoch(
                    database,
                    base,
                    {"prompt": "v5"},
                    root / "epoch.json",
                    candidate_ids=[candidate_id],
                    max_cards=4,
                )

    def test_replay_classifier_distinguishes_absorbed_text_and_code_conflicts(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            text_path = "compliance/cases/sets/DRK/card.mtg"
            repo, base = create_repo(root / "repo", extra={text_path: "base\n"})
            candidate = make_git_candidate(root, repo, base, text_path, "candidate\n")
            unrelated = commit_change(repo, base, "README.md", "new base\n")
            replayable = replay_context(candidate, text_path)
            self.assertEqual(
                epoch.inspect_candidate_replay(replayable, unrelated, repo)[0],
                "replayable",
            )

            absorbed_base = commit_change(repo, base, text_path, "candidate\n")
            self.assertEqual(
                epoch.inspect_candidate_replay(replayable, absorbed_base, repo)[0],
                "absorbed",
            )

            text_conflict = commit_change(repo, base, text_path, "other\n")
            self.assertEqual(
                epoch.inspect_candidate_replay(replayable, text_conflict, repo)[0],
                "text-drift",
            )

            code_path = "crates/example/src/lib.rs"
            code_candidate = make_git_candidate(root, repo, base, code_path, "candidate\n")
            code_conflict = commit_change(repo, base, code_path, "other\n")
            self.assertEqual(
                epoch.inspect_candidate_replay(
                    replay_context(code_candidate, code_path), code_conflict, repo
                )[0],
                "conflict-review",
            )

    def test_unconsumed_classification_carries_to_the_next_delivery(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = "compliance/cases/sets/DRK/card.mtg"
            repo, base = create_repo(root / "repo", extra={path: "base\n"})
            database = root / "queue.sqlite"
            job = parsed_job("card", ORACLES[0], shared_path=path)
            candidate_id = seed_candidate(database, repo, base, job, path)
            seed_completed_epoch(database, candidate_id, base, "replayable")
            new_base = commit_change(repo, base, "README.md", "next base\n")
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE candidates SET status='replayable' WHERE id=?",
                    (candidate_id,),
                )
                connection.execute(
                    "UPDATE candidate_lifecycle SET expires_after_epoch=3 "
                    "WHERE candidate_id=?",
                    (candidate_id,),
                )
                connection.execute(
                    "INSERT INTO epochs(id, epoch_number, status, base_commit, "
                    "source_digests_json, integration_head, delivery_commit, "
                    "workflow_versions_json, created_at, updated_at) "
                    "VALUES('epoch-0002', 2, 'completed', ?, '{}', ?, ?, '{}', ?, ?)",
                    (base, new_base, new_base, store.now(), store.now()),
                )
            connection.close()

            report = epoch.classify_waiting(
                database,
                "epoch-0002",
                new_base,
                repo,
                root / "staleness.json",
            )

            self.assertEqual(
                [(row["candidate_id"], row["disposition"]) for row in report["candidates"]],
                [(candidate_id, "replayable")],
            )
            connection = store.connect(database)
            retained = connection.execute(
                "SELECT disposition, replay_count FROM epoch_candidates "
                "WHERE epoch_id='epoch-0002' AND candidate_id=?",
                (candidate_id,),
            ).fetchone()
            connection.close()
            self.assertEqual(
                dict(retained), {"disposition": "replayable", "replay_count": 0}
            )

    def test_deterministic_replay_creates_one_new_unverified_generation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = "compliance/cases/sets/DRK/card.mtg"
            repo, base = create_repo(root / "repo", extra={path: "base\n"})
            new_base = commit_change(repo, base, "README.md", "new base\n")
            candidate_data = make_git_candidate(root, repo, base, path, "candidate\n")
            database = root / "queue.sqlite"
            job = parsed_job("card", ORACLES[0], shared_path=path)
            candidate_id = seed_stored_candidate(database, job, candidate_data)
            seed_completed_epoch(database, candidate_id, base, "replayable")

            result = epoch.replay_candidate(
                database,
                "epoch-0001",
                candidate_id,
                new_base,
                repo,
                root / "replayed.bundle",
            )

            self.assertEqual(result["disposition"], "replayed")
            self.assertGreaterEqual(result["elapsed_seconds"], 0)
            connection = store.connect(database)
            new_candidate = connection.execute(
                "SELECT * FROM candidates WHERE id=?", (result["result_candidate_id"],)
            ).fetchone()
            lifecycle = connection.execute(
                "SELECT * FROM candidate_lifecycle WHERE candidate_id=?",
                (result["result_candidate_id"],),
            ).fetchone()
            connection.close()
            self.assertEqual(new_candidate["status"], "unverified")
            self.assertEqual(new_candidate["base_commit"], new_base)
            self.assertEqual(lifecycle["origin_candidate_id"], candidate_id)
            with self.assertRaisesRegex(ValueError, "unused replayable"):
                epoch.replay_candidate(
                    database,
                    "epoch-0001",
                    candidate_id,
                    new_base,
                    repo,
                    root / "second.bundle",
                )

    def test_absorbed_candidate_runs_evidence_without_a_model_refresh(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = "compliance/cases/sets/DRK/card.mtg"
            repo, base = create_repo(root / "repo", extra={path: "base\n"})
            candidate_data = make_git_candidate(root, repo, base, path, "candidate\n")
            new_base = commit_change(repo, base, path, "candidate\n")
            database = root / "queue.sqlite"
            job = parsed_job("card", ORACLES[0], shared_path=path)
            candidate_id = seed_stored_candidate(database, job, candidate_data)
            seed_completed_epoch(database, candidate_id, base, "absorbed")
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "INSERT INTO claims(claim_key, job_id, claim_kind) "
                    "VALUES('oracle:test-card', ?, 'oracle')",
                    (job["job_id"],),
                )
            connection.close()
            checks = []

            def check_runner(_repo, checked_base, job_path, log_path):
                checks.append((checked_base, json.loads(job_path.read_text())))
                log_path.write_text("passed\n", encoding="utf-8")
                return {"status": "passed", "elapsed_seconds": 0.01}

            result = epoch.absorb_candidate(
                database,
                "epoch-0001",
                candidate_id,
                new_base,
                repo,
                root / "absorption" / "report.json",
                check_runner=check_runner,
            )

            self.assertEqual(result["disposition"], "absorbed")
            self.assertEqual(checks[0][0], new_base)
            self.assertEqual(checks[0][1]["base_commit"], new_base)
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=?", (job["job_id"],)
                ).fetchone()[0],
                "absorbed",
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM claims").fetchone()[0], 0
            )
            self.assertEqual(
                connection.execute(
                    "SELECT replay_count FROM epoch_candidates WHERE epoch_id='epoch-0001'"
                ).fetchone()[0],
                1,
            )
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM refresh_requests"
                ).fetchone()[0],
                0,
            )
            connection.close()

    def test_capability_revision_marks_only_semantic_dependents_stale(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            shared = parsed_job(
                "shared", ORACLES[0], source_domain="compiler.shared", shared_path="cards/a.txt"
            )
            other = parsed_job(
                "other", ORACLES[1], source_domain="compiler.other", shared_path="cards/b.txt"
            )
            shared_id = seed_candidate(database, repo, base, shared, "cards/a.txt")
            other_id = seed_candidate(database, repo, base, other, "cards/b.txt")
            connection = store.connect(database)
            dependency = connection.execute(
                "SELECT capability_id, revision FROM candidate_dependencies "
                "WHERE candidate_id=? AND capability_id='source-domain:compiler.shared'",
                (shared_id,),
            ).fetchone()
            with connection:
                connection.execute(
                    "INSERT INTO capability_revisions(capability_id, revision, digest, "
                    "owner_json, tests_json, predecessor_revision, created_at) "
                    "VALUES(?, ?, ?, '[]', '[]', ?, ?)",
                    (
                        dependency["capability_id"],
                        dependency["revision"] + 1,
                        "f" * 64,
                        dependency["revision"],
                        store.now(),
                    ),
                )
                connection.execute(
                    "UPDATE capabilities SET current_revision=? WHERE id=?",
                    (dependency["revision"] + 1, dependency["capability_id"]),
                )
            shared_context = epoch.candidate_context(connection, shared_id)
            other_context = epoch.candidate_context(connection, other_id)
            shared_result = epoch.classify_candidate(
                connection, shared_context, 0, base, repo
            )
            other_stale = epoch.stale_capabilities(connection, other_id)
            connection.close()
            self.assertEqual(shared_result[0], "semantic-stale")
            self.assertEqual(other_stale, [])
            self.assertEqual(other_context["candidate"]["id"], other_id)

    def test_candidate_keeps_the_source_digest_from_its_creation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            source_one = root / "source-one.json"
            source_one.write_text("one\n", encoding="utf-8")
            connection = store.connect(database)
            store.create_schema(connection)
            with connection:
                source_id = insert_source(connection, source_one, "one")
                connection.execute(
                    "INSERT INTO set_inventory(set_code, source_id, total_cards, "
                    "implemented_cards, updated_at) VALUES('DRK', ?, 1, 0, ?)",
                    (source_id, store.now()),
                )
            connection.close()
            job = parsed_job("source", ORACLES[0], shared_path="cards/a.txt")
            candidate_id = seed_candidate(database, repo, base, job, "cards/a.txt")
            source_two = root / "source-two.json"
            source_two.write_text("two\n", encoding="utf-8")
            connection = store.connect(database)
            with connection:
                new_source_id = insert_source(connection, source_two, "two")
                connection.execute(
                    "UPDATE set_inventory SET source_id=?, updated_at=? WHERE set_code='DRK'",
                    (new_source_id, store.now()),
                )
            store.create_schema(connection)
            changes = epoch.stale_sources(connection, candidate_id, "DRK")
            recorded_sources = connection.execute(
                "SELECT COUNT(*) FROM candidate_sources WHERE candidate_id=?",
                (candidate_id,),
            ).fetchone()[0]
            connection.close()
            self.assertEqual(len(changes), 1)
            self.assertEqual(recorded_sources, 1)

    def test_terminal_staleness_releases_capacity_without_losing_review_claims(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            expired_job = parsed_job(
                "expired", ORACLES[0], shared_path="cards/a.txt"
            )
            review_job = parsed_job(
                "review", ORACLES[1], shared_path="cards/b.txt"
            )
            expired_id = seed_candidate(
                database, repo, base, expired_job, "cards/a.txt"
            )
            review_id = seed_candidate(
                database, repo, base, review_job, "cards/b.txt"
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "INSERT INTO claims(claim_key, job_id, claim_kind) "
                    "VALUES('oracle:expired', ?, 'oracle')",
                    (expired_job["job_id"],),
                )
                connection.execute(
                    "INSERT INTO claims(claim_key, job_id, claim_kind) "
                    "VALUES('oracle:review', ?, 'oracle')",
                    (review_job["job_id"],),
                )
                epoch.apply_classification_transition(
                    connection,
                    expired_job["job_id"],
                    expired_id,
                    "expired",
                    "f" * 40,
                )
                epoch.apply_classification_transition(
                    connection,
                    review_job["job_id"],
                    review_id,
                    "source-stale",
                    "f" * 40,
                )
            expired = connection.execute(
                "SELECT j.status, j.job_json, w.base_commit FROM jobs j "
                "JOIN waves w ON w.id=j.wave_id WHERE j.id=?",
                (expired_job["job_id"],),
            ).fetchone()
            review = connection.execute(
                "SELECT status, failure_reason FROM jobs WHERE id=?",
                (review_job["job_id"],),
            ).fetchone()
            claims = {
                row[0]
                for row in connection.execute(
                    "SELECT claim_key FROM claims ORDER BY claim_key"
                ).fetchall()
            }
            connection.close()

            self.assertEqual(expired["status"], "proposed")
            self.assertEqual(json.loads(expired["job_json"])["base_ref"], "f" * 40)
            self.assertEqual(expired["base_commit"], "f" * 40)
            self.assertEqual(review["status"], "needs_review")
            self.assertEqual(review["failure_reason"], "source-stale")
            self.assertEqual(claims, {"oracle:review"})

    def test_completing_epoch_promotes_cards_and_revises_shared_owner(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            job = parsed_job(
                "shared",
                ORACLES[0],
                source_domain="compiler.shared",
                shared_path="crates/example/src/lib.rs",
            )
            candidate_id = seed_candidate(
                database, repo, base, job, "crates/example/src/lib.rs"
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "INSERT INTO card_identities(oracle_id, name, implementation_status, "
                    "created_at, updated_at) VALUES(?, 'Shared', 'unsupported', ?, ?)",
                    (ORACLES[0], store.now(), store.now()),
                )
            before = connection.execute(
                "SELECT current_revision FROM capabilities "
                "WHERE id='source-domain:compiler.shared'"
            ).fetchone()[0]
            delivery = connection.execute(
                "SELECT commit_hash FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()[0]
            connection.close()
            frozen = epoch.freeze_epoch(
                database,
                base,
                {"prompt": "v5"},
                root / "epoch.json",
                candidate_ids=[candidate_id],
                max_cards=4,
            )

            result = epoch.complete_epoch(
                database, frozen["epoch_id"], delivery, repo
            )

            connection = store.connect(database)
            after = connection.execute(
                "SELECT current_revision FROM capabilities "
                "WHERE id='source-domain:compiler.shared'"
            ).fetchone()[0]
            card_status = connection.execute(
                "SELECT implementation_status FROM card_identities WHERE oracle_id=?",
                (ORACLES[0],),
            ).fetchone()[0]
            candidate_status = connection.execute(
                "SELECT status FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(after, before + 1)
            self.assertEqual(card_status, "verified")
            self.assertEqual(candidate_status, "promoted")
            self.assertEqual(result["changed_capabilities"], ["source-domain:compiler.shared"])

    def test_synthetic_three_set_epoch_reaches_one_delivery_commit(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(
                root / "repo",
                extra={
                    "cards/drk.txt": "base\n",
                    "cards/fem.txt": "base\n",
                    "cards/hml.txt": "base\n",
                },
            )
            database = root / "queue.sqlite"
            specifications = [
                ("DRK", "dark", ORACLES[0], "cards/drk.txt"),
                ("FEM", "fallen", ORACLES[1], "cards/fem.txt"),
                ("HML", "home", ORACLES[2], "cards/hml.txt"),
            ]
            candidate_ids = []
            candidate_commits = []
            for set_code, suffix, oracle_id, path in specifications:
                job = parsed_job(
                    suffix,
                    oracle_id,
                    set_code=set_code,
                    shared_path=path,
                    source_domain=f"compiler.{suffix}",
                )
                candidate_id = seed_candidate(database, repo, base, job, path)
                candidate_ids.append(candidate_id)
                connection = store.connect(database)
                candidate_commits.append(
                    connection.execute(
                        "SELECT commit_hash FROM candidates WHERE id=?", (candidate_id,)
                    ).fetchone()[0]
                )
                connection.close()
            run(("git", "checkout", "--quiet", "--detach", base), repo)
            for commit in candidate_commits:
                run(("git", "cherry-pick", commit), repo)
            delivery = output(("git", "rev-parse", "HEAD"), repo)

            manifest = epoch.freeze_epoch(
                database,
                base,
                {"prompt": "v5", "planner": "v1"},
                root / "epoch.json",
                candidate_ids=candidate_ids,
                max_cards=8,
            )
            result = epoch.complete_epoch(
                database, manifest["epoch_id"], delivery, repo
            )

            self.assertEqual(manifest["card_count"], 3)
            self.assertEqual(set(result["promoted_jobs"]), {
                "drk-parsed-dark",
                "fem-parsed-fallen",
                "hml-parsed-home",
            })


ORACLES = (
    "11111111-1111-4111-8111-111111111111",
    "22222222-2222-4222-8222-222222222222",
    "33333333-3333-4333-8333-333333333333",
)


def parsed_job(
    suffix: str,
    oracle_id: str,
    *,
    set_code: str = "DRK",
    shared_path: str,
    source_domain: str = "compiler.example",
    dependency: str | None = None,
) -> dict:
    case_id = f"set.{set_code}.{suffix}"
    value = {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": f"{set_code.lower()}-parsed-{suffix}",
        "base_ref": "placeholder",
        "set_code": set_code,
        "job_kind": "parsed-consumer",
        "route": "A",
        "delivery_scope": "card-local",
        "cards": [
            {
                "name": suffix.title(),
                "oracle_id": oracle_id,
                "case_id": case_id,
                "case_path": f"compliance/cases/sets/{set_code}/{suffix}.mtg",
                "proof": "Resolve the spell and assert its visible result.",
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
        "capability_id": f"drk.parsed.{suffix}",
        "contract_spec": "Use the existing parsed operation.",
        "claims": {
            "semantic": [],
            "source_domains": [source_domain],
            "serialized_boundaries": [],
        },
        "path_grant": {
            "exact": [shared_path],
            "required": [shared_path],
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


def create_repo(path: Path, *, extra: dict[str, str] | None = None) -> tuple[Path, str]:
    path.mkdir(parents=True)
    run(("git", "init", "--quiet"), path)
    run(("git", "config", "user.name", "Test"), path)
    run(("git", "config", "user.email", "test@example.invalid"), path)
    files = {
        "README.md": "base\n",
        "cards/first.txt": "base\n",
        "cards/second.txt": "base\n",
        "cards/old.txt": "base\n",
        "cards/a.txt": "base\n",
        "cards/b.txt": "base\n",
        "crates/example/src/lib.rs": "base\n",
        **(extra or {}),
    }
    for name, value in files.items():
        target = path / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(value, encoding="utf-8")
    run(("git", "add", "."), path)
    run(("git", "commit", "--quiet", "-m", "base"), path)
    return path, output(("git", "rev-parse", "HEAD"), path)


def commit_change(repo: Path, base: str, path: str, value: str) -> str:
    run(("git", "checkout", "--quiet", "--detach", base), repo)
    target = repo / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(value, encoding="utf-8")
    run(("git", "add", path), repo)
    run(("git", "commit", "--quiet", "-m", f"change {path}"), repo)
    return output(("git", "rev-parse", "HEAD"), repo)


def make_git_candidate(
    root: Path, repo: Path, base: str, path: str, value: str
) -> dict:
    commit = commit_change(repo, base, path, value)
    bundle = root / (path.replace("/", "-") + f"-{commit[:8]}.bundle")
    run(("git", "bundle", "create", str(bundle), "HEAD", f"^{base}"), repo)
    return {
        "base_commit": base,
        "commit": commit,
        "tree": output(("git", "rev-parse", "HEAD^{tree}"), repo),
        "bundle": str(bundle),
        "bundle_sha256": store.sha256(bundle),
        "changed_paths": [path],
    }


def replay_context(candidate: dict, path: str) -> dict:
    return {
        "candidate": {
            "commit_hash": candidate["commit"],
            "bundle_digest": candidate["bundle_sha256"],
        },
        "metadata": candidate,
        "paths": [path],
    }


def seed_candidate(
    database: Path, repo: Path, base: str, job: dict, path: str
) -> str:
    job["base_ref"] = base
    candidate = make_git_candidate(database.parent, repo, base, path, f"{job['job_id']}\n")
    return seed_stored_candidate(database, job, candidate)


def seed_stored_candidate(database: Path, job: dict, candidate: dict) -> str:
    connection = store.connect(database)
    store.create_schema(connection)
    with connection:
        wave = connection.execute(
            "SELECT id FROM waves WHERE set_code=? AND base_commit=?",
            (job["set_code"], candidate["base_commit"]),
        ).fetchone()
        if wave is None:
            wave_id = f"{job['set_code'].lower()}-wave"
            connection.execute(
                "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
                "VALUES(?, ?, ?, 1, ?)",
                (wave_id, job["set_code"], candidate["base_commit"], store.now()),
            )
        else:
            wave_id = wave["id"]
        connection.execute(
            "INSERT INTO jobs(id, wave_id, kind, route, priority, status, job_json, "
            "created_at, updated_at) VALUES(?, ?, 'parsed-consumer', 'A', "
            "30, 'verified-candidate', ?, ?, ?)",
            (
                job["job_id"],
                wave_id,
                store.canonical_json(job),
                store.now(),
                store.now(),
            ),
        )
        for dependency in job["dependencies"]:
            connection.execute(
                "INSERT INTO dependencies(job_id, dependency_id) VALUES(?, ?)",
                (job["job_id"], dependency),
            )
        store.record_job_metadata(connection, job)
        candidate_id = store.record_candidate(connection, job["job_id"], None, candidate)
        connection.execute(
            "UPDATE candidates SET status='verified' WHERE id=?", (candidate_id,)
        )
    connection.close()
    return candidate_id


def seed_completed_epoch(
    database: Path, candidate_id: str, base: str, disposition: str
) -> None:
    connection = store.connect(database)
    with connection:
        connection.execute(
            "INSERT INTO epochs(id, epoch_number, status, base_commit, "
            "source_digests_json, workflow_versions_json, created_at, updated_at) "
            "VALUES('epoch-0001', 1, 'completed', ?, '{}', '{}', ?, ?)",
            (base, store.now(), store.now()),
        )
        connection.execute(
            "INSERT INTO epoch_candidates(epoch_id, candidate_id, position, disposition) "
            "VALUES('epoch-0001', ?, 0, ?)",
            (candidate_id, disposition),
        )
    connection.close()


def insert_source(connection, path: Path, name: str) -> int:
    connection.execute(
        "INSERT INTO sources(kind, name, digest, uri, created_at) VALUES(?, ?, ?, ?, ?)",
        ("oracle-snapshot", name, store.sha256(path), str(path), store.now()),
    )
    return connection.execute("SELECT last_insert_rowid()").fetchone()[0]


def run(command: tuple[str, ...], cwd: Path) -> None:
    subprocess.run(command, cwd=cwd, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def output(command: tuple[str, ...], cwd: Path) -> str:
    return subprocess.run(
        command,
        cwd=cwd,
        check=True,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ).stdout.strip()


if __name__ == "__main__":
    unittest.main()
