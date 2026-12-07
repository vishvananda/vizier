"""Transactional state store for the card-agent coordinator."""

from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import json
from pathlib import Path
import re
import sqlite3
from typing import Iterable


SCHEMA_VERSION = 20
MAX_REFRESH_RETRIES = 1
LIVE_JOB_STATES = frozenset({"leased", "validating"})
LIVE_ATTEMPT_STATES = frozenset(
    {"leased", "prepared", "editing", "correcting-result", "verifying"}
)
TERMINAL_ATTEMPT_STATES = frozenset(
    {
        "agent-failed",
        "agent-timeout",
        "absorbed",
        "candidate",
        "executor-failed",
        "investigated",
        "needs_foundation",
        "needs-review",
        "needs_review",
        "refused",
        "semantic-conflict",
    }
)


def now() -> str:
    return datetime.now(timezone.utc).isoformat()


def canonical_json(value: object) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def pretty_json(value: object) -> str:
    """Stable human-readable JSON used by command-line receipts."""
    return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def pretty_json_ascii(value: object) -> str:
    """Legacy human-readable JSON for contracts that escape non-ASCII text."""
    return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=True) + "\n"


def sha256_bytes(data: bytes) -> str:
    """Digest exact bytes without implying a JSON or filesystem encoding."""
    return hashlib.sha256(data).hexdigest()


def canonical_digest(value: object) -> str:
    """Digest the store's UTF-8, non-ASCII-escaping canonical JSON."""
    return sha256_bytes(canonical_json(value).encode("utf-8"))


