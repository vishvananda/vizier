"""Fence a failed lane parent before process cleanup, without revoking ownership."""

from contextlib import closing
import hashlib
import uuid

import card_agent_store as store

EVENT = "lane-parent-failed"


def pause_parent(database, authority, error, *, failure_id, stage):
    """Pause only this running authority; an existing operator reason wins."""
    if not isinstance(failure_id, str) or not 1 <= len(failure_id) <= 100:
        raise ValueError("parent failure requires a bounded invocation identity")
    message = str(error) or type(error).__name__
    payload = {"failure_id": failure_id, "stage": stage[:64], "exception": type(error).__name__[:128],
        "kind": str(getattr(error, "kind", type(error).__name__))[:128], "message": message[:2000],
        "message_sha256": hashlib.sha256(message.encode()).hexdigest()}
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        control = db.execute("SELECT * FROM queue_control WHERE singleton=1").fetchone()
        parent = db.execute("SELECT status FROM canary_runs WHERE id=?", (authority,)).fetchone()
        if not authority or not control or control["lease_authority"] != authority or not parent or parent[0] != "running":
            return False
        payload["already_paused"] = bool(control["leasing_paused"])
        if not control["leasing_paused"]:
            db.execute("UPDATE queue_control SET leasing_paused=1,reason=?,updated_at=? "
                "WHERE singleton=1 AND lease_authority=?", (("Lane parent failed: " + message)[:2000], store.now(), authority))
        if not db.execute("SELECT 1 FROM events WHERE entity_type='canary' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.failure_id')=? AND json_extract(payload_json,'$.stage')=? "
            "AND json_extract(payload_json,'$.message_sha256')=?",
            (authority, EVENT, failure_id, payload["stage"], payload["message_sha256"])).fetchone():
            store.record_event(db, "canary", authority, EVENT, payload)
    return True


class FailurePause:
    """Retain the first exception even when cleanup or pause persistence fails."""

    def __init__(self, database, authority):
        self.database, self.authority = database, authority
        self.failure_id, self.error = uuid.uuid4().hex, None

    def capture(self, error, stage):
        if self.error is None:
            self.error = error
        elif error is not self.error:
            self.error.add_note((f"Additional {stage} failure: {type(error).__name__}: {error}")[:2200])
        try:
            owned = pause_parent(self.database, self.authority, error, failure_id=self.failure_id, stage=stage)
            if not owned:
                self.error.add_note("Failure pause skipped: this parent no longer owns the running queue authority.")
        except BaseException as pause_error:
            self.error.add_note((f"Could not durably pause this parent: {type(pause_error).__name__}: {pause_error}")[:2200])

    def raise_if_failed(self):
        if self.error is not None:
            raise self.error
