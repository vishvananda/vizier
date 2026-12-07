import unittest
from card_agent_vocabulary_wire import CARD_ID, WRAPPER, compare_payload
from test_card_agent_vocabulary_trace import message, varint


def scalar(n, value):
    return varint(n * 8) + varint(value)


class WireProposalTests(unittest.TestCase):
    def setUp(self):
        self.schema = {CARD_ID: WRAPPER, 'Root': [
            {'number': 1, 'kind': 'message', 'message': CARD_ID, 'name': 'definition'},
            {'number': 2, 'kind': 'uint32', 'message': None, 'name': 'other'}]}

    def check(self, a, b, ids=None):
        return compare_payload(a, b, 'Root', self.schema, {CARD_ID: ids or {468: 470}})

    def test_only_exact_typed_wrapper_maps(self):
        a, b = message(1, scalar(1, 468)), message(1, scalar(1, 470))
        result = self.check(a + scalar(2, 468), b + scalar(2, 468))
        self.assertEqual(result['changed_catalog_id_occurrences'], 1)
        self.assertFalse(result['payload_remapping_authorized'])
        with self.assertRaisesRegex(ValueError, 'unmapped'):
            self.check(a + scalar(2, 468), b + scalar(2, 470))

    def test_unknown_fields_are_exact(self):
        a, b = message(1, scalar(1, 468)), message(1, scalar(1, 470))
        self.check(a + message(99, b'x'), b + message(99, b'x'))
        with self.assertRaises(ValueError):
            self.check(a + message(99, b'x'), b + message(99, b'y'))

    def test_default_zero_and_unchanged_ids_still_require_mapping(self):
        self.check(message(1, b''), message(1, scalar(1, 2)), {0: 2})
        with self.assertRaises(ValueError):
            self.check(message(1, scalar(1, 8)), message(1, scalar(1, 8)))

    def test_duplicate_malformed_and_noninjective_ids_fail(self):
        for payload in (scalar(1, 0), scalar(1, 468) * 2, scalar(1, 2**32), message(1, b'x')):
            with self.assertRaises(ValueError):
                self.check(message(1, payload), message(1, payload))
        with self.assertRaises(ValueError):
            self.check(b'', b'', {1: 3, 2: 3})

    def test_component_type_and_changed_schema_cannot_alias_cards(self):
        self.schema['Root'][0]['message'] = 'ComponentDefinitionId'
        with self.assertRaises(ValueError):
            self.check(message(1, scalar(1, 468)), message(1, scalar(1, 470)))
        self.schema[CARD_ID] = []
        with self.assertRaises(ValueError):
            self.check(b'', b'')

    def test_nonminimal_id_varint_cannot_hide_changed_bytes(self):
        canonical = message(1, scalar(1, 1))
        overlong = message(1, b'\x08\x81\x00')
        for before, after in ((canonical, overlong), (overlong, canonical), (overlong, overlong)):
            with self.assertRaisesRegex(ValueError, 'noncanonical'):
                self.check(before, after, {1: 1})

    def test_domains_cannot_share_a_numeric_mapping(self):
        face = 'vizier.mtg.v2.FaceDefinitionId'
        self.schema[face] = WRAPPER
        self.schema['Root'].append({'number': 3, 'kind': 'message', 'message': face, 'name': 'face'})
        a = message(1, scalar(1, 468)) + message(3, scalar(1, 468))
        b = message(1, scalar(1, 470)) + message(3, scalar(1, 471))
        result = compare_payload(a, b, 'Root', self.schema,
                                 {CARD_ID: {468: 470}, face: {468: 471}})
        self.assertEqual(result['changed_catalog_id_occurrences'], 2)
        with self.assertRaises(ValueError):
            compare_payload(a, b, 'Root', self.schema,
                            {CARD_ID: {468: 470}, face: {468: 470}})
        with self.assertRaises(ValueError):
            compare_payload(a, b, 'Root', self.schema, {'vizier.core.v1.PlayerId': {1: 2}})
