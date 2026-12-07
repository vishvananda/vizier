from contextlib import closing
import copy
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest

import card_agent_optimistic_cutover as cutover
from test_card_agent_epoch_build import job


class CutoverTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.db = Path(self.temp.name) / 'legacy.sqlite'
        self.jobs = [job('LEG', name, f'00000000-0000-4000-8000-{i:012d}',
                         'crates/vizier-content-magic-compiler/src/oracle/shared.rs')
                     for i, name in enumerate(('alpha', 'beta'), 1)]
        self.owner = 'optimistic-canary-test'
        with closing(sqlite3.connect(self.db)) as db, db:
            db.executescript('''
                CREATE TABLE card_identities(oracle_id TEXT PRIMARY KEY, implementation_status TEXT);
                CREATE TABLE job_cards(job_id TEXT, oracle_id TEXT);
                CREATE TABLE claims(claim_key TEXT PRIMARY KEY, job_id TEXT);
                CREATE TABLE owner_reservations(claim_key TEXT PRIMARY KEY,owner TEXT,reason TEXT,
                    expires_epoch INTEGER,created_at TEXT,updated_at TEXT);
                CREATE TABLE events(id INTEGER PRIMARY KEY,entity_type TEXT,entity_id TEXT,
                    event_type TEXT,payload_json TEXT,created_at TEXT);
                CREATE TABLE outbox(event_id INTEGER,status TEXT,created_at TEXT,updated_at TEXT);
            ''')
            for packet in self.jobs:
                db.execute("INSERT INTO card_identities VALUES(?,'unsupported')", (packet['cards'][0]['oracle_id'],))

    def test_reserves_cards_not_shared_files_and_is_idempotent(self):
        value = cutover.reserve(self.db, self.jobs, self.owner)
        self.assertEqual(cutover.reserve(self.db, self.jobs, self.owner), value)
        with closing(sqlite3.connect(self.db)) as db:
            rows = db.execute('SELECT claim_key,owner FROM owner_reservations').fetchall()
            self.assertEqual(len(rows), 2)
            self.assertTrue(all(key.startswith('oracle:') and owner == self.owner for key, owner in rows))
            self.assertEqual(db.execute('SELECT COUNT(*) FROM events').fetchone()[0], 1)

    def test_existing_job_history_prevents_transfer_and_rolls_back(self):
        with closing(sqlite3.connect(self.db)) as db, db:
            db.execute('INSERT INTO job_cards VALUES(?,?)', ('existing', self.jobs[1]['cards'][0]['oracle_id']))
        with self.assertRaisesRegex(ValueError, 'history'):
            cutover.reserve(self.db, self.jobs, self.owner)
        with closing(sqlite3.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0], 0)

    def test_cannot_overwrite_another_owner_or_rebind_assignments(self):
        cutover.reserve(self.db, self.jobs, self.owner)
        with self.assertRaisesRegex(ValueError, 'owner'):
            cutover.reserve(self.db, self.jobs, 'optimistic-canary-other')
        revised = copy.deepcopy(self.jobs)
        revised[0]['contract_spec'] = 'A different implementation with valid requirements.'
        with self.assertRaisesRegex(ValueError, 'different assignments'):
            cutover.reserve(self.db, revised, self.owner)

    def test_changed_fence_is_not_repaired_by_idempotent_reserve(self):
        cutover.reserve(self.db, self.jobs, self.owner)
        with closing(sqlite3.connect(self.db)) as db, db:
            db.execute('UPDATE owner_reservations SET expires_epoch=3')
        with self.assertRaisesRegex(ValueError, 'changed'):
            cutover.reserve(self.db, self.jobs, self.owner)

    def test_verified_cards_cannot_enter_new_card_canary(self):
        with closing(sqlite3.connect(self.db)) as db, db:
            db.execute("UPDATE card_identities SET implementation_status='verified'")
        with self.assertRaisesRegex(ValueError, 'unimplemented'):
            cutover.reserve(self.db, self.jobs, self.owner)


if __name__ == '__main__':
    unittest.main()
