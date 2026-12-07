import importlib.util
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import card_agent_optimistic as staging

spec = importlib.util.spec_from_file_location('watch', Path(__file__).resolve().parents[1] / 'card-agent-optimistic-watch.py')
watch = importlib.util.module_from_spec(spec)
spec.loader.exec_module(watch)


class WatchTests(unittest.TestCase):
    def snapshot(self, a='running', b='candidate', batches=None):
        return {'config': {'paused': False}, 'packets': [{'id': 'a', 'status': a}, {'id': 'b', 'status': b}],
                'batches': batches or []}

    def test_waits_for_both_candidates(self):
        self.assertEqual(watch.decision(self.snapshot(), ['a', 'b']), 'waiting')
        self.assertEqual(watch.decision(self.snapshot('candidate'), ['a', 'b']), 'freeze')

    def test_pause_failure_and_changed_membership_do_not_freeze(self):
        self.assertEqual(watch.decision(self.snapshot('parked'), ['a', 'b']), 'blocked')
        value = self.snapshot('candidate'); value['config']['paused'] = True
        self.assertEqual(watch.decision(value, ['a', 'b']), 'paused')
        with self.assertRaisesRegex(ValueError, 'membership'):
            watch.decision(self.snapshot(), ['a', 'c'])

    def test_reuses_frozen_batch_without_refreezing(self):
        self.assertEqual(watch.decision(self.snapshot(batches=[{'id': 'batch', 'status': 'frozen'}]), ['a', 'b']), 'prepare')
        self.assertEqual(watch.decision(self.snapshot(batches=[{'id': 'batch', 'status': 'conflict'}]), ['a', 'b']), 'prepared')

    def test_retained_predecessor_is_not_an_active_cohort_member(self):
        value = self.snapshot('candidate')
        value['packets'].append({'id': 'old', 'status': 'released'})
        self.assertEqual(watch.decision(value, ['a', 'b']), 'freeze')
        with self.assertRaisesRegex(ValueError, 'membership'):
            watch.decision(value, ['a', 'old'])
        value['packets'][-1]['status'] = 'parked'
        with self.assertRaisesRegex(ValueError, 'membership'):
            watch.decision(value, ['a', 'b'])

    def test_settled_cohort_is_terminal_but_unrelated_active_work_is_not_hidden(self):
        value = self.snapshot('released', 'released', [{'id':'done','status':'settled','packets':['a','b']}])
        self.assertEqual(watch.decision(value, ['a','b']), 'settled')
        value['packets'].append({'id':'unrelated','status':'running'})
        with self.assertRaisesRegex(ValueError, 'membership'):
            watch.decision(value, ['a','b'])

    def test_scope_successor_is_selected_instead_of_retained_predecessor(self):
        value = self.snapshot('consolidating', 'consolidating', [
            {'id':'old','status':'scope-superseded','packets':['a','b']},
            {'id':'new','status':'frozen','packets':['a','b'],'scope_predecessor':'old'}])
        self.assertEqual(watch.decision(value, ['a','b']), 'prepare')
        self.assertEqual(watch.selected_batch(value, ['a','b'])['id'], 'new')
        value['batches'][1]['status'] = 'review-required'
        self.assertEqual(watch.decision(value, ['a','b']), 'prepared')
        value['batches'][1]['packets'] = ['a','unrelated']
        with self.assertRaisesRegex(ValueError, 'successor membership'):
            watch.decision(value, ['a','b'])

    def test_scope_predecessor_without_unique_successor_is_rejected(self):
        value = self.snapshot(batches=[{'id':'old','status':'scope-superseded','packets':['a','b']}])
        with self.assertRaisesRegex(ValueError, 'successor membership'):
            watch.decision(value, ['a','b'])

    def test_historical_delivered_cohort_does_not_block_next_cohort(self):
        value = self.snapshot('candidate', batches=[{'id':'old','status':'settled','packets':['prior']}])
        value['packets'].append({'id':'prior','status':'released'})
        self.assertEqual(watch.decision(value, ['a','b']), 'freeze')
        value['batches'][0]['status'] = 'review-required'
        with self.assertRaisesRegex(ValueError, 'membership'):
            watch.decision(value, ['a','b'])

    def test_settled_status_does_not_hide_missing_or_partial_membership(self):
        for batch in ({'id':'done','status':'settled'},
                      {'id':'done','status':'settled','packets':['a']},
                      {'id':'done','status':'settled','packets':['missing']}):
            with self.subTest(batch=batch), self.assertRaisesRegex(ValueError, 'membership'):
                watch.decision(self.snapshot('released','released',[batch]), ['a','b'])

    def test_terminal_settlement_never_invokes_prepare(self):
        value = self.snapshot('released','released',[{'id':'done','status':'settled','packets':['a','b']}])
        args = SimpleNamespace(repo=Path('/repo'), database=Path('/db'), ssh='host', timeout=10,
                               packets=['a','b'], worktree=Path('/worktree'))
        with patch.object(watch.subprocess,'run',return_value=SimpleNamespace(stdout=json.dumps(value))) as run:
            with redirect_stdout(io.StringIO()):
                self.assertEqual(watch.run(args), 0)
        self.assertEqual(run.call_count, 1)
        self.assertTrue(run.call_args.args[0][-1].endswith(' status'))

    def test_status_cli_projects_exact_batch_membership_without_manifest_contents(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory)/'staging.sqlite'
            with sqlite3.connect(database) as db:
                db.executescript('''
                    CREATE TABLE staging_config(policy TEXT,repo TEXT,base TEXT,capacity INTEGER,paused INTEGER);
                    INSERT INTO staging_config VALUES('card-optimistic-staging-v1','/repo','base',16,0);
                    CREATE TABLE packets(id TEXT,job TEXT,digest TEXT,status TEXT,candidate TEXT,attempt TEXT);
                    CREATE TABLE batches(id TEXT,status TEXT,worktree TEXT,manifest TEXT);
                    CREATE TABLE history(id INTEGER PRIMARY KEY,kind TEXT,payload TEXT);
                ''')
                manifest = {
                    'packets':[{'job':{'job_id':'a','prompt':'SECRET'}}],
                    'scope_amendment':{'prior_batch':'old','reason':'SECRET'}}
                db.execute('INSERT INTO batches VALUES(?,?,?,?)', ('new','frozen','/worktree',json.dumps(manifest)))
                db.execute('INSERT INTO history(kind,payload) VALUES(?,?)',('consolidation-scope-amended',
                    json.dumps({'batch':staging.digest(manifest)[:24],'amendment':manifest['scope_amendment']})))
            value = subprocess.check_output([sys.executable,str(Path(watch.__file__).with_name('card-agent-optimistic.py')),
                                             '--database',str(database),'status'],text=True)
        self.assertNotIn('SECRET',value)
        batch = json.loads(value)['batches'][0]
        self.assertEqual(batch['packets'], ['a'])
        self.assertEqual(batch['scope_predecessor'], 'old')

    def test_scope_and_target_chain_selects_only_exact_live_successor(self):
        value=self.snapshot('consolidating','consolidating',[
            {'id':'original','status':'scope-superseded','packets':['a','b']},
            {'id':'scope','status':'target-superseded','packets':['a','b'],'scope_predecessor':'original'},
            {'id':'target','status':'frozen','packets':['a','b'],'target_predecessor':'scope'}])
        self.assertEqual(watch.selected_batch(value,['a','b'])['id'],'target')
        self.assertEqual(watch.decision(value,['a','b']),'prepare')
        value['batches'][-1]['packets']=['a','unrelated']
        with self.assertRaisesRegex(ValueError,'membership'):
            watch.decision(value,['a','b'])