def json_line_digest(value: object) -> str:
    """Digest ASCII canonical JSON with the retained JSON-line terminator."""
    encoded = (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()
    return sha256_bytes(encoded)


def connect(path: Path) -> sqlite3.Connection:
    resolved = path.resolve()
    resolved.parent.mkdir(parents=True, exist_ok=True)
    connection = sqlite3.connect(resolved, timeout=30)
    connection.row_factory = sqlite3.Row
    connection.execute("PRAGMA foreign_keys = ON")
    return connection


def create_schema(connection: sqlite3.Connection) -> None:
    connection.executescript(
        """
        PRAGMA journal_mode = WAL;
        CREATE TABLE IF NOT EXISTS schema_migrations(
          version INTEGER PRIMARY KEY,
          applied_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS waves(
          id TEXT PRIMARY KEY,
          set_code TEXT NOT NULL,
          base_commit TEXT NOT NULL,
          green_base INTEGER NOT NULL,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS jobs(
          id TEXT PRIMARY KEY,
          wave_id TEXT NOT NULL REFERENCES waves(id),
          kind TEXT NOT NULL,
          route TEXT NOT NULL,
          priority INTEGER NOT NULL,
          status TEXT NOT NULL,
          job_json TEXT NOT NULL,
          worker TEXT,
          lease_expires_at TEXT,
          result_json TEXT,
          candidate_json TEXT,
          failure_reason TEXT,
          validation_worker TEXT,
          validation_lease_expires_at TEXT,
          verification_json TEXT,
          automatic_edit_retries INTEGER NOT NULL DEFAULT 0,
          automatic_validation_retries INTEGER NOT NULL DEFAULT 0,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS claims(
          claim_key TEXT PRIMARY KEY,
          job_id TEXT NOT NULL REFERENCES jobs(id),
          claim_kind TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS card_worksets(
          source_id TEXT PRIMARY KEY REFERENCES jobs(id),
          review_job_id TEXT NOT NULL REFERENCES jobs(id),
          implementation_job_id TEXT UNIQUE REFERENCES jobs(id),
          base_commit TEXT NOT NULL,
          source_digest TEXT NOT NULL,
          status TEXT NOT NULL,
          reason TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS dependencies(
          job_id TEXT NOT NULL REFERENCES jobs(id),
          dependency_id TEXT NOT NULL,
          PRIMARY KEY(job_id, dependency_id)
        );
        CREATE TABLE IF NOT EXISTS sources(
          id INTEGER PRIMARY KEY AUTOINCREMENT,
          kind TEXT NOT NULL,
          name TEXT NOT NULL,
          digest TEXT NOT NULL,
          uri TEXT NOT NULL,
          created_at TEXT NOT NULL,
          UNIQUE(kind, name, digest)
        );
        CREATE TABLE IF NOT EXISTS card_identities(
          oracle_id TEXT PRIMARY KEY,
          name TEXT NOT NULL,
          implementation_status TEXT NOT NULL,
          source_id INTEGER REFERENCES sources(id),
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS card_sets(
          oracle_id TEXT NOT NULL REFERENCES card_identities(oracle_id),
          set_code TEXT NOT NULL,
          printing_id TEXT NOT NULL DEFAULT '',
          source_id INTEGER REFERENCES sources(id),
          PRIMARY KEY(oracle_id, set_code, printing_id)
        );
        CREATE TABLE IF NOT EXISTS capabilities(
          id TEXT PRIMARY KEY,
          current_revision INTEGER,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS capability_revisions(
          capability_id TEXT NOT NULL REFERENCES capabilities(id),
          revision INTEGER NOT NULL,
          digest TEXT NOT NULL,
          owner_json TEXT NOT NULL,
          tests_json TEXT NOT NULL,
          predecessor_revision INTEGER,
          created_at TEXT NOT NULL,
          PRIMARY KEY(capability_id, revision),
          UNIQUE(capability_id, digest)
        );
        CREATE TABLE IF NOT EXISTS attempts(
          id TEXT PRIMARY KEY,
          job_id TEXT NOT NULL REFERENCES jobs(id),
          attempt_number INTEGER NOT NULL,
          kind TEXT NOT NULL,
          stage TEXT NOT NULL,
          worker TEXT NOT NULL,
          base_commit TEXT NOT NULL,
          state_json TEXT NOT NULL,
          started_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          finished_at TEXT,
          UNIQUE(job_id, attempt_number)
        );
        CREATE TABLE IF NOT EXISTS artifacts(
          digest TEXT PRIMARY KEY,
          media_type TEXT NOT NULL,
          size_bytes INTEGER NOT NULL,
          uri TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS candidates(
          id TEXT PRIMARY KEY,
          job_id TEXT NOT NULL REFERENCES jobs(id),
          attempt_id TEXT REFERENCES attempts(id),
          generation INTEGER NOT NULL,
          base_commit TEXT NOT NULL,
          commit_hash TEXT NOT NULL,
          tree_hash TEXT NOT NULL,
          bundle_digest TEXT NOT NULL REFERENCES artifacts(digest),
          status TEXT NOT NULL,
          metadata_json TEXT NOT NULL,
          superseded_by TEXT REFERENCES candidates(id),
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          UNIQUE(job_id, generation)
        );
        CREATE TABLE IF NOT EXISTS job_supersessions(
          job_id TEXT PRIMARY KEY REFERENCES jobs(id),
          review_digest TEXT NOT NULL REFERENCES artifacts(digest),
          snapshot_digest TEXT NOT NULL,
          prior_status TEXT NOT NULL,
          successors_json TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS candidate_dependencies(
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          capability_id TEXT NOT NULL,
          revision INTEGER NOT NULL,
          PRIMARY KEY(candidate_id, capability_id)
        );
        CREATE TABLE IF NOT EXISTS validations(
          id TEXT PRIMARY KEY,
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          validation_number INTEGER NOT NULL,
          worker TEXT NOT NULL,
          status TEXT NOT NULL,
          lease_expires_at TEXT,
          report_digest TEXT REFERENCES artifacts(digest),
          result_json TEXT,
          failure_reason TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          finished_at TEXT,
          UNIQUE(candidate_id, validation_number)
        );
        CREATE TABLE IF NOT EXISTS epochs(
          id TEXT PRIMARY KEY,
          epoch_number INTEGER NOT NULL UNIQUE,
          status TEXT NOT NULL,
          base_commit TEXT NOT NULL,
          source_digests_json TEXT NOT NULL,
          cutoff_at TEXT,
          integration_head TEXT,
          delivery_commit TEXT,
          workflow_versions_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS epoch_candidates(
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          position INTEGER NOT NULL,
          disposition TEXT NOT NULL,
          replay_count INTEGER NOT NULL DEFAULT 0,
          refresh_count INTEGER NOT NULL DEFAULT 0,
          result_json TEXT,
          PRIMARY KEY(epoch_id, candidate_id),
          UNIQUE(epoch_id, position)
        );
        CREATE TABLE IF NOT EXISTS candidate_quarantine(
          id TEXT PRIMARY KEY,
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          job_id TEXT NOT NULL REFERENCES jobs(id),
          failed_build_id TEXT NOT NULL,
          review_id TEXT NOT NULL REFERENCES jobs(id),
          supervisor_job_id TEXT NOT NULL REFERENCES jobs(id),
          status TEXT NOT NULL,
          reason TEXT NOT NULL,
          finding_digests_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          resolved_at TEXT,
          UNIQUE(epoch_id, candidate_id)
        );
        CREATE INDEX IF NOT EXISTS candidate_quarantine_status
          ON candidate_quarantine(status, created_at, id);
        CREATE TABLE IF NOT EXISTS workflow_findings(
          id TEXT PRIMARY KEY,
          source TEXT NOT NULL,
          finding_class TEXT NOT NULL,
          summary TEXT NOT NULL,
          evidence_digest TEXT REFERENCES artifacts(digest),
          decision TEXT NOT NULL,
          reason TEXT NOT NULL,
          owner TEXT NOT NULL,
          adopted_version TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS phase_runs(
          id TEXT PRIMARY KEY,
          phase TEXT NOT NULL,
          status TEXT NOT NULL,
          checkpoint_json TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS queue_control(
          singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
          leasing_paused INTEGER NOT NULL,
          reason TEXT NOT NULL,
          lease_authority TEXT,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS events(
          id INTEGER PRIMARY KEY AUTOINCREMENT,
          entity_type TEXT NOT NULL,
          entity_id TEXT NOT NULL,
          event_type TEXT NOT NULL,
          payload_json TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS outbox(
          id INTEGER PRIMARY KEY AUTOINCREMENT,
          event_id INTEGER NOT NULL UNIQUE REFERENCES events(id),
          status TEXT NOT NULL,
          attempts INTEGER NOT NULL DEFAULT 0,
          last_error TEXT,
          delivered_at TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS attempts_job_stage
          ON attempts(job_id, stage);
        CREATE INDEX IF NOT EXISTS candidates_status
          ON candidates(status, created_at);
        CREATE INDEX IF NOT EXISTS validations_status
          ON validations(status, created_at);
        CREATE INDEX IF NOT EXISTS events_entity
          ON events(entity_type, entity_id, id);
        CREATE TRIGGER IF NOT EXISTS jobs_status_event
        AFTER UPDATE OF status ON jobs
        WHEN OLD.status <> NEW.status
        BEGIN
          INSERT INTO events(
            entity_type, entity_id, event_type, payload_json, created_at
          ) VALUES(
            'job',
            NEW.id,
            'job-state-changed',
            json_object('from', OLD.status, 'to', NEW.status),
            NEW.updated_at
          );
          INSERT INTO outbox(event_id, status, created_at, updated_at)
          VALUES(last_insert_rowid(), 'pending', NEW.updated_at, NEW.updated_at);
        END;
        """
    )
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS set_inventory(
          set_code TEXT PRIMARY KEY,
          source_id INTEGER NOT NULL REFERENCES sources(id),
          audit_digest TEXT,
          total_cards INTEGER NOT NULL,
          implemented_cards INTEGER NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS job_sets(
          job_id TEXT NOT NULL REFERENCES jobs(id),
          set_code TEXT NOT NULL,
          PRIMARY KEY(job_id, set_code)
        );
        CREATE TABLE IF NOT EXISTS job_cards(
          job_id TEXT NOT NULL REFERENCES jobs(id),
          oracle_id TEXT NOT NULL,
          set_code TEXT NOT NULL,
          PRIMARY KEY(job_id, oracle_id)
        );
        CREATE TABLE IF NOT EXISTS job_requirements(
          job_id TEXT NOT NULL REFERENCES jobs(id),
          claim_key TEXT NOT NULL,
          claim_kind TEXT NOT NULL,
          PRIMARY KEY(job_id, claim_key)
        );
        CREATE TABLE IF NOT EXISTS job_planning(
          job_id TEXT PRIMARY KEY REFERENCES jobs(id),
          source_digest TEXT NOT NULL,
          available_at TEXT NOT NULL,
          selected_epoch INTEGER,
          score_json TEXT
        );
        CREATE TABLE IF NOT EXISTS owner_reservations(
          claim_key TEXT PRIMARY KEY,
          owner TEXT NOT NULL,
          reason TEXT NOT NULL,
          expires_epoch INTEGER,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS planner_policy(
          singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
          horizon_epochs INTEGER NOT NULL,
          epoch_candidate_limit INTEGER NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS planner_runs(
          id TEXT PRIMARY KEY,
          status TEXT NOT NULL,
          base_commit TEXT NOT NULL,
          requested_slots INTEGER NOT NULL,
          available_slots INTEGER NOT NULL,
          input_digest TEXT NOT NULL,
          selection_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          activated_at TEXT
        );
        CREATE INDEX IF NOT EXISTS job_requirements_claim
          ON job_requirements(claim_key, job_id);
        CREATE INDEX IF NOT EXISTS job_cards_oracle
          ON job_cards(oracle_id, job_id);
        CREATE INDEX IF NOT EXISTS job_planning_available
          ON job_planning(available_at, job_id);
        """
    )
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS candidate_sources(
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          source_id INTEGER NOT NULL REFERENCES sources(id),
          source_digest TEXT NOT NULL,
          PRIMARY KEY(candidate_id, source_id)
        );
        CREATE TABLE IF NOT EXISTS candidate_paths(
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          path TEXT NOT NULL,
          PRIMARY KEY(candidate_id, path)
        );
        CREATE TABLE IF NOT EXISTS candidate_lifecycle(
          candidate_id TEXT PRIMARY KEY REFERENCES candidates(id),
          origin_candidate_id TEXT NOT NULL,
          created_epoch INTEGER NOT NULL,
          expires_after_epoch INTEGER NOT NULL,
          refresh_generation INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS candidate_replays(
          id TEXT PRIMARY KEY,
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          job_id TEXT NOT NULL REFERENCES jobs(id),
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          result_candidate_id TEXT REFERENCES candidates(id),
          kind TEXT NOT NULL,
          disposition TEXT NOT NULL,
          result_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          UNIQUE(epoch_id, job_id, kind)
        );
        CREATE TABLE IF NOT EXISTS epoch_capability_changes(
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          capability_id TEXT NOT NULL REFERENCES capabilities(id),
          from_revision INTEGER,
          to_revision INTEGER NOT NULL,
          PRIMARY KEY(epoch_id, capability_id)
        );
        CREATE INDEX IF NOT EXISTS candidate_replays_job
          ON candidate_replays(job_id, epoch_id, kind);
        """
    )
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS refresh_requests(
          id TEXT PRIMARY KEY,
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          job_id TEXT NOT NULL REFERENCES jobs(id),
          new_base TEXT NOT NULL,
          classification TEXT NOT NULL,
          context_json TEXT NOT NULL,
          status TEXT NOT NULL,
          worker TEXT,
          lease_expires_at TEXT,
          attempt_id TEXT REFERENCES attempts(id),
          result_candidate_id TEXT REFERENCES candidates(id),
          result_json TEXT,
          failure_reason TEXT,
          retry_count INTEGER NOT NULL DEFAULT 0,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          finished_at TEXT,
          UNIQUE(epoch_id, job_id)
        );
        CREATE INDEX IF NOT EXISTS refresh_requests_status
          ON refresh_requests(status, created_at, id);
        """
    )
    ensure_column(
        connection,
        "refresh_requests",
        "retry_count",
        "INTEGER NOT NULL DEFAULT 0",
    )
    ensure_column(
        connection,
        "jobs",
        "automatic_edit_retries",
        "INTEGER NOT NULL DEFAULT 0",
    )
    ensure_column(
        connection,
        "jobs",
        "automatic_validation_retries",
        "INTEGER NOT NULL DEFAULT 0",
    )
    ensure_column(connection, "queue_control", "lease_authority", "TEXT")
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS coordinator_identity(
          singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
          coordinator_id TEXT NOT NULL UNIQUE,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS remote_operator_requests(
          remote_request_id TEXT PRIMARY KEY,
          idempotency_key TEXT NOT NULL UNIQUE,
          action TEXT NOT NULL,
          target_type TEXT NOT NULL,
          target_id TEXT NOT NULL,
          payload_json TEXT NOT NULL,
          actor TEXT NOT NULL,
          remote_created_at TEXT NOT NULL,
          status TEXT NOT NULL,
          result_json TEXT,
          error TEXT,
          imported_at TEXT NOT NULL,
          applied_at TEXT
        );
        CREATE TABLE IF NOT EXISTS remote_sync_state(
          remote_url TEXT PRIMARY KEY,
          last_pull_at TEXT,
          last_push_at TEXT,
          updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS remote_operator_requests_status
          ON remote_operator_requests(status, imported_at, remote_request_id);
        """
    )
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS workflow_reviews(
          id TEXT PRIMARY KEY,
          start_commit TEXT NOT NULL,
          end_commit TEXT NOT NULL,
          review_digest TEXT NOT NULL REFERENCES artifacts(digest),
          status TEXT NOT NULL,
          workflow_versions_json TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS workflow_review_sets(
          review_id TEXT NOT NULL REFERENCES workflow_reviews(id),
          set_code TEXT NOT NULL,
          PRIMARY KEY(review_id, set_code)
        );
        CREATE TABLE IF NOT EXISTS workflow_finding_evidence(
          finding_id TEXT NOT NULL REFERENCES workflow_findings(id),
          artifact_digest TEXT NOT NULL REFERENCES artifacts(digest),
          label TEXT NOT NULL,
          PRIMARY KEY(finding_id, artifact_digest, label)
        );
        CREATE INDEX IF NOT EXISTS workflow_reviews_status
          ON workflow_reviews(status, created_at);
        CREATE TABLE IF NOT EXISTS workflow_reconciliations(
          review_id TEXT PRIMARY KEY REFERENCES workflow_reviews(id),
          rebase_base_commit TEXT NOT NULL,
          dark_base_commit TEXT NOT NULL,
          dark_head_commit TEXT NOT NULL,
          rebased_commit TEXT NOT NULL,
          report_digest TEXT NOT NULL REFERENCES artifacts(digest),
          measurements_json TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS workflow_reconciliation_evidence(
          review_id TEXT NOT NULL REFERENCES workflow_reconciliations(review_id),
          artifact_digest TEXT NOT NULL REFERENCES artifacts(digest),
          label TEXT NOT NULL,
          PRIMARY KEY(review_id, artifact_digest, label)
        );
        """
    )
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS epoch_builds(
          id TEXT PRIMARY KEY,
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          build_number INTEGER NOT NULL,
          status TEXT NOT NULL,
          executor TEXT NOT NULL,
          branch TEXT NOT NULL,
          worktree TEXT NOT NULL,
          frozen_base TEXT NOT NULL,
          publication_base TEXT,
          delivery_commit TEXT,
          delivery_tree TEXT,
          rebase_count INTEGER NOT NULL DEFAULT 0,
          report_digest TEXT REFERENCES artifacts(digest),
          failure_reason TEXT,
          started_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          finished_at TEXT,
          UNIQUE(epoch_id, build_number),
          UNIQUE(branch)
        );
        CREATE TABLE IF NOT EXISTS epoch_build_candidates(
          build_id TEXT NOT NULL REFERENCES epoch_builds(id),
          candidate_id TEXT NOT NULL REFERENCES candidates(id),
          position INTEGER NOT NULL,
          applied_commit TEXT,
          PRIMARY KEY(build_id, candidate_id),
          UNIQUE(build_id, position)
        );
        CREATE TABLE IF NOT EXISTS epoch_build_stages(
          build_id TEXT NOT NULL REFERENCES epoch_builds(id),
          position INTEGER NOT NULL,
          stage TEXT NOT NULL,
          status TEXT NOT NULL,
          metrics_json TEXT NOT NULL,
          PRIMARY KEY(build_id, position)
        );
        CREATE INDEX IF NOT EXISTS epoch_builds_status
          ON epoch_builds(status, started_at);
        """
    )
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS canary_runs(
          id TEXT PRIMARY KEY,
          status TEXT NOT NULL,
          review_id TEXT NOT NULL REFERENCES workflow_reviews(id),
          initial_base TEXT NOT NULL,
          current_base TEXT NOT NULL,
          target_epochs INTEGER NOT NULL,
          completed_epochs INTEGER NOT NULL DEFAULT 0,
          config_json TEXT NOT NULL,
          report_digest TEXT REFERENCES artifacts(digest),
          failure_reason TEXT,
          started_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          finished_at TEXT
        );
        CREATE TABLE IF NOT EXISTS canary_epochs(
          canary_id TEXT NOT NULL REFERENCES canary_runs(id),
          sequence INTEGER NOT NULL,
          epoch_id TEXT NOT NULL REFERENCES epochs(id),
          build_id TEXT,
          delivery_commit TEXT,
          status TEXT NOT NULL,
          PRIMARY KEY(canary_id, sequence)
        );
        CREATE INDEX IF NOT EXISTS canary_runs_status
          ON canary_runs(status, started_at);
        CREATE TABLE IF NOT EXISTS canary_comparisons(
          canary_id TEXT PRIMARY KEY REFERENCES canary_runs(id),
          baseline_review_id TEXT NOT NULL REFERENCES workflow_reviews(id),
          status TEXT NOT NULL,
          report_digest TEXT NOT NULL REFERENCES artifacts(digest),
          created_at TEXT NOT NULL
        );
        """
    )
    migrate_canary_epoch_links(connection)
    from card_agent_workset_schema import migrate
    migrate(connection)
    from card_agent_lanes import migrate as migrate_lanes
    migrate_lanes(connection)
    from card_agent_optimistic_campaign_schema import migrate as migrate_campaigns
    migrate_campaigns(connection)
    stamp = now()
    with connection:
        for version in range(1, SCHEMA_VERSION + 1):
            connection.execute(
                "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES(?, ?)",
                (version, stamp),
            )
        connection.execute(
            "INSERT OR IGNORE INTO queue_control(singleton, leasing_paused, reason, updated_at) "
            "VALUES(1, 0, '', ?)",
            (stamp,),
        )
        connection.execute(
            "INSERT OR IGNORE INTO planner_policy(singleton, horizon_epochs, "
            "epoch_candidate_limit, updated_at) VALUES(1, 2, 16, ?)",
            (stamp,),
        )
        connection.execute(
            "INSERT OR IGNORE INTO coordinator_identity(singleton, coordinator_id, created_at) "
            "VALUES(1, lower(hex(randomblob(16))), ?)",
            (stamp,),
        )
        for row in connection.execute("SELECT id, job_json FROM jobs").fetchall():
            job = json.loads(row["job_json"])
            if job.get("contract") != "card-edit-job-v1":
                continue
            if job.get("job_id") != row["id"]:
                raise ValueError(f"stored job envelope changed identity: {row['id']}")
            record_job_metadata(connection, job)
        for row in connection.execute(
            "SELECT c.id, c.metadata_json, j.job_json FROM candidates c "
            "JOIN jobs j ON j.id=c.job_id WHERE NOT EXISTS ("
            "SELECT 1 FROM candidate_lifecycle l WHERE l.candidate_id=c.id)"
        ).fetchall():
            record_candidate_dependencies(
                connection,
                row["id"],
                json.loads(row["job_json"]),
                json.loads(row["metadata_json"]),
            )


def migrate_canary_epoch_links(connection):
    sql = connection.execute("SELECT sql FROM sqlite_master WHERE name='canary_epochs'").fetchone()[0]
    if "UNIQUE(epoch_id)" in sql:
        if not leasing_paused(connection) or live_lease_count(connection):
            raise ValueError("pause and drain with the previous tools before the schema-16 migration")
        try:
            connection.executescript("""
                BEGIN IMMEDIATE;
                CREATE TABLE canary_epochs_v16(
                  canary_id TEXT NOT NULL REFERENCES canary_runs(id),
                  sequence INTEGER NOT NULL,
                  epoch_id TEXT NOT NULL REFERENCES epochs(id),
                  build_id TEXT,
                  delivery_commit TEXT,
                  status TEXT NOT NULL,
                  PRIMARY KEY(canary_id, sequence)
                );
                INSERT INTO canary_epochs_v16 SELECT * FROM canary_epochs;
                DROP TABLE canary_epochs;
                ALTER TABLE canary_epochs_v16 RENAME TO canary_epochs;
                COMMIT;
            """)
        except Exception:
            connection.rollback()
            raise
    connection.execute("CREATE UNIQUE INDEX IF NOT EXISTS canary_epoch_active ON canary_epochs(epoch_id) WHERE status='building'")


def record_event(
    connection: sqlite3.Connection,
    entity_type: str,
    entity_id: str,
    event_type: str,
    payload: object,
    *,
    mirror: bool = True,
) -> int:
    stamp = now()
    cursor = connection.execute(
        "INSERT INTO events(entity_type, entity_id, event_type, payload_json, created_at) "
        "VALUES(?, ?, ?, ?, ?)",
        (entity_type, entity_id, event_type, canonical_json(payload), stamp),
    )
    event_id = int(cursor.lastrowid)
    if mirror:
        connection.execute(
            "INSERT INTO outbox(event_id, status, created_at, updated_at) "
            "VALUES(?, 'pending', ?, ?)",
            (event_id, stamp, stamp),
        )
    return event_id


def leasing_paused(connection: sqlite3.Connection) -> bool:
    row = connection.execute(
        "SELECT leasing_paused FROM queue_control WHERE singleton=1"
    ).fetchone()
    return row is not None and bool(row[0])


def set_leasing_paused(database: Path, paused: bool, reason: str) -> None:
    if paused and not reason.strip():
        raise ValueError("pausing leases requires a reason")
    with closing(connect(database)) as connection:
        create_schema(connection)
        stamp = now()
        with connection:
            connection.execute(
                "UPDATE queue_control SET leasing_paused=?, reason=?, updated_at=? "
                "WHERE singleton=1",
                (int(paused), reason.strip() if paused else "", stamp),
            )
            record_event(
                connection,
                "queue",
                "global",
                "leases-paused" if paused else "leases-resumed",
                {"reason": reason.strip() if paused else ""},
            )


def renew_lease(
    database: Path,
    lease_kind: str,
    entity_id: str,
    worker: str,
    lease_seconds: int,
    *,
    at: str | None = None,
    authority: str | None = None,
    attempt_id: str | None = None,
    attempt_state: dict | None = None,
    validation_id: str | None = None,
) -> str:
    if lease_kind not in {"job", "refresh", "validation"}:
        raise ValueError("unknown lease kind")
    if validation_id is not None and lease_kind != "validation":
        raise ValueError("validation identity requires a validation lease")
    if not entity_id or not worker or not 60 <= lease_seconds <= 7200:
        raise ValueError("invalid lease heartbeat")
    stamp = at or now()
    expires = (
        datetime.fromisoformat(stamp) + timedelta(seconds=lease_seconds)
    ).isoformat()
    with closing(connect(database)) as connection:
        create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            require_lease_authority(connection, authority)
            from card_agent_lane_claims import require_validation, start_context
            if lease_kind == "validation":
                validation = require_validation(connection, entity_id, worker, validation_id, at=stamp)
            if lease_kind == "job" and attempt_id is None:
                start_context(connection, entity_id)
            if attempt_id is not None:
                if lease_kind != "job":
                    raise ValueError("attempt fencing requires a job lease")
                require_attempt_lease(connection, entity_id, worker, attempt_id, at=stamp)
            if lease_kind == "job":
                changed = connection.execute(
                    "UPDATE jobs SET lease_expires_at=?, updated_at=? WHERE id=? "
                    "AND status='leased' AND worker=? AND lease_expires_at>=?",
                    (expires, stamp, entity_id, worker, stamp),
                ).rowcount
            elif lease_kind == "refresh":
                changed = connection.execute(
                    "UPDATE refresh_requests SET lease_expires_at=?, updated_at=? WHERE id=? "
                    "AND status='leased' AND worker=? AND lease_expires_at>=?",
                    (expires, stamp, entity_id, worker, stamp),
                ).rowcount
            else:
                changed = connection.execute(
                    "UPDATE jobs SET validation_lease_expires_at=?, updated_at=? WHERE id=? "
                    "AND status='validating' AND validation_worker=? "
                    "AND validation_lease_expires_at>=?",
                    (expires, stamp, entity_id, worker, stamp),
                ).rowcount
                validation_changed = connection.execute(
                    "UPDATE validations SET lease_expires_at=?, updated_at=? "
                    "WHERE id=? "
                    "AND status='leased' AND worker=? AND lease_expires_at>=?",
                    (expires, stamp, validation["id"] if validation else None, worker, stamp),
                ).rowcount
                if validation_changed != 1:
                    raise ValueError("validation heartbeat does not own a live lease")
            if changed != 1:
                raise ValueError(f"{lease_kind} heartbeat does not own a live lease")
            if attempt_state is not None:
                if attempt_id is None:
                    raise ValueError("attempt state requires an attempt identity")
                update_attempt_in_transaction(connection, attempt_id, attempt_state["stage"], attempt_state)
            record_event(
                connection,
                lease_kind,
                entity_id,
                "lease-heartbeat",
                {"worker": worker, "lease_expires_at": expires},
                mirror=False,
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return expires


def require_lease_authority(
    connection: sqlite3.Connection, authority: str | None
) -> None:
    row = connection.execute(
        "SELECT lease_authority FROM queue_control WHERE singleton=1"
    ).fetchone()
    required = None if row is None else row["lease_authority"]
    if required is not None and authority != required:
        raise ValueError("queue is owned by another lease authority")


def acquire_lease_authority(
    connection: sqlite3.Connection, authority: str
) -> None:
    if not authority or len(authority) > 100:
        raise ValueError("invalid lease authority")
    live = live_lease_count(connection)
    if live:
        raise ValueError("lease authority requires a quiescent queue")
    changed = connection.execute(
        "UPDATE queue_control SET lease_authority=?, updated_at=? WHERE singleton=1 "
        "AND lease_authority IS NULL",
        (authority, now()),
    ).rowcount
    if changed != 1:
        raise ValueError("another lease authority is active")
    record_event(
        connection,
        "queue",
        "global",
        "lease-authority-acquired",
        {"authority": authority},
    )


def release_lease_authority(
    connection: sqlite3.Connection, authority: str
) -> None:
    row = connection.execute(
        "SELECT lease_authority FROM queue_control WHERE singleton=1"
    ).fetchone()
    if row is None or row["lease_authority"] is None:
        return
    live = live_lease_count(connection)
    if live:
        raise ValueError("cannot release lease authority while leases are live")
    changed = connection.execute(
        "UPDATE queue_control SET lease_authority=NULL, updated_at=? "
        "WHERE singleton=1 AND lease_authority=?",
        (now(), authority),
    ).rowcount
    if changed != 1:
        raise ValueError("another lease authority owns the queue")
    record_event(
        connection,
        "queue",
        "global",
        "lease-authority-released",
        {"authority": authority},
    )


def live_lease_count(connection: sqlite3.Connection) -> int:
    attempts = connection.execute(
        "SELECT COUNT(*) FROM attempts WHERE stage IN (?, ?, ?, ?, ?)",
        tuple(sorted(LIVE_ATTEMPT_STATES)),
    ).fetchone()[0]
    return int(attempts) + sum(
        int(connection.execute(statement).fetchone()[0])
        for statement in (
            "SELECT COUNT(*) FROM jobs WHERE status IN ('leased', 'validating')",
            "SELECT COUNT(*) FROM validations WHERE status='leased'",
            "SELECT COUNT(*) FROM refresh_requests WHERE status='leased'",
        )
    )


def quiescence(database: Path) -> dict:
    with closing(connect(database)) as connection:
        create_schema(connection)
        jobs = [
            dict(row)
            for row in connection.execute(
                "SELECT id, status, worker, validation_worker FROM jobs "
                "WHERE status IN ('leased', 'validating') ORDER BY id"
            ).fetchall()
        ]
        attempts = [
            dict(row)
            for row in connection.execute(
                "SELECT id, job_id, stage, worker FROM attempts "
                "WHERE stage IN (?, ?, ?, ?, ?) ORDER BY id",
                tuple(sorted(LIVE_ATTEMPT_STATES)),
            ).fetchall()
        ]
        validations = [
            dict(row)
            for row in connection.execute(
                "SELECT id, candidate_id, status, worker FROM validations "
                "WHERE status='leased' ORDER BY id"
            ).fetchall()
        ]
        refreshes = [
            dict(row)
            for row in connection.execute(
                "SELECT id, candidate_id, status, worker FROM refresh_requests "
                "WHERE status='leased' ORDER BY id"
            ).fetchall()
        ]
        paused = leasing_paused(connection)
    return {
        "leasing_paused": paused,
        "quiescent": paused and not jobs and not attempts and not validations and not refreshes,
        "live_jobs": jobs,
        "live_attempts": attempts,
        "live_validations": validations,
        "live_refreshes": refreshes,
    }


def reclaim_expired_leases(
    connection: sqlite3.Connection, *, at: str | None = None
) -> dict[str, int]:
    stamp = at or now()
    reclaimed = {"jobs": 0, "validations": 0, "refreshes": 0}
    jobs = connection.execute(
        "SELECT j.id, j.kind, w.green_base FROM jobs j JOIN waves w ON w.id=j.wave_id "
        "WHERE j.status='leased' AND j.lease_expires_at < ? ORDER BY j.id",
        (stamp,),
    ).fetchall()
    for job in jobs:
        for attempt in connection.execute(
            "SELECT id FROM attempts WHERE job_id=? AND stage IN (?, ?, ?, ?, ?) "
            "ORDER BY attempt_number",
            (job["id"], *sorted(LIVE_ATTEMPT_STATES)),
        ).fetchall():
            fail_attempt_if_live(connection, attempt["id"], "job lease expired")
        target = "queued" if job["kind"] in {"investigation", "semantic-review", "supervisor"} or job["green_base"] else "blocked-base"
        changed = connection.execute(
            "UPDATE jobs SET status=?, worker=NULL, lease_expires_at=NULL, updated_at=? "
            "WHERE id=? AND status='leased' AND lease_expires_at < ?",
            (target, stamp, job["id"], stamp),
        ).rowcount
        if changed:
            reclaimed["jobs"] += 1
            record_event(
                connection, "job", job["id"], "job-lease-expired", {"target": target}
            )
    jobs = connection.execute(
        "SELECT id FROM jobs WHERE status='validating' "
        "AND validation_lease_expires_at < ? ORDER BY id",
        (stamp,),
    ).fetchall()
    for job in jobs:
        validations = connection.execute(
            "SELECT v.id FROM validations v JOIN candidates c ON c.id=v.candidate_id "
            "WHERE c.job_id=? AND v.status='leased' AND v.lease_expires_at < ? ORDER BY v.id",
            (job["id"], stamp),
        ).fetchall()
        for validation in validations:
            connection.execute(
                "UPDATE validations SET status='expired', lease_expires_at=NULL, "
                "failure_reason='validation lease expired', updated_at=?, finished_at=? "
                "WHERE id=? AND status='leased'",
                (stamp, stamp, validation["id"]),
            )
            record_event(
                connection,
                "validation",
                validation["id"],
                "validation-lease-expired",
                {"job_id": job["id"]},
            )
            reclaimed["validations"] += 1
        connection.execute(
            "UPDATE jobs SET status='candidate-unverified', validation_worker=NULL, "
            "validation_lease_expires_at=NULL, updated_at=? WHERE id=? "
            "AND status='validating' AND validation_lease_expires_at < ?",
            (stamp, job["id"], stamp),
        )
    refreshes = connection.execute(
        "SELECT id, attempt_id, retry_count FROM refresh_requests WHERE status='leased' "
        "AND lease_expires_at < ? ORDER BY id",
        (stamp,),
    ).fetchall()
    for refresh in refreshes:
        if refresh["attempt_id"] is not None:
            fail_attempt_if_live(
                connection, refresh["attempt_id"], "refresh lease expired"
            )
        target = (
            "pending"
            if refresh["retry_count"] < MAX_REFRESH_RETRIES
            else "failed"
        )
        changed = connection.execute(
            "UPDATE refresh_requests SET status=?, worker=NULL, "
            "lease_expires_at=NULL, attempt_id=NULL, retry_count=retry_count+1, "
            "failure_reason=?, finished_at=?, updated_at=? WHERE id=? "
            "AND status='leased' AND lease_expires_at < ?",
            (
                target,
                "refresh lease expired" if target == "failed" else None,
                stamp if target == "failed" else None,
                stamp,
                refresh["id"],
                stamp,
            ),
        ).rowcount
        if changed:
            reclaimed["refreshes"] += 1
            record_event(
                connection, "refresh", refresh["id"], "refresh-lease-expired", {}
            )
    return reclaimed


def ensure_column(
    connection: sqlite3.Connection, table: str, column: str, definition: str
) -> None:
    columns = {
        row[1] for row in connection.execute(f"PRAGMA table_info({table})").fetchall()
    }
    if column not in columns:
        connection.execute(f"ALTER TABLE {table} ADD COLUMN {column} {definition}")


def start_attempt(
    database: Path,
    job_id: str,
    worker: str,
    attempt_id: str,
    *,
    kind: str,
    base_commit: str,
) -> None:
    with closing(connect(database)) as connection:
        create_schema(connection)
        stamp = now()
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            job = connection.execute(
                "SELECT status, worker FROM jobs WHERE id=?", (job_id,)
            ).fetchone()
            if job is None or job["status"] != "leased" or job["worker"] != worker:
                raise ValueError("worker does not own this live lease")
            from card_agent_lane_claims import start_context
            lane_context = start_context(connection, job_id)
            number = connection.execute(
                "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM attempts WHERE job_id=?",
                (job_id,),
            ).fetchone()[0]
            state = {"schema_version": 1, "stage": "leased"}
            connection.execute(
                "INSERT INTO attempts(id, job_id, attempt_number, kind, stage, worker, "
                "base_commit, state_json, started_at, updated_at) "
                "VALUES(?, ?, ?, ?, 'leased', ?, ?, ?, ?, ?)",
                (
                    attempt_id,
                    job_id,
                    number,
                    kind,
                    worker,
                    base_commit,
                    canonical_json(state),
                    stamp,
                    stamp,
                ),
            )
            record_event(
                connection,
                "attempt",
                attempt_id,
                "attempt-started",
                {"job_id": job_id, "number": number, "worker": worker,
                 **({"lane": lane_context} if lane_context else {})},
            )


def require_attempt_lease(connection, job_id, worker, attempt_id, *, at=None):
    """Fence against the latest attempt while holding the mutation transaction."""
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None or row["status"] != "leased" or row["worker"] != worker:
        raise ValueError("worker does not own this live lease")
    if not row["lease_expires_at"] or row["lease_expires_at"] <= (at or now()):
        raise ValueError("lease expired; result retained locally, not accepted")
    attempt = connection.execute(
        "SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
        (job_id,),
    ).fetchone()
    if attempt is None or attempt["id"] != attempt_id or attempt["worker"] != worker:
        raise ValueError("attempt does not own the current lease")
    leased = connection.execute(
        "SELECT created_at FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='job-leased' ORDER BY id DESC LIMIT 1", (job_id,),
    ).fetchone()
    if leased is not None and attempt["started_at"] < leased["created_at"]:
        raise ValueError("attempt belongs to a previous lease")
    from card_agent_lane_claims import require_attempt
    require_attempt(connection, job_id, attempt_id)
    return row


def update_attempt_in_transaction(connection, attempt_id: str, stage: str, state: dict) -> None:
    stamp = now()
    row = connection.execute("SELECT stage FROM attempts WHERE id=?", (attempt_id,)).fetchone()
    if row is None:
        raise ValueError(f"unknown attempt: {attempt_id}")
    if row["stage"] in TERMINAL_ATTEMPT_STATES and row["stage"] != stage:
        raise ValueError(f"attempt is terminal: {attempt_id}")
    finished_at = stamp if stage in TERMINAL_ATTEMPT_STATES else None
    changed = connection.execute(
        "UPDATE attempts SET stage=?, state_json=?, updated_at=?, finished_at=? WHERE id=? AND stage=?",
        (stage, canonical_json(state), stamp, finished_at, attempt_id, row["stage"]),
    ).rowcount
    if changed != 1:
        raise ValueError(f"attempt changed concurrently: {attempt_id}")
    record_event(connection, "attempt", attempt_id, "attempt-stage", {"from": row["stage"], "to": stage})


def update_attempt(database: Path, attempt_id: str, stage: str, state: dict) -> None:
    with closing(connect(database)) as connection:
        create_schema(connection)
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            update_attempt_in_transaction(connection, attempt_id, stage, state)


def attempt_state(database: Path, identity: str) -> dict:
    return attempt_snapshot(database, identity)["state"]


def attempt_snapshot(database: Path, identity: str) -> dict:
    with closing(connect(database)) as connection:
        create_schema(connection)
        row = connection.execute(
            "SELECT * FROM attempts WHERE id=?", (identity,)
        ).fetchone()
        if row is None:
            row = connection.execute(
                "SELECT * FROM attempts WHERE job_id=? "
                "ORDER BY attempt_number DESC LIMIT 1",
                (identity,),
            ).fetchone()
        if row is None:
            raise ValueError(f"unknown attempt: {identity}")
        return {
            "id": row["id"],
            "job_id": row["job_id"],
            "stage": row["stage"],
            "updated_at": row["updated_at"],
            "state": json.loads(row["state_json"]),
        }


def fail_attempt(database: Path, attempt_id: str, reason: str) -> None:
    if not reason:
        raise ValueError("attempt failure requires a reason")
    update_attempt(
        database,
        attempt_id,
        "executor-failed",
        {"schema_version": 1, "stage": "executor-failed", "reason": reason[:2000]},
    )


def fail_attempt_if_live(
    connection: sqlite3.Connection, attempt_id: str, reason: str
) -> None:
    row = connection.execute(
        "SELECT stage, state_json FROM attempts WHERE id=?", (attempt_id,)
    ).fetchone()
    if row is None:
        raise ValueError(f"unknown attempt: {attempt_id}")
    if row["stage"] not in LIVE_ATTEMPT_STATES:
        return
    stamp = now()
    state = {
        **json.loads(row["state_json"]),
        "schema_version": 1,
        "stage": "executor-failed",
        "reason": reason[:2000],
    }
    connection.execute(
        "UPDATE attempts SET stage='executor-failed', state_json=?, updated_at=?, "
        "finished_at=? WHERE id=? AND stage=?",
        (canonical_json(state), stamp, stamp, attempt_id, row["stage"]),
    )
    record_event(
        connection,
        "attempt",
        attempt_id,
        "attempt-stage",
        {"from": row["stage"], "to": "executor-failed"},
    )


def register_artifact(
    connection: sqlite3.Connection, path: Path, media_type: str
) -> str:
    resolved = path.resolve()
    digest = sha256(resolved)
    stamp = now()
    connection.execute(
        "INSERT OR IGNORE INTO artifacts(digest, media_type, size_bytes, uri, created_at) "
        "VALUES(?, ?, ?, ?, ?)",
        (digest, media_type, resolved.stat().st_size, str(resolved), stamp),
    )
    return digest


def record_candidate(
    connection: sqlite3.Connection,
    job_id: str,
    attempt_id: str | None,
    candidate: dict,
) -> str:
    if attempt_id is not None:
        attempt = connection.execute(
            "SELECT job_id FROM attempts WHERE id=?", (attempt_id,)
        ).fetchone()
        if attempt is None or attempt["job_id"] != job_id:
            raise ValueError("candidate attempt does not belong to the job")
    generation = connection.execute(
        "SELECT COALESCE(MAX(generation), 0) + 1 FROM candidates WHERE job_id=?",
        (job_id,),
    ).fetchone()[0]
    candidate_id = f"{job_id}:g{generation}"
    bundle = Path(candidate["bundle"])
    digest = register_artifact(connection, bundle, "application/x-git-bundle")
    if digest != candidate["bundle_sha256"]:
        raise ValueError("candidate bundle digest changed before recording")
    stamp = now()
    connection.execute(
        "INSERT INTO candidates(id, job_id, attempt_id, generation, base_commit, "
        "commit_hash, tree_hash, bundle_digest, status, metadata_json, created_at, "
        "updated_at) VALUES(?, ?, ?, ?, ?, ?, ?, ?, 'unverified', ?, ?, ?)",
        (
            candidate_id,
            job_id,
            attempt_id,
            generation,
            candidate["base_commit"],
            candidate["commit"],
            candidate["tree"],
            digest,
            canonical_json(candidate),
            stamp,
            stamp,
        ),
    )
    job_row = connection.execute(
        "SELECT job_json FROM jobs WHERE id=?", (job_id,)
    ).fetchone()
    if job_row is None:
        raise ValueError(f"candidate has no job: {job_id}")
    job = json.loads(job_row["job_json"])
    record_candidate_dependencies(connection, candidate_id, job, candidate)
    record_event(
        connection,
        "candidate",
        candidate_id,
        "candidate-recorded",
        {"job_id": job_id, "generation": generation, "base_commit": candidate["base_commit"]},
    )
    return candidate_id


def record_candidate_dependencies(
    connection: sqlite3.Connection,
    candidate_id: str,
    job: dict,
    candidate: dict,
) -> None:
    epoch = connection.execute(
        "SELECT COALESCE(MAX(epoch_number), 0) + 1 FROM epochs"
    ).fetchone()[0]
    previous = connection.execute(
        "SELECT c.base_commit,l.* FROM candidates c JOIN candidate_lifecycle l ON l.candidate_id=c.id "
        "WHERE c.job_id=? AND c.id!=? ORDER BY c.generation DESC LIMIT 1",
        (job["job_id"], candidate_id),
    ).fetchone()
    lifecycle = (candidate_id, epoch, epoch + 1, 0)
    if previous and previous["base_commit"] == candidate["base_commit"] == job.get("base_ref"):
        # A new attempt of the same assignment must not buy another lifetime.
        lifecycle = (previous["origin_candidate_id"], previous["created_epoch"],
                     previous["expires_after_epoch"], previous["refresh_generation"])
    connection.execute(
        "INSERT OR IGNORE INTO candidate_lifecycle(candidate_id, origin_candidate_id, "
        "created_epoch, expires_after_epoch, refresh_generation) VALUES(?, ?, ?, ?, ?)",
        (candidate_id, *lifecycle),
    )
    if job.get("contract") != "card-edit-job-v1":
        return
    dependency_kinds = {"semantic", "source-domain", "serialization"}
    for claim_key, claim_kind in job_requirement_rows(job):
        if claim_kind not in dependency_kinds:
            continue
        revision = ensure_capability_revision(connection, claim_key, job)
        connection.execute(
            "INSERT OR IGNORE INTO candidate_dependencies(candidate_id, capability_id, "
            "revision) VALUES(?, ?, ?)",
            (candidate_id, claim_key, revision),
        )
    source = connection.execute(
        "SELECT s.id, s.digest FROM set_inventory i JOIN sources s ON s.id=i.source_id "
        "WHERE i.set_code=?",
        (job["set_code"],),
    ).fetchone()
    if source is not None:
        connection.execute(
            "INSERT OR IGNORE INTO candidate_sources(candidate_id, source_id, source_digest) "
            "VALUES(?, ?, ?)",
            (candidate_id, source["id"], source["digest"]),
        )
    default_paths = job.get("path_grant", {}).get("exact", [])
    for path in candidate.get("changed_paths", default_paths):
        connection.execute(
            "INSERT OR IGNORE INTO candidate_paths(candidate_id, path) VALUES(?, ?)",
            (candidate_id, path),
        )


def refresh_set_implementation_counts(
    connection: sqlite3.Connection, set_codes: Iterable[str]
) -> None:
    for set_code in sorted(set(set_codes)):
        count = connection.execute(
            "SELECT COUNT(DISTINCT membership.oracle_id) FROM card_sets AS membership "
            "JOIN card_identities AS card ON card.oracle_id=membership.oracle_id "
            "WHERE membership.set_code=? AND card.implementation_status='verified'",
            (set_code,),
        ).fetchone()[0]
        connection.execute(
            "UPDATE set_inventory SET implemented_cards=?, updated_at=? WHERE set_code=?",
            (count, now(), set_code),
        )


def ensure_capability_revision(
    connection: sqlite3.Connection, capability_id: str, job: dict
) -> int:
    row = connection.execute(
        "SELECT current_revision FROM capabilities WHERE id=?", (capability_id,)
    ).fetchone()
    if row is not None and row["current_revision"] is not None:
        return int(row["current_revision"])
    stamp = now()
    owner_paths = sorted(job["path_grant"]["exact"])
    tests = sorted(
        value for values in job["evidence"].values() for value in values
    )
    digest = hashlib.sha256(
        canonical_json(
            {
                "capability_id": capability_id,
                "contract_spec": job["contract_spec"],
                "owner_paths": owner_paths,
            }
        ).encode()
    ).hexdigest()
    connection.execute(
        "INSERT OR IGNORE INTO capabilities(id, current_revision, created_at, updated_at) "
        "VALUES(?, NULL, ?, ?)",
        (capability_id, stamp, stamp),
    )
    existing = connection.execute(
        "SELECT revision FROM capability_revisions WHERE capability_id=? AND digest=?",
        (capability_id, digest),
    ).fetchone()
    if existing is None:
        revision = connection.execute(
            "SELECT COALESCE(MAX(revision), 0) + 1 FROM capability_revisions "
            "WHERE capability_id=?",
            (capability_id,),
        ).fetchone()[0]
        connection.execute(
            "INSERT INTO capability_revisions(capability_id, revision, digest, owner_json, "
            "tests_json, predecessor_revision, created_at) VALUES(?, ?, ?, ?, ?, NULL, ?)",
            (
                capability_id,
                revision,
                digest,
                canonical_json(owner_paths),
                canonical_json(tests),
                stamp,
            ),
        )
    else:
        revision = existing["revision"]
    connection.execute(
        "UPDATE capabilities SET current_revision=?, updated_at=? WHERE id=?",
        (revision, stamp, capability_id),
    )
    return int(revision)


def latest_candidate(connection: sqlite3.Connection, job_id: str) -> sqlite3.Row | None:
    return connection.execute(
        "SELECT * FROM candidates WHERE job_id=? ORDER BY generation DESC LIMIT 1",
        (job_id,),
    ).fetchone()


def job_requirement_rows(job: dict) -> list[tuple[str, str]]:
    rows = [
        (f"oracle:{card['oracle_id']}", "oracle") for card in job["cards"]
    ]
    if job["job_kind"] != "investigation":
        rows.extend(
            (f"semantic:{value}", "semantic")
            for value in job["claims"]["semantic"]
        )
        rows.extend(
            (f"source-domain:{value}", "source-domain")
            for value in job["claims"]["source_domains"]
        )
        rows.extend(
            (f"serialization:{value}", "serialization")
            for value in job["claims"]["serialized_boundaries"]
        )
        rows.extend(
            (f"path:{value}", "path")
            for value in job["path_grant"]["exact"]
            if not re.fullmatch(
                r"fixtures/cardpacks/(?:unlimited-playtest|sets/[A-Z0-9]{3,8}-playtest)\.evidence",
                value,
            )
        )
    return sorted(set(rows))


def record_job_metadata(connection: sqlite3.Connection, job: dict) -> None:
    # Each card is recorded under its own set: a corpus-wide job's cards come from several.
    sets = [(card.get("source") or {}).get("set") or job["set_code"] for card in job["cards"]]
    for set_code in sorted({job["set_code"], *sets}):
        connection.execute(
            "INSERT OR IGNORE INTO job_sets(job_id, set_code) VALUES(?, ?)",
            (job["job_id"], set_code),
        )
    for card, set_code in zip(job["cards"], sets):
        connection.execute(
            "INSERT OR IGNORE INTO job_cards(job_id, oracle_id, set_code) "
            "VALUES(?, ?, ?)",
            (job["job_id"], card["oracle_id"], set_code),
        )
    for claim_key, claim_kind in job_requirement_rows(job):
        connection.execute(
            "INSERT OR IGNORE INTO job_requirements(job_id, claim_key, claim_kind) "
            "VALUES(?, ?, ?)",
            (job["job_id"], claim_key, claim_kind),
        )


def record_phase(database: Path, phase_id: str, checkpoint: dict) -> None:
    with closing(connect(database)) as connection:
        create_schema(connection)
        stamp = now()
        with connection:
            connection.execute(
                "INSERT INTO phase_runs(id, phase, status, checkpoint_json, created_at) "
                "VALUES(?, ?, ?, ?, ?)",
                (
                    phase_id,
                    checkpoint["phase"],
                    checkpoint["status"],
                    canonical_json(checkpoint),
                    stamp,
                ),
            )
            record_event(
                connection,
                "phase",
                phase_id,
                "phase-finished",
                {"phase": checkpoint["phase"], "status": checkpoint["status"]},
            )


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def rows_as_dicts(rows: Iterable[sqlite3.Row]) -> list[dict]:
    return [dict(row) for row in rows]
