"""The sweep worker pins every input, advances seeds per base and ingests on ralph through pinned commands."""

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_discovery_sweep as sweep
import supported_pack

BASE = 'a' * 40
OTHER = 'b' * 40


class FakeShell:
    """Records commands; answers status, git and ingest calls the way the hosts would."""

    def __init__(self, root, dirty=False):
        self.root, self.dirty, self.calls = Path(root), dirty, []

    def __call__(self, argv, *, timeout, input=None, cwd=None):
        self.calls.append(argv)
        joined = ' '.join(argv)
        if argv[0] == 'ssh' and 'card-agent-optimistic.py' in joined:
            return json.dumps({'config': {'base': BASE, 'paused': 0}, 'packets': []})
        if argv[0] == 'ssh' and 'test -e' in joined:
            return 'yes\n' if '.vzc' in joined else 'no\n'   # the pack is retained already, the runner is not
        if argv[0] == 'ssh' and 'player-view-discovery.py' in joined:
            return json.dumps({'contract': 'player-view-discovery-v1', 'cases': 3, 'issues': ['i1'],
                               'status': 'ingested', 'rejected': []})
        if argv[:2] == ['git', '-C'] and 'worktree' in argv:
            Path(argv[argv.index('--detach') + 1]).mkdir(parents=True)
            return ''
        if 'status' in argv:
            return ' M file\n' if self.dirty else ''
        if 'rev-parse' in argv:
            return BASE + '\n'
        return ''


class SweepTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.state = self.root / 'state'
        self.shell = FakeShell(self.root)

    def test_staging_base_reads_the_pinned_status_command(self):
        base = sweep.staging_base('ralph', '/rt', '/st', self.shell)
        self.assertEqual(base, BASE)
        self.assertIn('/rt/scripts/card-agent-optimistic.py', ' '.join(self.shell.calls[0]))
        self.assertIn('/st/staging.sqlite', ' '.join(self.shell.calls[0]))

    def test_checkout_adds_then_reuses_a_clean_worktree_and_refuses_a_dirty_one(self):
        worktree = sweep.checkout(self.root / 'repo', self.state / 'worktree', BASE, self.shell)
        self.assertTrue(worktree.is_dir())
        self.assertTrue(any('worktree' in c and 'add' in c for c in self.shell.calls))
        sweep.checkout(self.root / 'repo', self.state / 'worktree', BASE, self.shell)
        self.assertTrue(any('checkout' in c and '--detach' in c for c in self.shell.calls))
        with self.assertRaisesRegex(ValueError, 'dirty'):
            sweep.checkout(self.root / 'repo', self.state / 'worktree', BASE, FakeShell(self.root, dirty=True))

    def test_a_failed_fetch_is_tolerated_only_when_the_base_is_already_present(self):
        class NoFetch(FakeShell):
            def __init__(self, root, present):
                super().__init__(root)
                self.present = present

            def __call__(self, argv, **kwargs):
                if 'fetch' in argv:
                    self.calls.append(argv)
                    raise RuntimeError('git@github.com: Permission denied (publickey)')
                if 'cat-file' in argv and not self.present:
                    raise RuntimeError('missing object')
                return super().__call__(argv, **kwargs)

        shell = NoFetch(self.root, present=True)
        sweep.checkout(self.root / 'repo', self.state / 'worktree', BASE, shell, remote='staging-host')
        self.assertTrue(any('fetch' in c and 'staging-host' in c for c in shell.calls))
        with self.assertRaisesRegex(ValueError, 'not present locally'):
            sweep.checkout(self.root / 'repo', self.state / 'worktree-2', BASE, NoFetch(self.root, present=False))

    def test_seeds_advance_per_base_by_the_games_run(self):
        self.state.mkdir()
        self.assertEqual(sweep.next_seed(self.state, BASE), 1)
        sweep.advance_seed(self.state, BASE, 1, 32)
        self.assertEqual((sweep.next_seed(self.state, BASE), sweep.next_seed(self.state, OTHER)), (33, 1))

    def test_a_sweep_builds_runs_ships_and_ingests_with_pinned_paths(self):
        output_seen = {}

        def fake_build(worktree):
            return {'source_commit': BASE, 'runner': str(self.root / 'runner'), 'runner_sha256': 'x'}

        def fake_run(root, runner, pack, output, **kwargs):
            output_seen.update(kwargs, pack=str(pack), output=str(output))
            Path(output).mkdir(parents=True)
            Path(runner).write_bytes(b'runner')
            Path(pack).parent.mkdir(parents=True, exist_ok=True)
            Path(pack).write_bytes(b'pack')
            (Path(output) / 'run.json').write_text(json.dumps({
                'runner': str(runner), 'pack': str(pack), 'runner_sha256': 'r' * 64, 'pack_sha256': 'p' * 64}))
            return {'status': 'bounded', 'exit_code': 0, 'failures': [{'stage': 'root'}, {'stage': 'root'}]}

        with patch.object(sweep.run, 'build', fake_build), patch.object(sweep.run, 'run', fake_run):
            row = sweep.sweep(self.state, self.root / 'repo', ssh='ralph', ralph_runtime='/rt', ralph_state='/st',
                              ralph_root='/home/v/vizier-discovery', games=8, execute=self.shell)
        self.assertEqual((row['base'], row['seed'], row['games'], row['failures'], row['stages'], row['ingest']),
                         (BASE, 1, 8, 2, ['root'], 'ingested'))
        self.assertEqual((output_seen['seed'], output_seen['games']), (1, 8))
        self.assertTrue(output_seen['pack'].endswith(supported_pack.ARTIFACT))
        self.assertEqual(sweep.next_seed(self.state, BASE), 9)
        rsync = next(c for c in self.shell.calls if c[0] == 'rsync')
        self.assertEqual(rsync[-1], f"ralph:/home/v/vizier-discovery/runs/{BASE[:9]}-1/")
        # The runner travels with the run (the intake lacked its hash) and run.json names the copy on ralph;
        # the pack is already retained, so run.json names the retained object instead.
        shipped = json.loads((self.state / 'runs' / f'{BASE[:9]}-1' / 'run.json').read_text())
        self.assertTrue((self.state / 'runs' / f'{BASE[:9]}-1' / 'player_view_discovery').is_file())
        self.assertEqual(shipped['runner'], f"/home/v/vizier-discovery/runs/{BASE[:9]}-1/player_view_discovery")
        self.assertEqual(shipped['pack'], '/home/v/vizier-discovery/intake/objects/' + 'p' * 64 + '.vzc')
        ingest = next(c for c in self.shell.calls if c[0] == 'ssh' and 'ingest' in ' '.join(c))
        self.assertIn('--intake /home/v/vizier-discovery/intake', ' '.join(ingest))
        ledger = [json.loads(line) for line in (self.state / sweep.LEDGER).read_text().splitlines()]
        self.assertEqual(ledger[0]['issues'], ['i1'])
        with self.assertRaisesRegex(ValueError, 'games'):
            sweep.sweep(self.state, self.root / 'repo', ssh='ralph', ralph_runtime='/rt', ralph_state='/st',
                        ralph_root='/r', games=0, execute=self.shell)


if __name__ == '__main__':
    unittest.main()
