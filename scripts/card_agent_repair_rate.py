"""Bound hourly supervisor starts without hiding the next eligible turn."""

import time


def limit(config):
    value = config.get('max_turns_per_hour', 6)
    if type(value) is not int or not 1 <= value <= 24:
        raise ValueError('max_turns_per_hour must be an integer from 1 to 24')
    return value


def wait(db, config, now=None):
    now = time.time() if now is None else now
    bound = limit(config)
    starts = db.execute('SELECT started FROM turns WHERE started>? ORDER BY started DESC LIMIT ?',
                        (now - 3600, bound)).fetchall()
    if len(starts) < bound:
        return None
    count = db.execute('SELECT COUNT(*) FROM turns WHERE started>?', (now - 3600,)).fetchone()[0]
    return {'limit': bound, 'recent_turns': count, 'retry_at': starts[-1][0] + 3600}
