"""Resolve compatibility proof authority from the currently owned validation."""

from contextlib import closing
import json
from pathlib import Path
import sqlite3


def resolver(database, validation_id, worker, repo, job, candidate):
    if not job.get("claims", {}).get("serialized_boundaries"):
        return None
    if database is None or validation_id is None or worker is None:
        raise ValueError("serialized foundation validation requires its retained queue authority")

    def resolve(base, source):
        from card_agent_characterization_authority import resolve_many
        from card_agent_lane_claims import require_validation
        uri = Path(database).resolve().as_uri() + "?mode=ro"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            db.row_factory = sqlite3.Row
            db.execute("BEGIN")
            validation = require_validation(db, job["job_id"], worker, validation_id)
            if validation is None:
                raise ValueError("compatibility proof requires a durable validation candidate")
            row = db.execute(
                "SELECT c.metadata_json,j.job_json,j.candidate_json FROM candidates c "
                "JOIN jobs j ON j.id=c.job_id WHERE c.id=?", (validation["candidate_id"],),
            ).fetchone()
            if (row is None or json.loads(row["metadata_json"]) != candidate
                    or json.loads(row["candidate_json"]) != candidate):
                raise ValueError("compatibility proof lost its exact owned validation and candidate")
            assigned = json.loads(row["job_json"])
            assigned.update(base_commit=candidate["base_commit"], allowed_paths=assigned["path_grant"]["exact"])
            if assigned != job:
                raise ValueError("compatibility proof job differs from its admitted assignment")
            return resolve_many(db, [validation["candidate_id"]], repo, base, source)

    return resolve
