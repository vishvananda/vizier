from contextlib import closing
import json
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_cache_cleanup as cleanup
import card_agent_store as store
import test_card_agent_optimistic_reassessment_transport as fixtures


class CleanupTests(unittest.TestCase):
    refresh = fixtures.TransportTests.refresh
    result = fixtures.TransportTests.result

    def setUp(self):
        fixtures.TransportTests.setUp(self)
        self.database, self.legacy, self.root = self.database.resolve(), self.legacy.resolve(), self.root.resolve()
        self.directory = self.root / 'old-proof'
        self.directory.mkdir()
        self.source = self.directory / 'source'
        staging.git(self.repo, 'worktree', 'add', '--detach', str(self.source), self.base)
        (self.source / '.gitignore').write_text('/target/\n')
        self.cache = self.source / 'target/debug'
        self.cache.mkdir(parents=True)
        (self.cache / 'compiled').write_text('regenerable')
        (self.source / 'target/release').mkdir()
        (self.source / 'target/release/preserved').write_text('release')
        (self.directory / 'report.json').write_text('{}')
        owner = {'stage': f'optimistic-diagnostic:{self.database}:batch', 'attempt': 'cache-token',
                 'host': platform.node(), 'executor': self.plan['workflow_commit']}
        self.proof = {'stopped': True, 'evidence': json.dumps({'groups': [], 'no_bounded_child_started': True})}
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            reservation = fleet.reserve(db, 'cache-token', owner, {'validator': 1, 'integration': 1}, authority='authority')
            fleet.release(db, 'cache-token', owner, self.proof)
        self.binding = {'legacy_database': str(self.legacy), 'database': str(self.database), 'stage': 'diagnostic',
                        'identity': 'batch', 'reservation': reservation}
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO batches VALUES('batch','{}','scope-superseded',?,'{}')", (str(self.root / 'current'),))
            staging.record(db, 'fleet-resource-reserved', self.binding)
            started = {'batch': 'batch', 'directory': str(self.directory), 'fleet_resource': self.binding}
            staging.record(db, 'vocabulary-proof-source-started', started)
            staging.record(db, 'vocabulary-proof-source-failed', {**started, 'error': 'failed normalization'})
            staging.record(db, 'fleet-resource-released', {**self.binding, 'quiescence': self.proof})

    def plan_cleanup(self):
        return cleanup.plan(self.database, self.legacy)

    def apply_cleanup(self, plan):
        return cleanup.apply(plan, authority='authority', reason='recover checked idle cache')

    def test_exact_cleanup_preserves_sources_reports_release_and_replay(self):
        plan = self.plan_cleanup()
        self.assertEqual(len(plan['targets']), 1, plan['skipped'])
        result = self.apply_cleanup(plan)
        self.assertEqual(result['removed'], [str(self.cache)])
        self.assertFalse(self.cache.exists())
        self.assertTrue((self.directory / 'report.json').is_file())
        self.assertTrue((self.source / 'target/release/preserved').is_file())
        self.assertTrue((self.source / '.git').exists())
        self.assertEqual(self.apply_cleanup(plan), result)

    def test_legacy_or_staging_release_missing_blocks(self):
        with closing(staging.connect(self.database)) as db, db:
            db.execute("DELETE FROM history WHERE kind='fleet-resource-released'")
        self.assertFalse(self.plan_cleanup()['targets'])

    def test_validation_source_superseded_eligible_but_latest_current_refused(self):
        binding = json.loads(json.dumps(self.binding).replace('optimistic-diagnostic:', 'optimistic-validation:'))
        binding['stage'] = 'validation'
        with closing(store.connect(self.legacy)) as db, db:
            rows = db.execute("SELECT id,payload_json FROM events WHERE entity_type='fleet-resource'").fetchall()
            for row in rows:
                db.execute('UPDATE events SET payload_json=? WHERE id=?',
                    (row['payload_json'].replace('optimistic-diagnostic:', 'optimistic-validation:'), row['id']))
        with closing(staging.connect(self.database)) as db, db:
            db.execute('DELETE FROM history')
            staging.record(db, 'fleet-resource-reserved', binding)
            staging.record(db, 'combined-validation-started', {'batch': 'batch', 'receipt': {}, 'fleet_resource': binding})
            staging.record(db, 'combined-validation-evidence', {'batch': 'batch', 'directory': str(self.directory), 'receipt': {}})
            staging.record(db, 'combined-validation-failed', {'batch': 'batch', 'evidence': str(self.directory), 'receipt': {}})
            staging.record(db, 'fleet-resource-released', {**binding, 'quiescence': self.proof})
        self.assertEqual(len(self.plan_cleanup()['targets']), 1)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE batches SET status='validation-failed'")
        self.assertFalse(self.plan_cleanup()['targets'])

    def test_plan_is_readonly_and_legacy_artifact_reference_blocks(self):
        with closing(staging.connect(self.database)) as db:
            before = '\n'.join(db.iterdump())
        self.plan_cleanup()
        with closing(staging.connect(self.database)) as db:
            self.assertEqual('\n'.join(db.iterdump()), before)
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO artifacts VALUES('cache-proof','application/json',1,?,'old')", ((self.cache / 'compiled').as_uri(),))
        self.assertFalse(self.plan_cleanup()['targets'])

    def test_active_worker_and_current_source_block(self):
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE batches SET status='validating'")
        self.assertFalse(self.plan_cleanup()['targets'])
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE batches SET status='scope-superseded',worktree=?", (str(self.source),))
        self.assertFalse(self.plan_cleanup()['targets'])

    def test_new_active_resource_between_plan_and_apply_blocks(self):
        plan = self.plan_cleanup()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            owner = {**self.binding['reservation']['owner'], 'attempt': 'new-token'}
            fleet.reserve(db, 'new-token', owner, {'validator': 1, 'integration': 1}, authority='authority')
        with self.assertRaisesRegex(ValueError, 'active staging worker'):
            self.apply_cleanup(plan)
        self.assertTrue(self.cache.exists())

    def test_remote_integration_or_preflight_owner_blocks_idle_cleanup(self):
        plan = self.plan_cleanup()
        for stage in ('integrator', 'preflight'):
            token = 'new-' + stage
            with self.subTest(stage=stage), closing(store.connect(self.legacy)) as db, db:
                db.execute('BEGIN IMMEDIATE')
                owner = {**self.binding['reservation']['owner'], 'attempt': token,
                         'stage': f'optimistic-{stage}:{self.database}:other-batch:r1'}
                fleet.reserve(db, token, owner, {'validator': 1, 'integration': 1}, authority='authority')
            with self.assertRaisesRegex(ValueError, 'active staging worker'):
                self.apply_cleanup(plan)
            with closing(store.connect(self.legacy)) as db, db:
                db.execute('BEGIN IMMEDIATE')
                fleet.release(db, token, owner, self.proof)
        self.assertTrue(self.cache.exists())

    def test_referenced_cache_artifact_never_removed(self):
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'retained-proof', {'artifact': {'path': str(self.cache / 'compiled')}})
        self.assertFalse(self.plan_cleanup()['targets'])

    def test_changed_inode_and_symlink_block(self):
        plan = self.plan_cleanup()
        self.cache.rename(self.source / 'target/old-debug')
        self.cache.mkdir()
        with self.assertRaisesRegex(ValueError, 'replaced'):
            self.apply_cleanup(plan)
        (self.cache / 'outside').symlink_to(self.directory / 'report.json')
        self.assertFalse(self.plan_cleanup()['targets'])

    def test_delete_before_receipt_crash_replays_missing_exact_cache(self):
        plan = self.plan_cleanup()
        remove = shutil.rmtree
        def interrupted(path):
            remove(path)
            raise OSError('simulated response lost after removal')
        with patch.object(cleanup.shutil, 'rmtree', side_effect=interrupted) as mocked:
            mocked.avoids_symlink_attacks = True
            with self.assertRaises(OSError):
                self.apply_cleanup(plan)
        result = self.apply_cleanup(plan)
        self.assertEqual(result['already_absent'], [str(self.cache)])
        with self.assertRaisesRegex(ValueError, 'authority or reason'):
            cleanup.apply(plan, authority='authority', reason='different intent')

    def test_wrong_authority_and_changed_source_refuse(self):
        plan = self.plan_cleanup()
        with self.assertRaisesRegex(ValueError, 'authority'):
            cleanup.apply(plan, authority='other', reason='wrong owner')
        (self.source / 'new-source.txt').write_text('current edits')
        with self.assertRaisesRegex(ValueError, 'source identity'):
            self.apply_cleanup(plan)

    def test_cli_help_has_no_live_action(self):
        command = Path(__file__).resolve().parents[1] / 'card-agent-optimistic-cache-cleanup.py'
        result = subprocess.run([sys.executable, str(command), '--help'], text=True, capture_output=True, check=True)
        self.assertIn('No age-based release', result.stdout)


if __name__ == '__main__':
    unittest.main()
