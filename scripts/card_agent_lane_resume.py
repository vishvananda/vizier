"""Shared retained-evidence resume decision."""


def can_resume(db, epoch_id, build_id, *, ticket, checked):
    value = ticket(db, epoch_id)
    if value is None or value["state"]["build"]["id"] != build_id:
        return False
    checked(db, value)
    return True
