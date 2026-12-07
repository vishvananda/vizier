"""Reuse an exact set/base wave after its caller verifies the green base."""

import card_agent_store as store


def requeue_wave(connection, job_id, new_base):
    row = connection.execute(
        "SELECT w.set_code FROM jobs j JOIN waves w ON w.id=j.wave_id WHERE j.id=?",
        (job_id,),
    ).fetchone()
    if row is None:
        raise ValueError("candidate has no source wave")
    wave_id = f"{row['set_code'].lower()}-{new_base[:12]}"
    connection.execute(
        "INSERT OR IGNORE INTO waves(id, set_code, base_commit, green_base, created_at) "
        "VALUES(?, ?, ?, 1, ?)",
        (wave_id, row["set_code"], new_base, store.now()),
    )
    wave = connection.execute(
        "SELECT set_code, base_commit, green_base FROM waves WHERE id=?", (wave_id,)
    ).fetchone()
    if (wave is None or wave["set_code"] != row["set_code"]
            or wave["base_commit"] != new_base or not wave["green_base"]):
        raise ValueError("requeue wave does not match the new green base")
    return wave_id
