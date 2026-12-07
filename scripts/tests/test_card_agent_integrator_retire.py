"""A finished batch's worktree is removed on the worker's next tick; the newest settled batches stay."""

from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import card_agent_optimistic_integrator as integrator  # noqa: E402
import card_agent_optimistic_integrator_worker as worker  # noqa: E402


class RetiredBatchesTests(unittest.TestCase):
    def test_settled_and_superseded_batches_retire_except_the_newest_settled(self):
        db = sqlite3.connect(':memory:')
        db.execute('CREATE TABLE batches(id TEXT PRIMARY KEY,manifest TEXT NOT NULL,status TEXT NOT NULL,'
                   'worktree TEXT NOT NULL,receipt TEXT)')
        for number, status in enumerate(['settled', 'target-superseded', 'settled', 'conflict', 'settled',
                                         'scope-superseded', 'settled']):
            db.execute('INSERT INTO batches VALUES(?,?,?,?,NULL)', (f'{number:024x}', '{}', status, '/w'))
        self.assertEqual(integrator.retired_batches(db), ['000000000000000000000005', '000000000000000000000002',
                                                          '000000000000000000000001', '000000000000000000000000'])
        self.assertEqual(integrator.retired_batches(db, keep=0)[:2], ['000000000000000000000006',
                                                                       '000000000000000000000005'])
        self.assertEqual(integrator.retired_batches(db, bound=1), ['000000000000000000000005'])


class RetireWorktreesTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.state = Path(temporary.name) / 'state'
        repo = self.state / 'repo'
        repo.mkdir(parents=True)
        for command in (('init', '-q'), ('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q',
                                          '--allow-empty', '-m', 'base')):
            subprocess.run(('git', *command), cwd=repo, check=True, capture_output=True)
        self.batches = {}
        for name in ('a' * 24, 'b' * 24):
            path = self.state / 'batches' / name / 'worktree'
            path.parent.mkdir(parents=True)
            subprocess.run(('git', 'worktree', 'add', '-q', '--detach', str(path), 'HEAD'), cwd=repo,
                           check=True, capture_output=True)
            (path.parent / 'round-1').mkdir()
            self.batches[name] = path
        self.config = {'state_dir': str(self.state)}

    def test_only_the_named_trees_go_and_their_evidence_stays(self):
        removed = worker.retire_worktrees(self.config, ['a' * 24, 'c' * 24, 'not a batch', 'a' * 24])
        self.assertEqual(removed, ['a' * 24])
        self.assertFalse(self.batches['a' * 24].exists())
        self.assertTrue((self.state / 'batches' / ('a' * 24) / 'round-1').is_dir())   # retained evidence stays
        self.assertTrue(self.batches['b' * 24].is_dir())
        listing = subprocess.run(('git', 'worktree', 'list'), cwd=self.state / 'repo', check=True,
                                 capture_output=True, text=True).stdout
        self.assertNotIn('aaaaaaaa', listing)
        self.assertEqual(worker.retire_worktrees(self.config, []), [])


if __name__ == '__main__':
    unittest.main()
