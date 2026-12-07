from contextlib import closing
import json
import sys
import types
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_diagnostic as diagnostic
import test_card_agent_optimistic_scope as fixtures


class DiagnosticTests(unittest.TestCase):
    def setUp(self):
        f = self.f = fixtures.ScopeTests()
        f.setUp()
        self.addCleanup(f.doCleanups)
        self.db, self.batch = f.f.db, f.batch
        self.evidence = f.f.root / 'failed-validation'
        self.evidence.mkdir()
        staging.git(f.f.repo, 'worktree', 'add', '--detach', str(self.evidence / 'source'), f.receipt['commit'])
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'combined-validation-failed', {'batch': self.batch,
                'evidence': str(self.evidence), 'receipt': f.receipt, 'error': 'retained hash mismatch'})
        self.output = f.f.root / 'diagnostic'

    def run_diagnostic(self, inspector):
        module = types.SimpleNamespace(inspect=inspector)
        with patch.dict(sys.modules, {'card_agent_vocabulary_diagnostic': module}):
            return diagnostic.diagnose(self.db, self.batch, self.output)

    def test_diagnostic_retains_failure_without_changing_authority_or_status(self):
        with closing(staging.connect(self.db)) as db:
            before = {t: [tuple(r) for r in db.execute('SELECT * FROM '+t)]
                      for t in ('packets', 'reservations', 'batches', 'staging_config')}
        result = self.run_diagnostic(lambda *a, **k: {'diagnostic_only': True})
        self.assertFalse(result['acceptance_authority'])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(before, {t: [tuple(r) for r in db.execute('SELECT * FROM '+t)] for t in before})
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='combined-validation-failed'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='vocabulary-diagnostic-completed'").fetchone()[0], 1)

    def test_owner_pause_and_changed_source_fail_before_execution(self):
        def unexpected(*args, **kwargs):
            self.fail('inspector must not execute')
        with closing(staging.connect(self.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError, 'owner pause'):
            self.run_diagnostic(unexpected)
        with closing(staging.connect(self.db)) as db, db:
            db.execute('UPDATE staging_config SET paused=0')
        (self.evidence / 'source' / 'untracked').write_text('changed')
        with self.assertRaisesRegex(ValueError, 'clean'):
            self.run_diagnostic(unexpected)

    def test_export_failure_is_retained_and_never_passes_validation(self):
        def fail(*args, **kwargs):
            raise RuntimeError('export unavailable')
        with self.assertRaisesRegex(RuntimeError, 'export unavailable'):
            self.run_diagnostic(fail)
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM batches WHERE id=?', (self.batch,)).fetchone()[0], 'review-required')
            event = json.loads(db.execute("SELECT payload FROM history WHERE kind='vocabulary-diagnostic-failed'").fetchone()[0])
            self.assertFalse(event['acceptance_authority'])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='combined-validation-passed'").fetchone()[0], 0)
