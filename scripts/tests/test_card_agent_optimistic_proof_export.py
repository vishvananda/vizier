from contextlib import closing
import json
import unittest
from unittest.mock import patch
import card_agent_optimistic as staging
import card_agent_optimistic_proof_export as export
import test_card_agent_optimistic_proof_prepare as fixtures


class ExportTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.ProofPreparationTests(); self.f.setUp(); self.addCleanup(self.f.doCleanups)
        self.prepared = self.f.prepare()
        self.output = self.f.f.f.root / 'export'

    def run_export(self, action=None):
        def success(source, directory, kind):
            directory.mkdir(); return {'source': source['source_commit']}
        with patch.object(export, 'execute', side_effect=action or success):
            return export.export(self.f.f.f.db, self.f.f.batch, self.output,
                event_id=self.prepared['preparation_event'], kind='graph', reason='Exact prepared graph export')

    def test_records_source_anchor_without_acceptance(self):
        before = self.f.snapshot()
        value = self.run_export()
        self.assertEqual(value['source_commit'], self.prepared['source_commit'])
        self.assertFalse(value['acceptance_authority'])
        self.assertEqual(before, self.f.snapshot())
        with closing(staging.connect(self.f.f.f.db)) as db:
            row=db.execute('SELECT payload FROM history WHERE id=?',(value['export_event'],)).fetchone()
        self.assertEqual(json.loads(row[0])['artifact'], value['artifact'])

    def test_tampered_preparation_never_executes(self):
        (self.f.output/'prepared.json').write_text('{}')
        with self.assertRaisesRegex(ValueError,'digest changed'):
            self.run_export(lambda *a: self.fail('must not execute'))

    def test_failure_preserves_allowance(self):
        def fail(*args): raise ValueError('transport stopped')
        for _ in range(export.MAX_ATTEMPTS):
            with self.assertRaisesRegex(ValueError,'transport stopped'): self.run_export(fail)
        with self.assertRaisesRegex(ValueError,'allowance exhausted'): self.run_export()
        with closing(staging.connect(self.f.f.f.db)) as db:
            self.assertEqual(db.execute('SELECT count(*) FROM history WHERE kind=?',(export.PREFIX+'-failed',)).fetchone()[0],2)

    def test_pause_blocks_export(self):
        with closing(staging.connect(self.f.f.f.db)) as db,db: db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError,'owner pause'): self.run_export()

    def test_source_change_during_export_retains_failure(self):
        def change(source,directory,kind):
            directory.mkdir(); (export.Path(source['source'])/'unexpected').write_text('changed'); return {}
        with self.assertRaisesRegex(ValueError,'source changed'): self.run_export(change)
        self.assertFalse((self.output/'checked-export.json').exists())

if __name__ == '__main__': unittest.main()
