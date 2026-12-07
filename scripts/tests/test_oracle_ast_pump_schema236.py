"""Exercise finite pump pilot matching against the schema 236 shape."""
import unittest
from unittest.mock import patch
import oracle_ast_template_pilot as pilot

class PumpSchema236Tests(unittest.TestCase):
    def test_two_and_three_target_bindings_and_reject_retarget(self):
        self.assertIn(236, pilot.SUPPORTED_SCHEMAS)
        def target(i):
            return {'slot': i, 'count': {'Exactly': {'kind': 'Constant', 'args': 1}},
                    'chooser': None, 'constraints': [], 'distribute': None, 'players': None,
                    **pilot.CREATURE_TARGET}
        def operation(i, power, toughness):
            literal = lambda n: {'kind': 'Constant', 'args': n}
            return {'kind': 'CreateContinuousEffect', 'args': {
                'source': {'kind': 'Source'}, 'duration': 'EndOfTurn', 'evaluation': 'Snapshot',
                'affected': {'Objects': {'kind': 'One', 'args': {'kind': 'Target', 'args': {'slot': i, 'index': 0}}}},
                'changes': [{'kind': 'Pump', 'args': {'power': literal(power), 'toughness': literal(toughness)}}]}}
        card = {'characteristics': {'card_types': ['Instant'], 'mana_cost': [{'Color': 'Blue'}, {'Color': 'Black'}]}}
        source = {'set': 'ALA', 'name': 'Agony Warp'}
        with patch.object(pilot, 'spell_operations', return_value=([target(0), target(1)], [operation(0,-3,0), operation(1,0,-3)])):
            row, = pilot.separate_pump_instances(card, source)
            self.assertEqual(row['bindings']['power'], 7)
            self.assertEqual(row['bindings']['toughness'], 10)
            self.assertTrue(row['template'].endswith('separate_target_pumps_target_departure'))
        with patch.object(pilot, 'spell_operations', return_value=([target(i) for i in range(3)], [operation(i,1,1) for i in range(3)])):
            row, = pilot.separate_pump_instances(card, {'set':'RAV','name':'Seeds of Strength'})
            self.assertEqual((row['bindings']['power'], row['bindings']['toughness']), (13,13))
            self.assertTrue(row['template'].endswith('three_target_pumps_reuse_target'))
        retarget = {'kind':'Retarget','args': {'actor': {}, 'object': {}, 'targets': {}, 'suppress_triggers': None}}
        with patch.object(pilot, 'spell_operations', return_value=([target(0), target(1)], [operation(0,-3,0), retarget])):
            self.assertEqual(pilot.separate_pump_instances(card, source), [])

if __name__ == '__main__': unittest.main()
