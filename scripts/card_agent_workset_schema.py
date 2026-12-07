"""Schema 19: several source decisions may share one read-only reviewer."""


def migrate(db):
    sql = db.execute("SELECT sql FROM sqlite_master WHERE name='card_worksets'").fetchone()[0]
    if "review_job_id TEXT NOT NULL UNIQUE" in sql:
        import card_agent_store as store
        if not store.leasing_paused(db) or store.live_lease_count(db):
            raise ValueError("pause and drain with previous tools before the schema-19 migration")
        try:
            db.executescript("""
                BEGIN IMMEDIATE;
                CREATE TABLE card_worksets_v19(
                  source_id TEXT PRIMARY KEY REFERENCES jobs(id),
                  review_job_id TEXT NOT NULL REFERENCES jobs(id),
                  implementation_job_id TEXT UNIQUE REFERENCES jobs(id),
                  base_commit TEXT NOT NULL, source_digest TEXT NOT NULL,
                  status TEXT NOT NULL, reason TEXT NOT NULL,
                  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
                );
                INSERT INTO card_worksets_v19 SELECT * FROM card_worksets;
                DROP TABLE card_worksets;
                ALTER TABLE card_worksets_v19 RENAME TO card_worksets;
                COMMIT;
            """)
        except Exception:
            db.rollback()
            raise
    db.execute("CREATE INDEX IF NOT EXISTS workset_reviewer ON card_worksets(review_job_id)")
