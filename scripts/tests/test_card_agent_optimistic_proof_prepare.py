from contextlib import closing
import json
import tempfile
import unittest
from unittest.mock import patch
import card_agent_optimistic as staging
import card_agent_optimistic_proof_prepare as proof
import test_card_agent_optimistic_scope as fixtures


class ProofPreparationTests(unittest.TestCase):
    def setUp(self):
        f = self.f = fixtures.ScopeTests(); f.setUp(); self.addCleanup(f.doCleanups)
        self.output = f.f.root / 'proof-source'

    def prepare(self, normalizer=lambda *args: []):
        with patch.object(proof, 'normalize', side_effect=normalizer):
            return proof.prepare(self.f.f.db, self.f.batch, self.output,
                expected_receipt_digest=staging.digest(self.f.receipt), reason='Prepare exact successor proof inputs')

    def snapshot(self):
        with closing(staging.connect(self.f.f.db)) as db:
            return {t: [tuple(r) for r in db.execute('SELECT * FROM ' + t)]
                    for t in ('packets', 'reservations', 'batches', 'staging_config')}

    def test_retains_exact_proposal_without_acceptance_or_queue_changes(self):
        before = self.snapshot()
        result = self.prepare()
        self.assertEqual(result['proposal_commit'], self.f.receipt['commit'])
        self.assertEqual(result['source_commit'], self.f.receipt['commit'])
        self.assertFalse(result['acceptance_authority'])
        self.assertEqual(before, self.snapshot())
        with closing(staging.connect(self.f.f.db)) as db:
            event = json.loads(db.execute('SELECT payload FROM history WHERE kind=?', (proof.PREFIX+'-completed',)).fetchone()[0])
        self.assertEqual(event['artifact'], proof.reports.describe(self.output/'prepared.json'))

    def test_history_verifier_rejects_tampered_artifact(self):
        result = self.prepare()
        with closing(staging.connect(self.f.f.db)) as db:
            event = db.execute('SELECT id FROM history WHERE kind=?', (proof.PREFIX+'-completed',)).fetchone()[0]
        self.assertEqual(result['preparation_event'],event)
        self.assertEqual(proof.verify(self.f.f.db,self.f.batch,event),result)
        (self.output/'prepared.json').write_text('{}')
        with self.assertRaisesRegex(ValueError, 'digest changed'):
            proof.verify(self.f.f.db,self.f.batch,event)

    def test_changed_source_rejected_before_normalization(self):
        (self.f.f.root / 'merge' / 'untracked').write_text('changed')
        with self.assertRaisesRegex(ValueError, 'source changed'):
            self.prepare(lambda *args: self.fail('must not run'))
        self.assertFalse(self.output.exists())

    def test_historical_preparation_survives_validation_without_new_credit(self):
        result = self.prepare()
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute("UPDATE batches SET status='validating'")
        with self.assertRaisesRegex(ValueError, 'idle sealed'):
            proof.verify(self.f.f.db,self.f.batch,result['preparation_event'])
        retained = proof.verify(self.f.f.db,self.f.batch,result['preparation_event'],historical=True)
        self.assertEqual(retained,result)
        self.assertFalse(retained['acceptance_authority'])

    def test_historical_preparation_rejects_superseded_or_unsealed_source(self):
        result = self.prepare()
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute("UPDATE batches SET status='scope-superseded'")
        with self.assertRaisesRegex(ValueError, 'unsuperseded'):
            proof.verify(self.f.f.db,self.f.batch,result['preparation_event'],historical=True)
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute("UPDATE batches SET status='validating'")
            db.execute("DELETE FROM history WHERE kind='consolidation-sealed'")
        with self.assertRaisesRegex(ValueError, 'immutable history'):
            proof.verify(self.f.f.db,self.f.batch,result['preparation_event'],historical=True)

    def test_historical_preparation_still_requires_card_reservations(self):
        result = self.prepare()
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute("UPDATE batches SET status='validating'")
            db.execute('DELETE FROM reservations')
        with self.assertRaisesRegex(ValueError, 'reservation'):
            proof.verify(self.f.f.db,self.f.batch,result['preparation_event'],historical=True)

    def test_owner_pause_and_lost_reservation_rejected(self):
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError, 'owner pause'): self.prepare()
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=0')
            db.execute('DELETE FROM reservations')
        with self.assertRaisesRegex(ValueError, 'reservation'): self.prepare()

    def test_failure_retains_attempt_and_source(self):
        def fail(*args): raise ValueError('generator failed')
        with self.assertRaisesRegex(ValueError, 'generator failed'): self.prepare(fail)
        self.assertTrue((self.output/'source').is_dir())
        with closing(staging.connect(self.f.f.db)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM history WHERE kind=?', (proof.PREFIX+'-failed',)).fetchone()[0],1)
            self.assertEqual(db.execute('SELECT status FROM batches WHERE id=?',(self.f.batch,)).fetchone()[0], 'review-required')

    def test_proposal_change_during_preparation_rejects_completion(self):
        def change(*args):
            with closing(staging.connect(self.f.f.db)) as db, db:
                db.execute("UPDATE batches SET status='validating'")
            return []
        with self.assertRaisesRegex(ValueError, 'idle sealed'): self.prepare(change)
        self.assertFalse((self.output/'prepared.json').exists())

    def test_allowance_is_retained_and_not_reset_after_failures(self):
        with closing(staging.connect(self.f.f.db)) as db, db:
            for attempt in range(proof.MAX_PREPARATIONS):
                staging.record(db, proof.PREFIX+'-started', {'batch':self.f.batch,
                    'receipt_digest':staging.digest(self.f.receipt),'attempt':attempt+1})
        with self.assertRaisesRegex(ValueError, 'allowance exhausted'): self.prepare()
        self.assertFalse(self.output.exists())

    def test_missing_seal_history_rejected(self):
        with closing(staging.connect(self.f.f.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='consolidation-sealed'")
        with self.assertRaisesRegex(ValueError, 'immutable history'): self.prepare()

    def test_stale_receipt_rejected(self):
        with self.assertRaisesRegex(ValueError, 'sealed proposal changed'):
            proof.prepare(self.f.f.db,self.f.batch,self.output,expected_receipt_digest='0'*64,reason='Bounded preparation')

    def test_final_normalization_still_runs_characterization(self):
        import types
        from pathlib import Path
        execution=proof.execution
        epoch=types.SimpleNamespace(publication_command=lambda:('publication',),
            test_inventory_command=lambda *a:('inventory',))
        receipt={'commit':'proposal','manifest':{'packets':[],'target':'base'}}
        with tempfile.TemporaryDirectory() as directory, patch.object(execution,'module',return_value=epoch), patch.object(execution,'run_normalization',return_value=[]) as run, patch.object(staging,'git',return_value='normalized'):
            evidence = Path(directory)
            execution.normalize_publication(receipt,Path('/source'),evidence)
            commands = run.call_args.args[0]
            self.assertEqual(commands[:2],[('publication',),('inventory',)])
            self.assertEqual(len(commands),3)
            self.assertEqual(Path(commands[2][1]).name,'card_agent_integrator_characterization.py')
            self.assertEqual(json.loads(Path(commands[2][-1]).read_text()),receipt['manifest'])
        self.assertEqual(receipt['proposal_commit'],'proposal')

if __name__=='__main__':unittest.main()
