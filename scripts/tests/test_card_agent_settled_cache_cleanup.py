"""Settled source cleanup is independent of other batches and retains proofs."""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import card_agent_cache_guard as guard
import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_settled_cache_cleanup as cleanup
import card_agent_store as store
import test_card_agent_optimistic_cache_cleanup as fixtures


class SettledCleanupTests(unittest.TestCase):
    refresh = fixtures.CleanupTests.refresh
    result = fixtures.CleanupTests.result

    def setUp(self):
        fixtures.CleanupTests.setUp(self)
        self.config = {'database': str(self.database), 'legacy_database': str(self.legacy),
                       'state_dir': str(self.root / 'integrator')}
        directory = Path(self.config['state_dir']) / 'worktrees/batch-validation-fixture'
        directory.mkdir(parents=True)
        staging.git(self.repo, 'worktree', 'move', str(self.source), str(directory / 'source'))
        (self.directory / 'report.json').rename(directory / 'report.json')
        self.directory, self.source = directory, directory / 'source'
        self.cache = self.source / 'target/debug'
        (self.source / 'Cargo.toml').write_text('[workspace]\n')
        for name in ('verify', 'verify-checks', 'verify-minimal', 'fast', 'generated'):
            path = self.source / 'target' / name
            path.mkdir(exist_ok=True)
            (path / 'sentinel').write_text('retained unless managed')
        self.binding['stage'] = 'validation'
        self.binding['reservation']['owner']['stage'] = f'optimistic-validation:{self.database}:batch'
        with closing(store.connect(self.legacy)) as db, db:
            for row in db.execute("SELECT id,payload_json FROM events WHERE entity_type='fleet-resource'").fetchall():
                db.execute('UPDATE events SET payload_json=? WHERE id=?',
                    (row['payload_json'].replace('optimistic-diagnostic:', 'optimistic-validation:'), row['id']))
        with closing(staging.connect(self.database)) as db, db:
            db.execute('DELETE FROM history')
            db.execute("UPDATE batches SET status='settled' WHERE id='batch'")
            staging.record(db, 'fleet-resource-reserved', self.binding)
            staging.record(db, 'combined-validation-started', {'batch': 'batch', 'receipt': {}, 'fleet_resource': self.binding})
            staging.record(db, 'combined-validation-evidence', {'batch': 'batch', 'directory': str(directory), 'receipt': {}})
            staging.record(db, 'combined-validation-passed', {'batch': 'batch'})
            staging.record(db, 'fleet-resource-released', {**self.binding, 'quiescence': self.proof})
            staging.record(db, 'batch-settled', {'batch': 'batch'})

    def release(self, **kwargs):
        return cleanup.release(self.config, 'batch', **kwargs)

    def reserve(self, stage):
        owner = {**self.binding['reservation']['owner'], 'attempt': 'new-token', 'stage': stage}
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            fleet.reserve(db, 'new-token', owner, {'validator': 1, 'integration': 1}, authority='authority')

    def test_other_batch_can_run_while_exact_released_cache_is_pruned(self):
        self.reserve(f'optimistic-integrator:{self.database}:other:r1')
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO batches VALUES('other','{}','validating',?,'{}')", (str(self.root / 'other'),))
        lock = self.cache / '.cargo-lock'
        lock.write_text('original inode')
        inode = lock.stat().st_ino
        before = staging.git(self.source, 'status', '--porcelain')
        result = self.release()
        self.assertEqual(result['status'], 'complete', result)
        self.assertEqual(len(result['released']), 1)
        self.assertFalse((self.cache / 'compiled').exists())
        self.assertEqual(lock.stat().st_ino, inode)
        for name in ('verify', 'fast', 'generated'):
            self.assertTrue((self.source / 'target' / name / 'sentinel').is_file())
        self.assertTrue((self.source / 'target/release/preserved').is_file())
        self.assertTrue((self.directory / 'report.json').is_file())
        self.assertEqual(staging.git(self.source, 'status', '--porcelain'), before)
        self.assertEqual(self.release()['status'], 'complete')

    def test_planning_is_readonly_and_active_reader_retains_cache(self):
        with closing(staging.connect(self.database)) as db:
            before = '\n'.join(db.iterdump())
        self.assertEqual(self.release(dry_run=True)['status'], 'planned')
        with closing(staging.connect(self.database)) as db:
            self.assertEqual('\n'.join(db.iterdump()), before)
        self.assertFalse((self.source / 'target' / guard.USE_LOCK).exists())
        with guard.use(self.source):
            result = self.release()
        self.assertEqual(result['status'], 'retained', result)
        self.assertEqual(result['retained'][0]['pruning']['status'], 'busy')
        self.assertTrue((self.cache / 'compiled').is_file())

    def test_current_batch_resource_or_missing_release_never_prunes(self):
        self.reserve(f'optimistic-preflight:{self.database}:batch:r2')
        result = self.release()
        self.assertEqual(result['status'], 'retained')
        self.assertIn('resource ownership', result['reason'])
        self.assertTrue((self.cache / 'compiled').is_file())
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            owner = fleet.records(db)['new-token']['reservation']['owner']
            fleet.release(db, 'new-token', owner, self.proof)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("DELETE FROM history WHERE kind='fleet-resource-released'")
        result = self.release()
        self.assertEqual(result['status'], 'retained')
        self.assertTrue((self.cache / 'compiled').is_file())

    def test_references_and_undocumented_settlement_preserve_cache(self):
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'retained-proof', {'path': str(self.source / 'target/verify-checks/sentinel')})
        self.assertEqual(self.release()['status'], 'retained')
        self.assertTrue((self.cache / 'compiled').is_file())
        with closing(staging.connect(self.database)) as db, db:
            db.execute("DELETE FROM history WHERE kind IN ('retained-proof','batch-settled')")
        self.assertEqual(self.release()['status'], 'retained')
        self.assertTrue((self.cache / 'compiled').is_file())

    def test_source_or_ownership_errors_are_reported_after_settlement(self):
        with patch.object(cleanup, 'checked_source', side_effect=subprocess.CalledProcessError(1, ['git'])):
            result = self.release()
        self.assertEqual(result['status'], 'retained')
        self.assertTrue((self.cache / 'compiled').is_file())
        outside = self.root / 'outside'
        outside.mkdir()
        (outside / 'retained').write_text('outside')
        self.cache.rename(self.cache.with_name('retained-debug'))
        self.cache.symlink_to(outside, target_is_directory=True)
        self.assertEqual(self.release()['status'], 'retained')
        self.assertEqual((outside / 'retained').read_text(), 'outside')


if __name__ == '__main__':
    unittest.main()
