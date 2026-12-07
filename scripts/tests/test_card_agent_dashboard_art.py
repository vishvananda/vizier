import json
from pathlib import Path
import tempfile
import unittest

from card_agent_dashboard_art import Printings, with_printings

ONE, TWO = '84f2c8f5-8e11-4639-b7de-00e4a2cbabee', 'a2c5ee76-6084-413c-bb70-45490d818374'


class DashboardArtTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.deck = Path(self.temporary.name)

    def write(self, cards, art, release='r1', art_release='r1'):
        (self.deck / 'catalog.json').write_text(json.dumps({'oracle_release': release, 'cards': cards}))
        (self.deck / 'presentation.json').write_text(json.dumps({'oracle_release': art_release, 'cards': art}))

    def test_cards_take_the_default_printing_of_their_oracle_identity(self):
        self.write([['oracle-a', 'A'], ['oracle-b', 'B'], ['oracle-c', 'C']],
                   [[ONE, 'artist', 'lea'], ['../../etc/passwd', 'x', 'y'], [TWO, 'artist', 'ice']])
        printings = Printings(self.deck).get()
        self.assertEqual(printings, {'oracle-a': ONE, 'oracle-c': TWO})  # an identifier that is not a UUID is never a URL part
        data = {'cards': [{'id': 'oracle-a', 'name': 'A'}, {'id': 'unknown', 'name': 'U'}], 'jobs': []}
        result = with_printings(data, printings)
        self.assertEqual(result['cards'], [{'id': 'oracle-a', 'name': 'A', 'printing_id': ONE}, {'id': 'unknown', 'name': 'U'}])
        self.assertNotIn('printing_id', data['cards'][0])  # the cached snapshot is not mutated

    def test_misaligned_or_missing_catalog_shows_no_art_rather_than_the_wrong_art(self):
        self.write([['oracle-a', 'A']], [[ONE, 'a', 's'], [TWO, 'a', 's']])
        self.assertEqual(Printings(self.deck).get(), {})
        self.write([['oracle-a', 'A']], [[ONE, 'a', 's']], art_release='r2')
        self.assertEqual(Printings(self.deck).get(), {})
        self.assertEqual(Printings(self.deck / 'missing').get(), {})
        self.assertEqual(Printings().get(), {})  # without a catalog the dashboard shows no art
        data = {'cards': [{'id': 'oracle-a'}]}
        self.assertIs(with_printings(data, {}), data)


if __name__ == '__main__':
    unittest.main()
