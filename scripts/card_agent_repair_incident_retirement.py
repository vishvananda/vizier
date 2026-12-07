"""Retire absent historical incidents without inventing execution progress."""

import json
import time

import card_agent_repair_watch_store as store


def retire(db, identity, reason, *, now=None):
    now = time.time() if now is None else now
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('record an operator retirement reason of 1 to 2000 characters')
    if store.setting(db, 'enabled', True) or db.execute("SELECT 1 FROM turns WHERE status='running'").fetchone():
        raise ValueError('pause and drain supervisor model turns before retirement')
    snapshot = store.setting(db, 'last_snapshot', {})
    if not 0 <= now - snapshot.get('observed_at', 0) <= 90:
        raise ValueError('retirement requires a fresh successful snapshot')
    row = db.execute('SELECT * FROM incidents WHERE id=?', (identity,)).fetchone()
    if (not row or row['scope'] != 'global' or row['present'] or row['status'] == 'running'
            or snapshot.get('active_leases') != 0 or snapshot.get('control', {}).get('leasing_paused') != 0
            or not snapshot.get('optimistic') or 'ActiveState=inactive' not in snapshot.get('service', '')
            or any(item.get('scope') == 'global' for item in snapshot.get('failures', []))):
        raise ValueError('only an absent incident from an inactive, unpaused legacy coordinator can retire')
    if row['status'] == 'resolved':
        return {'status': 'resolved', 'incident': identity, 'resolution': json.loads(row['resolution'])}
    resolution = {'kind': 'operator-retired', 'at': now, 'reason': reason.strip(),
                  'snapshot_at': snapshot['observed_at'], 'original_payload': json.loads(row['payload']),
                  'tries': row['tries'], 'acceptance_credit': False}
    db.execute("UPDATE incidents SET status='resolved',resolution=? WHERE id=?", (json.dumps(resolution), identity))
    return {'status': 'resolved', 'incident': identity, 'resolution': resolution}
