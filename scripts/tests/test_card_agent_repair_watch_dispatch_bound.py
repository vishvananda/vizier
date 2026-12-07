"""The supervisor's dispatch projection stays bounded as dispatch history grows without end."""
import json
import sqlite3
import time
import unittest

import card_agent_repair_watch_read as reader


class DispatchBoundTests(unittest.TestCase):
    def test_old_completed_launches_leave_the_projection_and_the_read_continues(self):
        """On 2026-10-03 16:00 dispatch history passed 16,384 rows and every supervisor read failed from then on."""
        db = sqlite3.connect(':memory:')
        db.row_factory = sqlite3.Row
        db.execute('CREATE TABLE packets(id TEXT, status TEXT, job TEXT, digest TEXT, candidate TEXT)')
        db.execute('CREATE TABLE history(id INTEGER PRIMARY KEY, at REAL, kind TEXT, payload TEXT)')
        now = time.time()
        rows = []
        for number in range(6000):   # 18,000 rows of completed launches
            token = f'done-{number}'
            for kind in ('intended', 'started', 'completed'):
                rows.append((now - 86400, 'editor-dispatch-' + kind, json.dumps({'token': token, 'job_id': 'p'})))
        rows.append((now, 'editor-dispatch-intended', json.dumps({'token': 'fresh', 'job_id': 'q', 'digest': 'd'})))
        db.executemany('INSERT INTO history(at, kind, payload) VALUES (?, ?, ?)', rows)
        result = reader.dispatch_snapshot(db, {'database': '/staging.sqlite', 'worktree': '/w',
                                               'executor_commit': 'a' * 40}, now=now)
        complete = [entry for entry in result if entry['status'] == 'complete']
        self.assertEqual(len(complete), reader.RECENT_COMPLETIONS)
        self.assertEqual(min(int(entry['token'].split('-')[1]) for entry in complete), 6000 - reader.RECENT_COMPLETIONS)
        self.assertEqual([(entry['token'], entry['status']) for entry in result if entry['status'] != 'complete'],
                         [('fresh', 'starting')])


class RecentEventsTests(unittest.TestCase):
    def test_large_event_payloads_are_replaced_by_their_size(self):
        """On 2026-10-06 forty 10 MB campaign intents made the probe miss its 40 s timeout."""
        db = sqlite3.connect(':memory:')
        db.row_factory = sqlite3.Row
        db.execute('CREATE TABLE events(id INTEGER PRIMARY KEY, entity_type TEXT, entity_id TEXT, event_type TEXT,'
                   ' payload_json TEXT, created_at TEXT)')
        big = json.dumps({'manifest': 'x' * (reader.EVENT_PAYLOAD_LIMIT + 1)})
        db.execute("INSERT INTO events VALUES (1,'lane','a','small','{\"ok\": true}','t')")
        db.execute("INSERT INTO events VALUES (2,'optimistic-campaign','c','campaign-cohort-intended',?,'t')", (big,))
        events = reader.recent_events(db)
        self.assertEqual([event['id'] for event in events], [2, 1])
        self.assertIsNone(events[0]['payload_json'])
        self.assertEqual(events[0]['payload_bytes'], len(big))
        self.assertEqual((events[1]['payload_json'], 'payload_bytes' in events[1]), ('{"ok": true}', False))


if __name__ == '__main__':
    unittest.main()
