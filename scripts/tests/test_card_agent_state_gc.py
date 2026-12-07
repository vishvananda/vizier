from contextlib import closing
import gzip
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest
from unittest import mock

import card_agent_optimistic as staging
import card_agent_state_gc as gc

HOUR = 60 * 60
NOW = 1_800_000_000.0
BATCHES = {
    'settled-old': ('a' * 24, 'settled', NOW - 30 * HOUR),
    'settled-new1': ('b' * 24, 'settled', NOW - 2 * HOUR),
    'settled-new2': ('c' * 24, 'settled', NOW - 1 * HOUR),
    'merging': ('d' * 24, 'merging', NOW - 1 * HOUR),
    'superseded-old': ('e' * 24, 'target-superseded', NOW - 30 * HOUR),
    'settled-young': ('f' * 24, 'settled', NOW - 3 * HOUR),
}
TOKENS = {'finished-old': '1' * 32, 'finished-young': '2' * 32, 'unfinished': '3' * 32, 'live-bundle': '4' * 32}


class FakeBtrfs:
    """A btrfs whose subvolumes are the paths a test declares."""

    def __init__(self, root, subvolumes=()):
        self.binary = '/usr/bin/btrfs'
        self.root = str(root)
        self.subvolumes = {str(path) for path in subvolumes}
        self.deleted = []

    def on_btrfs(self, root):
        return str(root) == self.root

    def is_subvolume(self, path):
        return str(path) in self.subvolumes

    def nested(self, root, path):
        children = [Path(item) for item in self.subvolumes
                    if item.startswith(str(path) + '/') and Path(item).exists()]
        return sorted(children, key=lambda item: len(item.parts), reverse=True)

    def delete(self, path):
        path = Path(path)
        if any(item.startswith(str(path) + '/') for item in self.subvolumes if Path(item).exists()):
            raise subprocess.CalledProcessError(1, ('btrfs',), stderr='directory not empty')
        shutil.rmtree(path)
        self.deleted.append(str(path))
        self.subvolumes.discard(str(path))


def touch(path, text='x', mtime=None):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    if mtime is not None:
        os.utime(path, (mtime, mtime))
    return path


def age(path, mtime):
    os.utime(path, (mtime, mtime))


class StateGcTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        self.git(self.repo, 'init', '-q', '--initial-branch=main')
        self.git(self.repo, 'config', 'user.name', 'Test')
        self.git(self.repo, 'config', 'user.email', 'test@example.invalid')
        (self.repo / 'file').write_text('base\n')
        self.git(self.repo, 'add', '.')
        self.git(self.repo, 'commit', '-qm', 'base')
        self.base = self.git(self.repo, 'rev-parse', 'HEAD')
        self.state = self.root / 'state'
        (self.state / 'integrator').mkdir(parents=True)
        self.db = self.state / 'staging.sqlite'
        staging.initialize(self.db, self.repo, self.base, 4)
        self.worker = self.state / 'integrator-worker-test'
        self.write_batches()
        self.real_volume_usage = gc.volume_usage
        # The compressor is whichever the host has; the tests pin gzip so their file names are fixed.
        which = mock.patch.object(gc.shutil, 'which', lambda name: None)
        which.start()
        self.addCleanup(which.stop)
        patches = {'process_commands': lambda: '', 'open_paths': set,
                   'journal_usage': lambda: {'user': {'available': True, 'bytes': 1}},
                   'volume_usage': lambda path, btrfs: {'available': True, 'unallocated_bytes': 10 << 30,
                                                         'metadata_size_bytes': 100, 'metadata_used_bytes': 50,
                                                         'metadata_percent': 50.0}}
        for name, value in patches.items():
            patcher = mock.patch.object(gc, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    @staticmethod
    def git(directory, *arguments, env=None):
        return subprocess.run(('git', '-C', str(directory), *arguments), check=True, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env).stdout.strip()

    def write_batches(self):
        with closing(staging.connect(self.db)) as db, db:
            for name, (identity, status, finished) in BATCHES.items():
                worktree = self.state / 'integrator' / 'worktrees' / (identity[:1] * 32)
                db.execute('INSERT INTO batches VALUES(?,?,?,?,NULL)',
                           (identity, json.dumps({'target': self.base}), status, str(worktree)))
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (finished, 'batch-settled' if status == 'settled' else 'merge-prepared',
                            json.dumps({'batch': identity})))
            for name, token in TOKENS.items():
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                           (NOW - 40 * HOUR, 'editor-dispatch-intended', json.dumps({'token': token})))
                if name != 'unfinished':
                    at = NOW - (2 * HOUR if name == 'finished-young' else 3 * 24 * HOUR)
                    db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)',
                               (at, 'editor-dispatch-completed', json.dumps({'token': token, 'result': {}})))

    def test_a_worker_host_reads_the_staging_projection_where_the_database_lives(self):
        """Alpha (2026-09-30) keeps no staging database: the projection is read on ralph and only it returns."""
        local = gc.read_staging(self.db)
        calls = []

        def ssh(argv, **options):
            calls.append(argv[:5])
            # Run the command the SSH host would run, here, with the module source on stdin.
            return subprocess.run(['sh', '-c', argv[-1]], **options)

        remote = gc.read_remote_staging('ralph', self.db, run=ssh)
        self.assertEqual(remote, local)
        self.assertEqual(calls, [['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=20']])
        self.assertEqual(gc.staging_from_json(json.loads(json.dumps(gc.staging_json(local)))), local)
        for broken in ({**gc.staging_json(local), 'extra': 1}, {**gc.staging_json(local), 'live_paths': [1]},
                       {**gc.staging_json(local), 'batches': {'b': {'status': 'settled'}}}):
            with self.subTest(broken=sorted(broken)), self.assertRaisesRegex(ValueError, 'unexpected shape'):
                gc.staging_from_json(broken)
        # The collector plans from the projection it is given exactly as from the database.
        self.batch_dir('settled-old')
        from_database = gc.collect(self.state, self.db, self.policy())
        from_projection = gc.collect(self.state, self.root / 'absent.sqlite', self.policy(), staging=remote)
        self.assertEqual(from_projection['removals'], from_database['removals'])

    def policy(self, **overrides):
        return gc.Policy(now=NOW, **overrides)

    def batch_dir(self, name, phase='released', worktree=True, tmp=()):
        identity = BATCHES[name][0]
        directory = self.worker / 'batches' / identity
        touch(directory / 'preparation.json', '{}')
        touch(directory / 'round-1' / 'turn-resource.json', json.dumps({'phase': phase}))
        if worktree:
            touch(directory / 'worktree' / 'target' / 'debug' / 'binary')
        for item in tmp:
            touch(directory / 'runtime' / 'tmp' / item / 'file')
        return directory

    def coordinator_dir(self, name=None, uuid=None, mtime=NOW - 30 * HOUR):
        uuid = uuid or BATCHES[name][0][:1] * 32
        directory = self.state / 'integrator' / 'worktrees' / uuid
        touch(directory / 'src' / 'main.rs')
        touch(directory.parent / (uuid + '-consolidation.json'), '{}')
        age(directory, mtime)
        return directory

    def dispatch_dir(self, name, job='corpus-cap-' + '9' * 32):
        directory = self.state / 'driver' / 'workers' / TOKENS[name]
        attempt = directory / 'attempt'
        touch(attempt / 'base-cache' / 'source-index' / 'entry')
        job_dir = attempt / 'jobs' / job
        touch(job_dir / 'worktree' / 'target' / 'binary')
        touch(job_dir / 'candidate.json', '{}')
        touch(job_dir / 'candidate.bundle', 'bundle')
        touch(job_dir / 'result.json', '{}')
        touch(job_dir / 'prompt.txt', 'prompt')
        touch(job_dir / 'agent.log', 'log line\n' * 100, mtime=NOW - 3 * 24 * HOUR)
        touch(job_dir / 'codex-events.jsonl', '{"event":1}\n' * 200_000)
        touch(job_dir / 'small.jsonl', '{}\n')
        return job_dir

    def collect(self, btrfs=None, apply=True, **kwargs):
        btrfs = btrfs or FakeBtrfs(self.state)
        return gc.collect(self.state, self.db, self.policy(**kwargs.pop('policy', {})), apply=apply,
                          btrfs=btrfs, **kwargs)

    def removed(self, report, kind=None):
        return sorted(item['path'] for item in report['removals']
                      if item['removed'] and (kind is None or item['kind'] == kind))

    def test_finished_batch_trees_go_and_evidence_stays(self):
        settled = self.batch_dir('settled-old', tmp=('tmpabc', 'org.chromium.X'))
        superseded = self.batch_dir('superseded-old')
        report = self.collect()
        self.assertEqual(self.removed(report), sorted(str(p) for p in (
            settled / 'worktree', settled / 'runtime' / 'tmp' / 'org.chromium.X',
            settled / 'runtime' / 'tmp' / 'tmpabc', superseded / 'worktree')))
        for directory in (settled, superseded):
            self.assertTrue((directory / 'preparation.json').is_file())
            self.assertTrue((directory / 'round-1' / 'turn-resource.json').is_file())
            self.assertFalse((directory / 'worktree').exists())
        self.assertTrue((self.state / 'gc' / 'last-report.json').is_file())
        self.assertEqual(report['summary']['batch-worktree'], {'planned': 2, 'removed': 2, 'failed': 0})

    def test_batch_trees_stay_while_active_named_young_or_retained(self):
        self.batch_dir('merging')
        self.batch_dir('settled-new1')
        self.batch_dir('settled-new2')
        self.batch_dir('settled-young')
        running = self.batch_dir('settled-old', phase='running')
        touch(self.worker / 'worker.json', json.dumps({'result': {'batch': BATCHES['superseded-old'][0]}}))
        named = self.batch_dir('superseded-old')
        report = self.collect()
        self.assertEqual(report['removals'], [])
        self.assertTrue((running / 'worktree').is_dir())
        self.assertTrue((named / 'worktree').is_dir())
        self.assertEqual(report['kept']['batch-worktree'], {
            'batch status merging': 1, 'newest settled batches are retained': 2,
            'finished less than the minimum age ago': 1, 'turn resource phase running': 1,
            'named by worker.json': 1})

    def test_cases_only_phase_blocks_the_batch_and_diagnostics_follow_it(self):
        identity = BATCHES['settled-old'][0]
        cases = self.state / 'integrator' / 'cases-only' / identity
        diagnostic = cases / 'round-1' / 'preflight' / 'check-abc' / 'characterization' / 'base-build' / 'diagnostic-x1'
        touch(diagnostic / 'worktree' / 'src' / 'lib.rs')
        touch(cases / 'round-1' / 'turn-resource.json', json.dumps({'phase': 'running'}))
        tree = self.batch_dir('settled-old')
        self.assertEqual(self.collect()['removals'], [])
        touch(cases / 'round-1' / 'turn-resource.json', json.dumps({'phase': 'retained'}))
        report = self.collect()
        self.assertEqual(self.removed(report), sorted([str(tree / 'worktree'), str(diagnostic / 'worktree')]))
        merging = self.state / 'integrator' / 'cases-only' / BATCHES['merging'][0]
        touch(merging / 'round-1' / 'preflight' / 'check-abc' / 'characterization' / 'base-build' / 'diagnostic-y' / 'worktree' / 'f')
        self.assertEqual(self.collect()['kept']['diagnostic-worktree'], {'batch status merging': 1})

    def test_coordinator_worktrees_follow_their_batch_or_the_orphan_age(self):
        old = self.coordinator_dir('settled-old')
        superseded = self.coordinator_dir('superseded-old')
        self.coordinator_dir('merging')
        self.coordinator_dir('settled-young')
        recent_mtime = self.coordinator_dir('settled-new1', mtime=NOW - 1 * HOUR)
        orphan_old = self.coordinator_dir(uuid='9' * 32, mtime=NOW - 49 * HOUR)
        self.coordinator_dir(uuid='8' * 32, mtime=NOW - 47 * HOUR)
        touch(self.state / 'integrator' / 'worktrees' / 'not-a-uuid' / 'f')
        report = self.collect()
        self.assertEqual(self.removed(report), sorted(map(str, (old, superseded, orphan_old))))
        self.assertTrue(recent_mtime.is_dir())
        self.assertTrue((old.parent / (old.name + '-consolidation.json')).is_file())
        self.assertEqual(report['kept']['coordinator-worktree'], {
            'batch status merging': 1, 'finished less than the minimum age ago': 2,
            'unmapped worktree younger than the orphan age': 1})
        for item in report['removals']:
            if item['path'] == str(orphan_old):
                self.assertEqual(item['reason'], 'no batch')

    def test_finished_dispatch_loses_only_worktree_and_base_cache(self):
        job = self.dispatch_dir('finished-old')
        young = self.dispatch_dir('finished-young')
        unfinished = self.dispatch_dir('unfinished')
        report = self.collect()
        self.assertEqual(self.removed(report), sorted([str(job / 'worktree'), str(job.parent.parent / 'base-cache')]))
        for name in ('candidate.json', 'candidate.bundle', 'result.json', 'prompt.txt', 'small.jsonl'):
            self.assertTrue((job / name).is_file(), name)
        self.assertTrue((young / 'worktree').is_dir())
        self.assertTrue((unfinished / 'worktree').is_dir())
        self.assertEqual(report['kept']['dispatch-worktree'],
                         {'finished less than the minimum age ago': 1, 'dispatch not finished': 1})
        # Logs of the old dispatch are compressed in place with their mtime; the young one waits.
        compressed = job / 'agent.log.gz'
        self.assertFalse((job / 'agent.log').exists())
        self.assertEqual(gzip.decompress(compressed.read_bytes()), b'log line\n' * 100)
        self.assertEqual(int(compressed.stat().st_mtime), int(NOW - 3 * 24 * HOUR))
        self.assertTrue((job / 'codex-events.jsonl.gz').is_file())
        self.assertTrue((young / 'agent.log').is_file())
        self.assertEqual(report['compaction']['done'], 2)
        self.assertGreater(report['compaction']['bytes_before'], report['compaction']['bytes_after'])

    def test_live_packet_bundle_paths_are_never_touched(self):
        job = self.dispatch_dir('live-bundle')
        inside = touch(job / 'worktree' / 'stray.bundle', 'bundle')
        with closing(staging.connect(self.db)) as db, db:
            db.execute("INSERT INTO packets VALUES('p1','{}','d','reviewed',?,NULL)",
                       (json.dumps({'bundle': str(inside), 'log': str(job / 'agent.log')}),))
            db.execute("INSERT INTO packets VALUES('p2','{}','d','released',?,NULL)",
                       (json.dumps({'bundle': str(job / 'candidate.bundle')}),))
        report = self.collect()
        self.assertTrue(inside.is_file())
        self.assertEqual(self.removed(report), [str(job.parent.parent / 'base-cache')])
        self.assertEqual(report['kept']['dispatch-worktree'], {'a live packet path is inside': 1})
        self.assertTrue((job / 'agent.log').is_file())
        self.assertTrue((job / 'codex-events.jsonl.gz').is_file())

    def test_open_or_running_dispatches_are_left_alone(self):
        job = self.dispatch_dir('finished-old')
        with mock.patch.object(gc, 'open_paths', lambda: {str(job / 'agent.log')}):
            report = self.collect()
        self.assertTrue((job / 'agent.log').is_file())
        self.assertEqual(report['compaction']['skipped'], 1)
        self.assertEqual(report['compaction']['failed'], 0)

    def test_dispatch_named_by_a_process_is_left_alone(self):
        job = self.dispatch_dir('finished-old')
        other = self.dispatch_dir('finished-young')
        with mock.patch.object(gc, 'process_commands', lambda: f'python3 worker {job.parent.parent.parent}\n'):
            report = self.collect()
        self.assertEqual(report['kept']['dispatch-worktree'], {
            'a process names the dispatch': 1, 'finished less than the minimum age ago': 1})
        self.assertTrue((job / 'worktree').is_dir())
        self.assertTrue(other.is_dir())

    def test_dry_run_plans_without_changing_anything(self):
        settled = self.batch_dir('settled-old')
        job = self.dispatch_dir('finished-old')
        report = self.collect(apply=False)
        self.assertTrue(report['dry_run'])
        self.assertEqual(len(report['removals']), 3)
        self.assertFalse(any(item['removed'] for item in report['removals']))
        self.assertTrue((settled / 'worktree').is_dir())
        self.assertTrue((job / 'agent.log').is_file())
        self.assertEqual(report['compaction']['planned'], 2)
        self.assertEqual(report['compaction']['done'], 0)
        self.assertEqual(gc.exit_code(report), 0)

    def test_layout_checks_refuse_stray_paths(self):
        worktrees = self.state / 'integrator' / 'worktrees'
        good = worktrees / ('a' * 32)
        good.mkdir(parents=True)
        self.assertEqual(gc.check_layout('coordinator-worktree', self.state, good), good)
        for kind, path in (
                ('coordinator-worktree', worktrees / 'A'),
                ('coordinator-worktree', worktrees),
                ('coordinator-worktree', self.state),
                ('coordinator-worktree', self.root / 'elsewhere' / ('a' * 32)),
                ('coordinator-worktree', worktrees / ('a' * 32) / 'target'),
                ('batch-worktree', worktrees / ('a' * 32)),
                ('batch-worktree', self.worker / 'batches' / 'short' / 'worktree'),
                ('dispatch-worktree', self.state / 'driver' / 'workers' / ('1' * 32) / 'attempt' / 'jobs' / 'x' / 'src'),
                ('batch-tmp', self.worker / 'batches' / ('a' * 24) / 'runtime' / 'tmp'),
        ):
            with self.assertRaises(ValueError, msg=str(path)):
                gc.check_layout(kind, self.state, path)
        link = worktrees / ('b' * 32)
        link.symlink_to(good)
        with self.assertRaisesRegex(ValueError, 'resolved'):
            gc.check_layout('coordinator-worktree', self.state, link)
        with self.assertRaisesRegex(ValueError, 'root'):
            gc.check_layout('coordinator-worktree', Path('relative'), good)
        volume = self.root / 'volume'
        (volume / 'base').mkdir(parents=True)
        (volume / 'live').mkdir()
        with self.assertRaisesRegex(ValueError, 'keep'):
            gc.check_layout('volume-worktree', volume, volume / 'base')
        with self.assertRaisesRegex(ValueError, 'keep'):
            gc.check_layout('volume-worktree', volume, volume / 'live', keep={'live'})
        removal = gc.Removal('coordinator-worktree', str(self.root / 'elsewhere'), str(self.state), 'x')
        with self.assertRaises(ValueError):
            gc.remove_path(removal, FakeBtrfs(self.state))
        self.assertTrue(good.is_dir())

    def test_subvolumes_are_deleted_children_first_and_directories_removed(self):
        settled = self.batch_dir('settled-old', tmp=('tmpabc',))
        superseded = self.batch_dir('superseded-old')
        nested = settled / 'runtime' / 'tmp' / 'tmpabc' / 'integrator' / 'worktrees' / ('7' * 32)
        touch(nested / 'src' / 'lib.rs')
        deeper = nested / 'inner'
        touch(deeper / 'f')
        btrfs = FakeBtrfs(self.state, [settled / 'worktree', nested, deeper])
        report = self.collect(btrfs=btrfs)
        self.assertEqual(btrfs.deleted, [str(settled / 'worktree'), str(deeper), str(nested)])
        self.assertFalse((settled / 'runtime' / 'tmp' / 'tmpabc').exists())
        self.assertFalse((superseded / 'worktree').exists())
        self.assertEqual(report['errors'], [])
        self.assertTrue((settled / 'preparation.json').is_file())

    def test_subvolume_failure_is_reported_and_leaves_the_tree(self):
        settled = self.batch_dir('settled-old')

        class Refusing(FakeBtrfs):
            def delete(self, path):
                raise subprocess.CalledProcessError(1, ('sudo', '-n', 'btrfs'), stderr='a password is required')

        report = self.collect(btrfs=Refusing(self.state, [settled / 'worktree']))
        self.assertTrue((settled / 'worktree').is_dir())
        self.assertEqual(len(report['errors']), 1)
        self.assertIn('password', report['errors'][0]['error'])
        self.assertEqual(gc.exit_code(report), 1)

    def test_volume_thresholds_drive_the_exit_code(self):
        healthy = {'available': True, 'unallocated_bytes': 5 << 30, 'metadata_percent': 60.0}
        self.assertEqual(gc.volume_status(healthy, min_unallocated_gib=4, max_metadata_percent=85), 'healthy')
        self.assertEqual(gc.volume_status({**healthy, 'unallocated_bytes': 3 << 30},
                                          min_unallocated_gib=4, max_metadata_percent=85), 'unallocated-low')
        self.assertEqual(gc.volume_status({**healthy, 'metadata_percent': 90.0},
                                          min_unallocated_gib=4, max_metadata_percent=85), 'metadata-high')
        self.assertEqual(gc.volume_status({'available': False}, min_unallocated_gib=4, max_metadata_percent=85),
                         'volume-unknown')
        # A full allocated metadata pool counts only while little is left to allocate more from.
        roomy = {**healthy, 'metadata_percent': 93.4, 'unallocated_bytes': 896 << 30}
        self.assertEqual(gc.volume_status(roomy, min_unallocated_gib=4, max_metadata_percent=85), 'healthy')
        for unallocated, expected in (((16 << 30), 'healthy'), ((16 << 30) - 1, 'metadata-high')):
            with self.subTest(unallocated=unallocated):
                self.assertEqual(gc.volume_status({**roomy, 'unallocated_bytes': unallocated},
                                                  min_unallocated_gib=4, max_metadata_percent=85), expected)
        self.assertEqual(gc.volume_status({**roomy, 'unallocated_bytes': 30 << 30},
                                          min_unallocated_gib=10, max_metadata_percent=85), 'metadata-high')
        usage = {'available': True, 'unallocated_bytes': 1 << 30, 'metadata_size_bytes': 10,
                 'metadata_used_bytes': 9, 'metadata_percent': 90.0}
        with mock.patch.object(gc, 'volume_usage', lambda path, btrfs: usage):
            report = self.collect()
        self.assertEqual(report['volume']['status'], 'unallocated-low')
        self.assertEqual(gc.exit_code(report), 1)
        report = self.collect(min_unallocated_gib=1, max_metadata_percent=49)
        self.assertEqual(report['volume']['status'], 'metadata-high')
        self.assertEqual(gc.exit_code(report), 1)
        self.assertEqual(gc.exit_code(self.collect()), 0)

    def test_volume_usage_parses_btrfs_output(self):
        text = ('Overall:\n    Device unallocated:\t\t       17180917760\n\n'
                'Data,single: Size:70866960384, Used:61031829504 (86.12%)\n'
                'Metadata,DUP: Size:9654763520, Used:6314885120 (65.41%)\n')

        class Usage(FakeBtrfs):
            def sudo(self, *arguments):
                return text

        with mock.patch.object(gc, 'filesystem_type', return_value='btrfs'):
            usage = self.real_volume_usage(self.state, Usage(self.state))
        self.assertEqual(usage['unallocated_bytes'], 17180917760)
        self.assertEqual(usage['metadata_percent'], 65.41)
        self.assertEqual(usage['data_used_bytes'], 61031829504)

    def test_a_non_btrfs_volume_reports_free_space_against_the_same_floor(self):
        """Alpha's state directory is on its root filesystem; btrfs usage failed there every hour."""
        with mock.patch.object(gc, 'filesystem_type', return_value='ext2/ext3'):
            usage = self.real_volume_usage(self.state, FakeBtrfs(self.state))
        self.assertEqual((usage['available'], usage['filesystem']), (True, 'ext2/ext3'))
        self.assertGreater(usage['total_bytes'], 0)
        plain = {'available': True, 'filesystem': 'ext2/ext3', 'free_bytes': 5 << 30, 'total_bytes': 10 << 30}
        self.assertEqual(gc.volume_status(plain, min_unallocated_gib=4, max_metadata_percent=85), 'healthy')
        self.assertEqual(gc.volume_status({**plain, 'free_bytes': 3 << 30}, min_unallocated_gib=4,
                                          max_metadata_percent=85), 'free-low')

    def test_volume_worktrees_need_clean_merged_old_trees_outside_the_keep_list(self):
        volume = self.root / 'volume'
        old_env = {**os.environ, 'GIT_COMMITTER_DATE': '2020-01-01T00:00:00Z', 'GIT_AUTHOR_DATE': '2020-01-01T00:00:00Z'}
        self.git(self.repo, 'commit', '-q', '--allow-empty', '-m', 'old', env=old_env)

        def clone(name):
            target = volume / name
            volume.mkdir(exist_ok=True)
            self.git(self.root, 'clone', '-q', '--branch', 'main', str(self.repo), str(target))
            for path in (target, target / '.git', target / '.git' / 'index'):
                age(path, NOW - 72 * HOUR)
            return target

        merged, dirty, ahead, kept, fresh_tree = (clone(n) for n in ('merged', 'dirty', 'ahead', 'kept', 'fresh'))
        (dirty / 'file').write_text('changed\n')
        (ahead / 'file').write_text('ahead\n')
        self.git(ahead, '-c', 'user.name=Vizier Test', '-c', 'user.email=vizier@example.invalid',
                 'commit', '-qam', 'ahead', env=old_env)
        age(ahead, NOW - 72 * HOUR)
        age(fresh_tree / '.git' / 'index', NOW - HOUR)
        (volume / 'base').mkdir()
        plain = volume / 'plain-20260901'
        touch(plain / 'target' / 'debug' / 'binary')
        (volume / '.cow-meta').mkdir()
        touch(merged / 'untracked.txt', 'ignored by the tracked-change rule')
        with mock.patch.object(gc, 'process_commands', lambda: f'bash {kept}\n'):
            report = self.collect(volume=volume, policy={'keep': frozenset({'ahead'})})
        self.assertEqual(self.removed(report, 'volume-worktree'), [str(merged)])
        for path in (dirty, ahead, kept, fresh_tree, plain, volume / 'base'):
            self.assertTrue(path.is_dir(), path)
        self.assertEqual(report['kept']['volume-worktree'], {
            'tracked changes': 1, 'in use by a process': 1, 'younger than the volume age': 1,
            'not a git worktree': 1})

    def test_tmp_entries_go_when_old_unused_and_owned(self):
        tmp = self.root / 'tmp'
        old_file = touch(tmp / 'old.json', '{}', mtime=NOW - 25 * HOUR)
        fresh_file = touch(tmp / 'fresh.json', '{}', mtime=NOW - 23 * HOUR)
        old_dir = tmp / 'clone-old'
        touch(old_dir / 'a' / 'b', mtime=NOW - 30 * HOUR)
        age(old_dir / 'a', NOW - 30 * HOUR)
        age(old_dir, NOW - 30 * HOUR)
        mixed = tmp / 'clone-mixed'
        touch(mixed / 'a' / 'recent', mtime=NOW - HOUR)
        age(mixed / 'a', NOW - 30 * HOUR)
        age(mixed, NOW - 30 * HOUR)
        opened = tmp / 'opened'
        touch(opened / 'log', mtime=NOW - 30 * HOUR)
        age(opened, NOW - 30 * HOUR)
        keep = touch(tmp / 'keep-me', mtime=NOW - 30 * HOUR)
        hidden = touch(tmp / '.X11-unix', mtime=NOW - 30 * HOUR)
        link = tmp / 'link'
        link.symlink_to(old_file)
        with mock.patch.object(gc, 'open_paths', lambda: {str(opened / 'log')}):
            report = self.collect(tmp=tmp, policy={'keep': frozenset({'keep-me'})})
        self.assertEqual(self.removed(report, 'tmp-entry'), sorted([str(old_file), str(old_dir)]))
        for path in (fresh_file, mixed, opened, keep, hidden):
            self.assertTrue(path.exists(), path)
        self.assertTrue(link.is_symlink())
        self.assertEqual(report['kept']['tmp-entry'], {'younger than the tmp age': 2, 'in use by a process': 1})

    def test_a_tmp_directory_holding_a_socket_is_kept_however_old(self):
        """ralph's /tmp/tmux-1001 went twice (2026-09-26, 2026-09-28): a tmux server's socket is named by no /proc fd."""
        import socket
        tmp = self.root / 'tmp'
        server = tmp / 'tmux-1001'
        server.mkdir(parents=True)
        listener = socket.socket(socket.AF_UNIX)
        self.addCleanup(listener.close)
        listener.bind(str(server / 'vish'))
        age(server, NOW - 72 * HOUR)
        report = self.collect(tmp=tmp)
        self.assertEqual(self.removed(report, 'tmp-entry'), [])
        self.assertTrue((server / 'vish').exists())
        self.assertEqual(report['kept']['tmp-entry'], {'holds a socket': 1})

    def test_read_only_tmp_trees_are_still_removed(self):
        tmp = self.root / 'tmp'
        cache = tmp / 'go-path'
        module = touch(cache / 'pkg' / 'mod' / 'runtime@v1' / 'file.go', 'package x', mtime=NOW - 30 * HOUR)
        module.chmod(0o444)
        for directory in (module.parent, module.parent.parent, module.parent.parent.parent, cache):
            age(directory, NOW - 30 * HOUR)
            directory.chmod(0o555)
        self.addCleanup(lambda: cache.exists() and gc.make_writable(cache))
        report = self.collect(tmp=tmp)
        self.assertEqual(self.removed(report, 'tmp-entry'), [str(cache)])
        self.assertFalse(cache.exists())
        self.assertEqual(report['errors'], [])

    def test_compaction_falls_back_to_gzip_and_refuses_protected_files(self):
        job = self.dispatch_dir('finished-old')
        protected = gc.Compaction(str(job / 'candidate.json'), str(self.state), 2)
        with self.assertRaisesRegex(ValueError, 'protected'):
            gc.compact_file(protected, set())
        outside = gc.Compaction(str(self.state / 'integrator' / 'agent.log'), str(self.state), 2)
        touch(Path(outside.path), 'x')
        with self.assertRaisesRegex(ValueError, 'dispatch attempt'):
            gc.compact_file(outside, set())
        with mock.patch.object(shutil, 'which', lambda name: None):
            report = self.collect()
        self.assertEqual(report['compaction']['done'], 2)
        self.assertTrue((job / 'agent.log.gz').is_file())
        self.assertTrue((job / 'candidate.json').is_file())
        self.assertTrue((job / 'prompt.txt').is_file())

    def packet(self, identity, status):
        with closing(staging.connect(self.db)) as db, db:
            db.execute('INSERT OR REPLACE INTO packets(id,job,digest,status) VALUES(?,?,?,?)',
                       (identity, '{}', '0' * 64, status))

    def attempt_dir(self, root, name, job, *, delivered=None, mtime=NOW - 30 * HOUR):
        directory = root / name
        touch(directory / 'prepared.json', json.dumps({'job_id': job}))
        touch(directory / 'transport.json', '{}')
        touch(directory / 'attempt' / 'base-cache' / 'source-index' / 'entry')
        touch(directory / 'attempt' / 'jobs' / job / 'worktree' / 'target' / 'binary')
        touch(directory / 'attempt' / 'jobs' / job / 'state.json', '{}')
        if delivered is not None:
            touch(directory / 'delivered.json', '{}', mtime=delivered)
        age(directory, mtime)
        return directory

    def test_a_worker_hosts_attempts_lose_only_disposable_trees_once_done(self):
        """Alpha's editor and reviewer attempts kept every worktree and base cache (21 GB, 2026-10-15)."""
        editors, reviews = self.state / 'editors', self.state / 'packet-review-1'
        self.packet('job-running', 'running')
        self.packet('job-reviewing', 'reviewing')
        self.packet('job-reviewed', 'reviewed')
        done = self.attempt_dir(editors, '5' * 32, 'job-done', delivered=NOW - 10 * HOUR)
        young = self.attempt_dir(editors, '6' * 32, 'job-young', delivered=NOW - 1 * HOUR)
        running = self.attempt_dir(editors, '7' * 32, 'job-running')
        completed = self.attempt_dir(editors, TOKENS['finished-old'], 'job-unknown')
        reviewed = self.attempt_dir(reviews, 'job-reviewed-' + 'a' * 12, 'job-reviewed', delivered=NOW - 9 * HOUR)
        stuck = self.attempt_dir(reviews, 'job-reviewing-' + 'b' * 12, 'job-reviewing', mtime=NOW - 90 * HOUR)
        stale = self.attempt_dir(reviews, 'job-reviewed-' + 'c' * 12, 'job-reviewed', mtime=NOW - 90 * HOUR)
        recent = self.attempt_dir(reviews, 'job-reviewed-' + 'd' * 12, 'job-reviewed', mtime=NOW - 10 * HOUR)
        report = self.collect()
        gone = [done, completed, reviewed, stale]
        kept = [young, running, stuck, recent]
        for directory in gone:
            self.assertFalse((directory / 'attempt' / 'base-cache').exists(), directory)
            self.assertFalse(any((directory / 'attempt' / 'jobs').glob('*/worktree')), directory)
            self.assertTrue((directory / 'prepared.json').is_file())   # evidence stays
            self.assertTrue(any((directory / 'attempt' / 'jobs').glob('*/state.json')))
        for directory in kept:
            self.assertTrue((directory / 'attempt' / 'base-cache').is_dir(), directory)
        self.assertEqual(report['kept']['editor-worktree'], {'finished less than the minimum age ago': 1,
                                                             'packet status running': 1})
        self.assertEqual(report['kept']['review-base-cache'], {'packet status reviewing': 1,
                                                               'undelivered attempt younger than the orphan age': 1})
        self.assertEqual(report['summary']['editor-worktree']['removed'], 2)
        self.assertEqual(report['summary']['review-worktree']['removed'], 2)

    def test_an_attempt_a_process_names_or_with_a_live_path_stays(self):
        editors = self.state / 'editors'
        named = self.attempt_dir(editors, '8' * 32, 'job-a', delivered=NOW - 10 * HOUR)
        with mock.patch.object(gc, 'process_commands', lambda: f'runner --state-dir {named}/attempt'):
            report = self.collect()
        self.assertTrue((named / 'attempt' / 'base-cache').is_dir())
        self.assertEqual(report['kept']['editor-base-cache'], {'a process names the attempt': 1})
        with self.assertRaisesRegex(ValueError, 'does not match its layout'):
            gc.check_layout('editor-worktree', self.state, self.state / 'editors' / 'x' / 'attempt' / 'worktree')

    def test_moved_aside_batch_worktrees_follow_their_batch(self):
        settled = self.batch_dir('settled-old')
        touch(settled / 'worktree.broken-1045' / 'target' / 'binary')
        merging = self.batch_dir('merging')
        touch(merging / 'worktree.broken-0549' / 'file')
        retained = self.batch_dir('settled-young')
        touch(retained / 'worktree.broken-0549' / 'file')
        report = self.collect(policy={'min_age_hours': 2.0})
        self.assertEqual(self.removed(report, 'batch-worktree-aside'),
                         sorted([str(settled / 'worktree.broken-1045'), str(retained / 'worktree.broken-0549')]))
        self.assertTrue((retained / 'worktree').is_dir())   # the retained batch keeps its own tree
        self.assertTrue((merging / 'worktree.broken-0549').is_dir())

    def test_unit_tmpdirs_come_from_the_units_environment(self):
        units = self.root / 'units'
        tmp, other = self.root / 'vizier-tmp', self.root / 'other-tmp'
        tmp.mkdir()
        other.mkdir()
        touch(units / 'vizier-optimistic-driver.service',
              f'[Service]\nEnvironment=TMPDIR={tmp}\nEnvironment=PATH=/usr/bin CARGO_BUILD_JOBS=8\n')
        touch(units / 'vizier-editor-host@.service', f'[Service]\nEnvironment="TMPDIR={tmp}" A=1\n')
        touch(units / 'vizier-worker.service', f'[Service]\nEnvironment=TMPDIR={self.state}/w/runtime/tmp\n')
        touch(units / 'unrelated.service', f'[Service]\nEnvironment=TMPDIR={other}\n')
        touch(units / 'vizier-missing.service', '[Service]\nEnvironment=TMPDIR=/nonexistent/tmp\n')
        self.assertEqual(gc.unit_tmpdirs(units, exclude=[self.state]), [tmp])
        touch(tmp / 'tmpold' / 'file', mtime=NOW - 30 * HOUR)
        age(tmp / 'tmpold', NOW - 30 * HOUR)
        touch(tmp / 'tmpnew' / 'file', mtime=NOW - 1 * HOUR)
        report = self.collect(tmp=[tmp])
        self.assertEqual(self.removed(report, 'tmp-entry'), [str(tmp / 'tmpold')])
        self.assertTrue((tmp / 'tmpnew').is_dir())

    def runtime_repo(self):
        repo = self.root / 'luna'
        self.git(self.root, 'clone', '-q', str(self.repo), str(repo))
        home = self.root / 'home'
        home.mkdir()
        return repo, home

    def runtime(self, repo, home, name, mtime):
        path = home / ('vizier-card-pipeline-runtime-' + name)
        self.git(repo, 'worktree', 'add', '-q', '--detach', str(path), 'HEAD')
        touch(path / 'target' / 'debug' / 'binary')   # ignored build output goes with the checkout
        age(path, mtime)
        age(repo / '.git' / 'worktrees' / path.name, mtime)
        return path

    def test_runtime_checkouts_go_only_unpinned_old_and_beyond_the_newest(self):
        """Seventy-eight runtime checkouts (about 60 GB) filled alpha's root filesystem (2026-10-15)."""
        repo, home = self.runtime_repo()
        newest = [self.runtime(repo, home, f'{index:09x}', NOW - index * HOUR) for index in range(1, 3)]
        pinned = self.runtime(repo, home, 'aaaaaaaa1', NOW - 20 * 24 * HOUR)
        running = self.runtime(repo, home, 'aaaaaaaa2', NOW - 20 * 24 * HOUR)
        young = self.runtime(repo, home, 'aaaaaaaa3', NOW - 24 * HOUR)
        dirty = self.runtime(repo, home, 'aaaaaaaa4', NOW - 20 * 24 * HOUR)
        (dirty / 'file').write_text('edited\n')
        age(dirty, NOW - 20 * 24 * HOUR)
        old = self.runtime(repo, home, 'aaaaaaaa5', NOW - 20 * 24 * HOUR)
        stray = home / 'vizier-card-pipeline-runtime-aaaaaaaa6'
        touch(stray / 'file', mtime=NOW - 20 * 24 * HOUR)
        age(stray, NOW - 20 * 24 * HOUR)
        references = f'ExecStart=/usr/bin/python3 {pinned}/scripts/driver.py\n'
        runtimes = {'home': home, 'repo': repo, 'references': references}
        policy = {'runtime_keep_newest': 2, 'runtime_age_days': 3.0}
        with mock.patch.object(gc, 'process_commands', lambda: f'python3 {running}/scripts/x.py'):
            plan = self.collect(apply=False, runtimes=runtimes, policy=policy)
            self.assertTrue(old.is_dir())   # a dry run only plans
            self.assertTrue((self.state / 'gc' / 'last-report.dry.json').is_file())
            self.assertFalse((self.state / 'gc' / 'last-report.json').exists())
            report = self.collect(runtimes=runtimes, policy=policy)
        self.assertEqual(self.removed(report, 'runtime-checkout'), [str(old)])
        self.assertEqual([r['path'] for r in plan['removals'] if r['kind'] == 'runtime-checkout'], [str(old)])
        self.assertFalse(old.exists())
        self.assertNotIn(str(old), self.git(repo, 'worktree', 'list'))
        for path in newest + [pinned, running, young, dirty, stray]:
            self.assertTrue(path.is_dir(), path)
        self.assertEqual(report['kept']['runtime-checkout'], {
            'newest runtimes are kept': 2, 'named by a unit or configuration': 1, 'in use by a process': 1,
            'younger than the runtime age': 1, 'tracked changes': 1,
            'not a worktree of the runtime repository': 1})

    def test_runtime_checkouts_on_the_volume_share_the_newest_count_with_home(self):
        """Runtime checkouts moved onto the btrfs volume's runtimes directory (2026-10-26)."""
        repo, home = self.runtime_repo()
        volume = self.root / 'volume-runtimes'
        volume.mkdir()
        newest = self.runtime(repo, volume, 'cccccccc1', NOW - 1 * HOUR)
        old_home = self.runtime(repo, home, 'cccccccc2', NOW - 20 * 24 * HOUR)
        old_volume = self.runtime(repo, volume, 'cccccccc3', NOW - 21 * 24 * HOUR)
        runtimes = {'home': home, 'repo': repo, 'references': '', 'roots': [volume]}
        report = self.collect(runtimes=runtimes, policy={'runtime_keep_newest': 1, 'runtime_age_days': 3.0})
        self.assertEqual(sorted(self.removed(report, 'runtime-checkout')), sorted([str(old_home), str(old_volume)]))
        self.assertTrue(newest.is_dir())
        self.assertFalse(old_volume.exists())
        self.assertNotIn(str(old_volume), self.git(repo, 'worktree', 'list'))
        self.assertEqual(report['policy']['runtimes']['roots'], [str(volume)])

    def test_a_runtime_checkout_is_only_removed_through_its_own_repository(self):
        repo, home = self.runtime_repo()
        path = self.runtime(repo, home, 'bbbbbbbb1', NOW - 20 * 24 * HOUR)
        other = self.root / 'other'
        self.git(self.root, 'clone', '-q', str(self.repo), str(other))
        removal = gc.Removal('runtime-checkout', str(path), str(home.resolve()), 'test', repo=str(other))
        with self.assertRaisesRegex(ValueError, 'not a worktree of'):
            gc.remove_path(removal, FakeBtrfs(self.state))
        with self.assertRaisesRegex(ValueError, 'in the keep list'):
            gc.check_layout('runtime-checkout', home.resolve(), path, keep=frozenset({path.name}))
        with self.assertRaisesRegex(ValueError, 'does not match its layout'):
            gc.check_layout('runtime-checkout', home.resolve(), home.resolve() / 'rustgm')
        self.assertTrue(path.is_dir())

    def test_reference_files_include_units_configs_and_the_configs_units_name(self):
        home = self.root / 'refhome'
        config = self.root / 'state-driver-config.json'
        touch(config, '{"worktree": "/x"}')
        unit = touch(home / '.config' / 'systemd' / 'user' / 'vizier-driver.service',
                     f'ExecStart=/usr/bin/python3 driver.py --config {config}\n')
        dropin = touch(home / '.config' / 'systemd' / 'user' / 'vizier-driver.service.d' / 'pin.conf', 'x')
        operator = touch(home / '.vizier' / 'worker-config.json', '{}')
        self.assertEqual(sorted(gc.reference_files(home)), sorted([unit, dropin, operator, config]))

    def test_read_staging_maps_history_to_batches_and_tokens(self):
        value = gc.read_staging(self.db)
        self.assertEqual(value['batches'][BATCHES['merging'][0]]['status'], 'merging')
        self.assertEqual(value['finished'][BATCHES['settled-old'][0]], NOW - 30 * HOUR)
        self.assertEqual(value['retained_settled'], {BATCHES['settled-young'][0], BATCHES['settled-new2'][0]})
        self.assertIn(TOKENS['finished-old'], value['completed'])
        self.assertNotIn(TOKENS['unfinished'], value['completed'])
        self.assertEqual(value['repo'], str(self.repo))


if __name__ == '__main__':
    unittest.main()
