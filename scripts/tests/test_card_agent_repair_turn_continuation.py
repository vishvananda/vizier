import tempfile
import unittest
from pathlib import Path

import card_agent_repair_watch_store as store


class TurnContinuationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.db = store.connect(Path(self.temp.name)/'repair.sqlite')
        self.addCleanup(self.db.close)
        store.observe(self.db, {'failures': [{'scope':'batch:a','reason':'needs proof'}],
                                'progress': {'batch:a': []}})

    def turn(self):
        return store.begin(self.db, store.pending(self.db, now=10**12), Path(self.temp.name))

    def exhaust(self):
        for _ in range(3):
            store.finish(self.db, self.turn(), cooldown=0)

    def row(self):
        return self.db.execute('SELECT * FROM incidents').fetchone()

    def test_active_grant_survives_finish_and_allows_only_one_more_turn(self):
        for _ in range(2):
            store.finish(self.db, self.turn(), cooldown=0)
        active = self.turn()
        store.grant_turn(self.db, 'Tested comparator; next run checks the retained catalog mapping.')
        store.finish(self.db, active, cooldown=0)
        self.assertEqual('verifying', self.row()['status'])
        store.finish(self.db, self.turn(), cooldown=0)
        self.assertEqual(('parked',4), (self.row()['status'], self.row()['tries']))
        self.assertEqual([], store.pending(self.db, now=10**12))
        receipt = store.status(self.db)['continuation_receipts'][0]['changes'][0]
        self.assertEqual((3,3,4), (receipt['tries'],receipt['prior_limit'],receipt['limit']))

    def test_parked_grant_retains_attempts_and_never_claims_resolution(self):
        self.exhaust()
        store.grant_turn(self.db, 'New tested repair, one verification turn.')
        self.assertEqual(('pending',3,None), (self.row()['status'],self.row()['tries'],self.row()['resolution']))
        store.finish(self.db, self.turn(), cooldown=0)
        self.assertEqual('parked', self.row()['status'])

    def test_duplicate_grant_does_not_stack_and_empty_reason_fails(self):
        self.exhaust()
        store.grant_turn(self.db, 'Retained new evidence.')
        store.grant_turn(self.db, 'Same next turn still pending.')
        self.assertEqual(4, store.allowance(self.db, self.row()['id']))
        with self.assertRaises(ValueError):
            store.grant_turn(self.db, ' ')


if __name__ == '__main__':
    unittest.main()
