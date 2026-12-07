"""A foundation packet's unlock count: released cards, the template share, and what still waits on another family."""

from pathlib import Path
import sys
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import card_agent_dashboard_unlocks as unlocks  # noqa: E402


def card(name, missing, keywords=None):
    return {'oracle_id': name.lower(), 'name': name, 'missing': frozenset(missing), 'keywords': keywords}


CARDS = [
    card('Thornweald Archer', {'deathtouch'}, ('deathtouch', 'reach')),   # keyword-only: a template once deathtouch has one
    card('Vampire Nighthawk', {'deathtouch', 'lifelink'}, ('deathtouch', 'flying', 'lifelink')),  # waits on lifelink too
    card('Basilisk', {'deathtouch'}, None),                                  # text beyond keywords: a harvest packet
    card('Ambush Viper', {'deathtouch', 'flash'}, ('deathtouch', 'flash')),
    card('Story Seeker', {'lifelink'}, ('lifelink',)),                      # names none of the packet's families
]
TEMPLATED = frozenset({'reach', 'flying', 'first strike'})


class UnlockTests(unittest.TestCase):
    def test_released_template_and_waiting_counts(self):
        value = unlocks.packet_unlocks(['deathtouch'], ['deathtouch'], CARDS, TEMPLATED)
        self.assertEqual((value['cards'], value['template'], value['model']), (2, 1, 1))
        self.assertEqual(value['waiting_on'], {'lifelink': 1, 'flash': 1})
        self.assertEqual(value['sample'], ['Thornweald Archer', 'Basilisk'])

    def test_a_foundation_without_a_template_releases_only_model_packets(self):
        value = unlocks.packet_unlocks(['deathtouch'], [], CARDS, TEMPLATED)
        self.assertEqual((value['cards'], value['template'], value['model']), (2, 0, 2))

    def test_two_families_in_one_packet_release_their_shared_cards(self):
        value = unlocks.packet_unlocks(['deathtouch', 'flash'], ['deathtouch', 'flash'], CARDS, TEMPLATED)
        self.assertEqual((value['cards'], value['template']), (3, 2))
        self.assertEqual(value['waiting_on'], {'lifelink': 1})
        self.assertIsNone(unlocks.packet_unlocks([], [], CARDS, TEMPLATED))

    def test_only_unreleased_registering_packets_get_a_count_and_a_broken_table_never_breaks_the_page(self):
        staging = {'packets': [{'id': 'a', 'status': 'queued', 'families': ['deathtouch'], 'templates': ['deathtouch']},
                               {'id': 'b', 'status': 'released', 'families': ['deathtouch']},
                               {'id': 'c', 'status': 'queued', 'families': []}]}
        with mock.patch.object(unlocks, 'table', return_value={'cards': CARDS, 'templated': TEMPLATED}):
            value = unlocks.with_unlocks(staging, Path('/fixture'))
        self.assertEqual(value['packets'][0]['unlocks']['cards'], 2)
        self.assertNotIn('unlocks', value['packets'][1])
        self.assertNotIn('unlocks', value['packets'][2])
        # Until the table is built, packets carry no count rather than the page waiting on the build.
        with mock.patch.object(unlocks, 'table', return_value=None):
            value = unlocks.with_unlocks(staging, Path('/fixture'))
        self.assertNotIn('unlocks', value['packets'][0])
        with mock.patch.object(unlocks, 'pending_cards', side_effect=OSError('no fixtures')), \
                mock.patch.object(unlocks, 'templated_keywords', return_value=frozenset()):
            built = unlocks.build_now(Path('/fixture'))
        self.assertEqual((built['cards'], built['error']), ([], 'no fixtures'))
        self.assertIs(unlocks.with_unlocks(None), None)

    def test_a_held_family_carries_its_reason_to_its_packet_and_the_pipeline_view(self):
        reason = 'planeswalkers are not implemented; attacking one needs a public protocol v2 change'
        held = {'trample-over-planeswalkers': reason}
        cards = CARDS + [
            {**card('Thrasta, Tempest\'s Roar', {'trample-over-planeswalkers'}), 'held': held},
            {**card('Walker Stomper', {'trample-over-planeswalkers', 'deathtouch'}), 'held': held},
        ]
        # A parked foundation for the held family says it is held and why, before what it would release.
        value = unlocks.packet_unlocks(['trample-over-planeswalkers'], [], cards, TEMPLATED)
        self.assertEqual((value['cards'], value['held']), (1, held))
        # A packet whose cards also wait on the held family names the hold among what they wait on.
        value = unlocks.packet_unlocks(['deathtouch'], [], cards, TEMPLATED)
        self.assertEqual((value['waiting_on']['trample-over-planeswalkers'], value['held']), (1, held))
        self.assertEqual(unlocks.packet_unlocks(['lifelink'], [], cards, TEMPLATED)['held'], {})
        # With no packet at all, the pipeline view still lists the held family, its reason and its cards.
        self.assertEqual(unlocks.held_families(cards), [
            {'family': 'trample-over-planeswalkers', 'reason': reason, 'cards': 2,
             'sample': ["Thrasta, Tempest's Roar", 'Walker Stomper']}])
        staging = {'packets': [{'id': 'a', 'status': 'queued', 'families': ['deathtouch']}]}
        with mock.patch.object(unlocks, 'table', return_value={'cards': cards, 'templated': TEMPLATED}):
            value = unlocks.with_unlocks(staging, Path('/fixture'))
        self.assertEqual(value['held_families'][0]['reason'], reason)
        with mock.patch.object(unlocks, 'table', return_value={'cards': CARDS, 'templated': TEMPLATED}):
            self.assertEqual(unlocks.with_unlocks(staging, Path('/fixture'))['held_families'], [])

    def test_the_table_builds_on_its_own_thread_and_is_served_once_ready(self):
        root = Path('/fixture-threaded')
        done = __import__('threading').Event()
        def pending(_root):
            done.wait(5)
            return CARDS
        with mock.patch.object(unlocks, 'pending_cards', side_effect=pending), \
                mock.patch.object(unlocks, 'templated_keywords', return_value=TEMPLATED):
            self.assertIsNone(unlocks.table(root))   # first call starts the build and returns nothing
            done.set()
            for _ in range(50):
                if unlocks.table(root): break
                __import__('time').sleep(0.05)
            self.assertEqual(len(unlocks.table(root)['cards']), len(CARDS))


