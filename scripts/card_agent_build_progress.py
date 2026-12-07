"""Build progress is diagnostic; it is not validation or review evidence."""

from contextlib import closing, contextmanager
from uuid import uuid4

import card_agent_store as store


@contextmanager
def step(database, build_id, name, *, mode="deterministic"):
    payload = {"step_id": uuid4().hex, "step": name, "mode": mode}

    def record(kind, status):
        with closing(store.connect(database)) as db, db:
            store.record_event(db, "epoch-build", build_id, f"epoch-build-step-{kind}",
                               {**payload, "status": status})

    record("started", "running")
    try:
        yield
    except BaseException:
        record("finished", "interrupted")
        raise
    else:
        record("finished", "completed")
