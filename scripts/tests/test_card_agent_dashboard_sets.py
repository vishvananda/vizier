"""Cards implemented against cards available, read from the accepted base's support records."""

import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_dashboard_sets as sets


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@x', *arguments), cwd=root, check=True,
                          capture_output=True, text=True).stdout.strip()


class RemoteProgramTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        git(self.repo, 'init', '-q')
        self.write('AAA', 'Alpha', '1994-01-01', {'aa': 'verified', 'ab': 'verified'})
        self.write('BBB', 'Beta', '2007-07-13', {'aa': 'verified', 'bb': 'pending', 'bc': 'pending'})
        git(self.repo, 'add', '-A')
        git(self.repo, 'commit', '-qm', 'base')
        self.base = git(self.repo, 'rev-parse', 'HEAD')
        # A working-tree change the base does not hold must not count.
        self.write('BBB', 'Beta', '2007-07-13', {'aa': 'verified', 'bb': 'verified', 'bc': 'verified'})
        self.database = self.root / 'staging.sqlite'
        with sqlite3.connect(self.database) as connection:
            connection.execute('CREATE TABLE staging_config(policy TEXT PRIMARY KEY, repo TEXT, base TEXT, capacity INTEGER, '
                               'paused INTEGER)')
            connection.execute('INSERT INTO staging_config VALUES (?, ?, ?, 64, 0)', ('p', str(self.repo), self.base))

    def write(self, code, name, released, cards):
        directory = self.repo / 'fixtures/card-support' / code
        (directory / 'cards/00').mkdir(parents=True, exist_ok=True)
        (directory / 'collection.json').write_text(json.dumps({'set_code': code, 'set_name': name, 'released_at': released}))
        for oracle, status in cards.items():
            (directory / 'cards/00' / f'{oracle}.json').write_text(json.dumps(
                {'name': oracle, 'oracle_id': oracle, 'verification_status': status}))

    def run_program(self, known='-'):
        completed = subprocess.run((sys.executable, '-', str(self.database), known), input=sets.REMOTE_PROGRAM,
                                   text=True, capture_output=True, check=True)
        return sets.valid(json.loads(completed.stdout))

    def test_counts_are_the_bases_by_set_and_distinct_overall(self):
        value = self.run_program()
        self.assertEqual(value['commit'], self.base)
        self.assertEqual([(entry['code'], entry['name'], entry['released_at'], entry['verified'], entry['cards'])
                          for entry in value['sets']],
                         [('AAA', 'Alpha', '1994-01-01', 2, 2), ('BBB', 'Beta', '2007-07-13', 1, 3)])
        # A reprint is one card overall, verified if any printing's record is.
        self.assertEqual((value['verified'], value['cards']), (2, 4))

    def test_an_unmoved_base_is_not_read_again(self):
        self.assertEqual(self.run_program(self.base), {'commit': self.base, 'unchanged': True})


class CoverageSourceTests(unittest.TestCase):
    def test_the_source_keeps_its_counts_until_the_base_moves_and_through_a_failed_read(self):
        replies = [{'commit': 'c1', 'cards': 4, 'verified': 2, 'sets': []}, {'commit': 'c1', 'unchanged': True},
                   subprocess.TimeoutExpired('ssh', 1), {'commit': 'c2', 'cards': 5, 'verified': 3, 'sets': []}]
        calls = []

        def run(argv, **options):
            calls.append(argv[-1])
            reply = replies.pop(0)
            if isinstance(reply, Exception):
                raise reply
            return subprocess.CompletedProcess(argv, 0, json.dumps(reply), '')
        source = sets.SetCoverage('ralph', '/state/staging.sqlite', run=run)
        self.assertEqual(source.get()['verified'], 2)
        for _ in range(2):
            source.checked = None
            self.assertEqual(source.get()['commit'], 'c1')
        source.checked = None
        self.assertEqual(source.get()['commit'], 'c2')
        self.assertTrue(calls[0].endswith(' -'))
        self.assertTrue(all(call.endswith(' c1') for call in calls[1:]))

    def test_a_malformed_reply_is_refused(self):
        for value in ({'commit': 'c', 'cards': -1, 'verified': 0, 'sets': []},
                      {'commit': 'c', 'cards': 1, 'verified': 0, 'sets': [{'code': 'A', 'name': 'A', 'cards': 1, 'verified': 2}]},
                      {'cards': 1, 'verified': 1, 'sets': []}):
            with self.subTest(value=value), self.assertRaises(ValueError):
                sets.valid(value)


if __name__ == '__main__':
    unittest.main()
