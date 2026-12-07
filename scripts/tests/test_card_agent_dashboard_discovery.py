"""The discovery panel reads the intake, the sweep ledger and staging read-only and publishes no paths."""

import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_dashboard_discovery as discovery

BASE, OLD = 'a' * 40, 'b' * 40


class DiscoveryPanelTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.intake, self.ledger, self.staging = root / 'intake.sqlite3', root / 'sweeps.jsonl', root / 'staging.sqlite'
        with sqlite3.connect(self.intake) as db:
            db.execute('CREATE TABLE issues (id TEXT PRIMARY KEY, family TEXT NOT NULL, status TEXT NOT NULL, owner TEXT)')
            db.execute('CREATE TABLE occurrences (id TEXT PRIMARY KEY, issue TEXT NOT NULL, descriptor TEXT NOT NULL, resolved_by TEXT)')
            db.execute('CREATE TABLE batches (id TEXT PRIMARY KEY, base TEXT NOT NULL, manifest TEXT NOT NULL, status TEXT NOT NULL)')
            db.execute("INSERT INTO batches VALUES ('discovery-fix-1', ?, '{}', 'reserved')", (BASE,))
            families = {'1' * 64: {'stage': 'root', 'error_kind': 'InvalidObservation', 'subject': None, 'source_card': None},
                        '2' * 64: {'stage': 'payment', 'error_kind': 'InvalidAction', 'subject': None,
                                   'source_card': 'Moltensteel Dragon'}}
            for identity, family in families.items():
                db.execute('INSERT INTO issues VALUES (?,?,?,NULL)', (identity, json.dumps(family), 'pending'))
            occurrences = [('1' * 64, BASE), ('1' * 64, BASE), ('1' * 64, OLD), ('2' * 64, OLD)]
            for index, (issue, commit) in enumerate(occurrences):
                descriptor = {'source_commit': commit, 'case': '/home/x/intake/cases/c/case.json', 'stage': 'root'}
                db.execute('INSERT INTO occurrences VALUES (?,?,?,NULL)', (str(index), issue, json.dumps(descriptor)))
        self.ledger.write_text(''.join(json.dumps({'at': 1000.0 + n, 'base': BASE if n else OLD, 'games': 32,
                                                   'failures': 3, 'ingested_cases': 3, 'issues': ['x'],
                                                   'ingest': 'ingested', 'seconds': 20.0,
                                                   'output': '/mnt/vizier/state/runs/x'}) + '\n' for n in range(3)))
        with sqlite3.connect(self.staging) as db:
            db.execute('CREATE TABLE staging_config(policy TEXT PRIMARY KEY,repo TEXT,base TEXT,capacity INTEGER,paused INTEGER)')
            db.execute('INSERT INTO staging_config VALUES (?,?,?,64,0)', ('p', '/home/x/repo', BASE))
            db.execute('CREATE TABLE packets(id TEXT PRIMARY KEY,job TEXT NOT NULL,digest TEXT NOT NULL,status TEXT NOT NULL,'
                       'candidate TEXT,attempt TEXT)')
            fix = {'job_id': 'discovery-fix-1', 'cards': [],
                   'discovery': {'issues': ['2' * 64], 'source_cards': ['Moltensteel Dragon'],
                                 'manifest': '/home/x/state/discovery/m.json'}}
            db.execute("INSERT INTO packets VALUES ('discovery-fix-1',?,'d','released',NULL,NULL)", (json.dumps(fix),))
            db.execute("INSERT INTO packets VALUES ('card-1',?,'d','reviewed',NULL,NULL)", (json.dumps({'cards': []}),))

    def panel(self):
        source = discovery.Discovery(None, self.intake, self.ledger, self.staging)
        return source, source.get()

    def test_families_sweeps_and_fixes_are_read_on_the_host_and_published_without_paths(self):
        _, value = self.panel()
        self.assertEqual((value['status'], value['base'], value['family_count']), ('ok', BASE[:10], 2))
        root, payment = value['families']
        self.assertEqual((root['occurrences'], root['bases_seen'], root['reproduces'], root['fixes']), (3, 2, True, []))
        self.assertEqual((payment['source_card'], payment['reproduces']), ('Moltensteel Dragon', False))
        self.assertEqual(payment['fixes'], [{'packet': 'discovery-fix-1', 'status': 'released',
                                             'cards': ['Moltensteel Dragon'], 'resolution': 'awaiting replay'}])
        self.assertEqual(value['fixes'][0]['issue'], '2' * 12)
        self.assertEqual((value['sweeps']['count'], value['sweeps']['games'], value['sweeps']['recent'][0]['at']),
                         (3, 96, 1002.0))
        encoded = json.dumps(value)
        self.assertNotIn('/home/', encoded)
        self.assertNotIn('/mnt/', encoded)

    def test_a_family_is_not_judged_at_a_base_no_sweep_has_run_at(self):
        raw = {'base': 'c' * 40, 'families': [{'id': '1' * 64, 'bases': [BASE], 'occurrences': 1}],
               'sweeps': [{'at': 1.0, 'base': BASE}], 'fixes': []}
        self.assertIsNone(discovery.project(raw, now=2.0)['families'][0]['reproduces'])

    def test_a_failed_read_keeps_the_last_panel_and_says_so(self):
        source, first = self.panel()
        self.intake.unlink()
        source.checked = -10 ** 9
        second = source.get()
        self.assertTrue(second['status'].startswith('unavailable'))
        self.assertEqual(second['families'], first['families'])
        with self.assertRaises(ValueError):
            discovery.project({'families': None})


if __name__ == '__main__':
    unittest.main()
