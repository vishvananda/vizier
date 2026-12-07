"""An operator dissolves a blocked integration batch: the members it names are released, the rest return to the pool."""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import unittest

import card_agent_optimistic as staging
import card_agent_optimistic_release as release
from card_agent_fixtures import OPTIMISTIC as fixtures

SCRIPTS = Path(__file__).resolve().parents[1]


class DissolveBatchTests(unittest.TestCase):
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job
    candidate = fixtures.OptimisticTests.candidate

    def setUp(self):
        fixtures.OptimisticTests.setUp(self)
        self.alpha, self.beta = self.job(), self.job('beta', 2)
        for job in (self.alpha, self.beta):
            staging.admit(self.db, job)
        for number, job in enumerate((self.alpha, self.beta)):
            self.candidate(job, f'edit {number}\n')
        self.batch = staging.freeze(self.db, [self.alpha['job_id'], self.beta['job_id']], self.base, self.root / 'batch')

    def block(self):
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'integration-blocked', {'batch': self.batch, 'reason': 'a frozen packet lacks the authority'})

    def dissolve(self, released=None, **overrides):
        return release.dissolve_batch(self.db, self.batch, released or [self.alpha['job_id']], **{
            'approved_by': 'operator', 'reason': 'the foundation needs wire changes it never claimed', **overrides})

    def rows(self):
        with closing(staging.connect(self.db)) as db:
            batch = db.execute('SELECT status,manifest FROM batches WHERE id=?', (self.batch,)).fetchone()
            packets = {r['id']: (r['status'], r['candidate'] is not None)
                       for r in db.execute('SELECT id,status,candidate FROM packets')}
            reserved = {r[0] for r in db.execute('SELECT packet FROM reservations')}
            kinds = [r[0] for r in db.execute('SELECT kind FROM history ORDER BY id')]
        return batch, packets, reserved, kinds

    def test_only_a_blocked_batch_is_dissolved(self):
        with self.assertRaisesRegex(ValueError, 'reported blocked'):
            self.dissolve()
        self.block()
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'integration-unblocked', {'batch': self.batch, 'reason': 'runtime repaired'})
        with self.assertRaisesRegex(ValueError, 'reported blocked'):
            self.dissolve()
        batch, packets, _, _ = self.rows()
        self.assertEqual((batch['status'], packets[self.alpha['job_id']][0]), ('frozen', 'consolidating'))

    def test_it_releases_the_named_members_and_returns_the_rest_to_the_pool(self):
        self.block()
        with self.assertRaisesRegex(ValueError, 'not members'):
            self.dissolve(['corpus-ev-nobody'])
        result = self.dissolve()
        batch, packets, reserved, kinds = self.rows()
        self.assertEqual(batch['status'], 'dissolved')
        dissolution = json.loads(batch['manifest'])['dissolution']
        self.assertEqual((dissolution['released'], dissolution['kept'], dissolution['approved_by']),
                         ([self.alpha['job_id']], [self.beta['job_id']], 'operator'))
        self.assertEqual(packets[self.alpha['job_id']], ('released', True))   # evidence stays
        self.assertEqual(packets[self.beta['job_id']], ('reviewed', True))
        self.assertEqual(reserved, {self.beta['job_id']})
        self.assertEqual((result['status'], result['kept'], result['released'][0]['status']),
                         ('dissolved', [self.beta['job_id']], 'released'))
        self.assertEqual(kinds[-2:], ['batch-dissolved', 'packet-released-dissolved'])
        with closing(staging.connect(self.db)) as db:
            event = json.loads(db.execute("SELECT payload FROM history WHERE kind='packet-released-dissolved'").fetchone()[0])
            self.assertEqual((event['batch'], event['contract']), (self.batch, release.DISSOLVED_CONTRACT))
            self.assertIn(self.alpha['job_id'], release.retired(db))
        # A rerun completes nothing more and refuses a different list; the kept packet freezes again as usual.
        again = self.dissolve()
        self.assertEqual(again['released'], [{'job_id': self.alpha['job_id'], 'status': 'released'}])
        with self.assertRaisesRegex(ValueError, 'same list'):
            self.dissolve([self.beta['job_id']])
        successor = staging.freeze(self.db, [self.beta['job_id']], self.base, self.root / 'batch-2')
        self.assertNotEqual(successor, self.batch)

    def test_a_retarget_successor_is_dissolved_past_its_superseded_predecessor(self):
        """Batch 8da0711d (2026-10-07) was the retarget successor of d8cabb37: the predecessor, target-superseded,
        still listed the imprint foundation, and the release refused it as "in an integration batch"."""
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute('SELECT * FROM batches WHERE id=?', (self.batch,)).fetchone()
            columns = [key for key in row.keys() if key not in ('id', 'status')]
            db.execute(f"INSERT INTO batches (id, status, {', '.join(columns)}) VALUES (?, 'target-superseded', "
                       f"{', '.join('?' * len(columns))})", ('predecessor', *[row[key] for key in columns]))
        self.block()
        result = self.dissolve()
        self.assertEqual(result['released'][0]['status'], 'released')
        _, packets, _, _ = self.rows()
        self.assertEqual(packets[self.alpha['job_id']], ('released', True))

    def test_a_dissolved_successor_still_reads_its_retarget_history(self):
        """`status` read dissolved successor 8da0711d's manifest with its dissolution record, found no history
        under that digest and raised: every discovery sweep failed from 10:07 UTC on 2026-10-07."""
        import card_agent_optimistic_retarget as retarget
        manifest = {'packets': [], retarget.KEY: {'prior_batch': 'predecessor'}}
        event = {'batch': staging.digest(manifest)[:24], 'reconciliation': manifest[retarget.KEY]}
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, retarget.EVENT, event)
        with closing(staging.connect(self.db)) as db:
            dissolved = {**manifest, 'dissolution': {'released': ['alpha']}}
            self.assertEqual(retarget.transition(db, dissolved), (retarget.EVENT, event))

    def test_a_member_named_for_release_never_returns_to_the_pool(self):
        """The composer freezes reviewed packets: on 2026-10-07 it re-froze all eight members of dissolved batch
        8da0711d seven seconds after the dissolution, before the imprint foundation's release had run."""
        self.block()
        from unittest import mock
        with mock.patch.object(release, '_release', side_effect=ValueError('release interrupted')):
            with self.assertRaisesRegex(ValueError, 'release interrupted'):
                self.dissolve()
        batch, packets, _, _ = self.rows()
        self.assertEqual(batch['status'], 'dissolved')
        self.assertEqual(packets[self.alpha['job_id']], ('consolidating', True))   # not for the composer
        self.assertEqual(packets[self.beta['job_id']], ('reviewed', True))
        with closing(staging.connect(self.db)) as db:
            reviewed = {r[0] for r in db.execute("SELECT id FROM packets WHERE status='reviewed'")}
        self.assertEqual(reviewed, {self.beta['job_id']})
        again = self.dissolve()   # the rerun completes the release
        self.assertEqual(again['released'][0]['status'], 'released')
        self.assertEqual(self.rows()[1][self.alpha['job_id']], ('released', True))

    def test_the_command_line_dissolves_a_blocked_batch(self):
        self.block()
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.db), 'dissolve-batch',
             self.batch, '--release', self.alpha['job_id'], '--approved-by', 'operator', '--reason', 'needs a foundation'],
            check=True, capture_output=True, text=True).stdout
        self.assertEqual(json.loads(output)['kept'], [self.beta['job_id']])


if __name__ == '__main__':
    unittest.main()