class PendingPoolTests(unittest.TestCase):
    def test_the_dashboard_counts_the_planners_pool_without_deferred_cards(self):
        """An Un-set card and an acorn card leave both the planner's pool and the dashboard's pending count."""
        import tempfile
        import card_agent_optimistic_capability as capability
        from card_agent_optimistic_intake import catalog
        from test_card_agent_lane_source_admission import restamped_source_files, source_checkout
        packed, files = restamped_source_files(**{'2': {'security_stamp': 'acorn'}, '3': {'set_type': 'funny'}})
        files['policy/proven-features.json'] = capability.proven_features.POLICY.read_text()
        with tempfile.TemporaryDirectory() as directory:
            repo, base, snapshot = source_checkout(directory, packed, files)
            _, frames, _, _ = catalog(repo, base, snapshot, ['TST'], [], 'capability')
            planned = {card['oracle_id'] for _, card in capability.canonical_pool(frames)}
            # Every pool card waits on a family, so the dashboard lists the whole pool.
            with mock.patch.object(capability, 'card_pioneers', return_value={'unbuilt'}):
                pending = {card['oracle_id'] for card in unlocks.pending_cards(repo)}
        self.assertEqual(pending, planned)
        self.assertEqual(len(planned), 6)
        self.assertFalse({'30000000-0000-4000-8000-000000000002', '30000000-0000-4000-8000-000000000003'} & planned)


if __name__ == '__main__':
    unittest.main()
