import sys
from pathlib import Path
import unittest
import json
import tempfile
from unittest.mock import patch
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_vocabulary_trace as trace


def varint(value):
    output = bytearray()
    while value > 127:
        output.append((value & 127) | 128)
        value >>= 7
    return bytes(output + bytes([value]))


def message(number, payload):
    return varint(number * 8 + 2) + varint(len(payload)) + payload


def hash_value(value):
    return message(1, bytes([value]) * 32)


def header(rules=1, pack=2, other=7):
    return message(3, hash_value(other)) + message(4, hash_value(rules)) + message(5, hash_value(pack))


def vocab(rules=1, pack=2):
    return {'ruleset_hash': (bytes([rules]) * 32).hex(), 'cardpack_hash': (bytes([pack]) * 32).hex()}


class TraceSubsetTests(unittest.TestCase):
    def test_batch_preserves_payload_and_binds_recomputed_hashes(self):
        old = message(3, b'event') + message(4, hash_value(1)) + message(5, hash_value(2))
        new = message(3, b'event') + message(4, hash_value(3)) + message(5, hash_value(4))
        self.assertEqual(trace.check_batch(old, new, '01' * 32, '03' * 32), ('02' * 32, '04' * 32))
        with self.assertRaisesRegex(ValueError, 'independently replayed'):
            trace.check_batch(old, new, '01' * 32, '05' * 32)

    def test_event_identity_difference_fails_with_concrete_path(self):
        old = message(3, b'\x08\x01') + message(4, hash_value(1)) + message(5, hash_value(2))
        new = message(3, b'\x08\x02') + message(4, hash_value(3)) + message(5, hash_value(4))
        schema = {'vizier.mtg.v2.CommittedBatch': [{'number': 3, 'name': 'events', 'message': 'Event'}],
                  'Event': [{'number': 1, 'name': 'semantic_id', 'message': None}]}
        with self.assertRaisesRegex(ValueError, r'events\[0\].semantic_id\[0\]: 1 -> 2'):
            trace.check_batch(old, new, '01' * 32, '03' * 32, schema)

    def test_only_bound_catalog_header_fields_can_differ(self):
        trace.check_header(header(), header(3, 4), vocab(), vocab(3, 4))
        with self.assertRaisesRegex(ValueError, 'non-catalog'):
            trace.check_header(header(), header(3, 4, 8), vocab(), vocab(3, 4))
        with self.assertRaisesRegex(ValueError, 'exact compiled'):
            trace.check_header(header(), header(3, 4), vocab(), vocab(3, 5))

    def test_snapshot_preserves_unknown_and_authoritative_fields(self):
        def snapshot(head, state, chain, payload):
            return message(1, head) + message(7, payload) + message(21, hash_value(chain)) + message(23, hash_value(state))
        old, new = snapshot(header(), 5, 6, b'object'), snapshot(header(3, 4), 7, 8, b'object')
        args = (vocab(), vocab(3, 4), '05' * 32, '07' * 32, '06' * 32, '08' * 32)
        trace.check_snapshot(old, new, *args)
        with self.assertRaisesRegex(ValueError, 'authoritative state'):
            trace.check_snapshot(old, new + message(99, b'new'), *args)
        with self.assertRaisesRegex(ValueError, 'authoritative state'):
            trace.check_snapshot(old, snapshot(header(3, 4), 7, 8, b'changed'), *args)

    def test_self_consistent_unanchored_base_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            dirs = [Path(directory) / name for name in ('base', 'source')]
            cases = [{'case': f'compliance/cases/test-{i}.mtg', 'card': 'card', 'cluster': 'cluster',
                      'command_trace_hash': '01' * 32, 'event_chain_hash': '02' * 32}
                     for i in range(24)]
            observed = json.loads(json.dumps(cases))
            observed[0]['command_trace_hash'] = '04' * 32
            for path in dirs:
                path.mkdir()
                (path / 'wire-schema.json').write_text('[]')
                (path / 'trace-index.json').write_text(json.dumps({'contract': trace.CONTRACT, 'cases': observed}))
                (path / 'baseline.json').write_text(json.dumps({'schema': 1, 'hash_domains': {}, 'cases': cases}))
                receipt = {'binding': {'protected_sources': 'same', 'template_sha256': 'same', 'helper_sha256': 'same'},
                           'artifacts': {file.name: trace.legacy.digest(file.read_bytes()) for file in path.iterdir()}}
                (path / 'export-receipt.json').write_text(json.dumps(receipt))
            with patch.object(trace.vocabulary, 'compare', return_value={'cases': []}):
                with self.assertRaisesRegex(ValueError, 'retained production baseline'):
                    trace.compare(*dirs, {}, {})

    def test_duplicate_hash_and_malformed_wire_rejected(self):
        with self.assertRaises(ValueError):
            trace.hash_bytes(hash_value(1) + hash_value(1))
        for payload in (b'\x00', b'\x0b', b'\x0a\x08a', b'\x08\x80\x00'):
            with self.assertRaises(ValueError):
                trace.fields(payload)


if __name__ == '__main__':
    unittest.main()

class MappedTraceTests(unittest.TestCase):
    def test_mapped_batch_still_binds_production_hashes_and_other_payloads(self):
        from card_agent_vocabulary_wire import CARD_ID, WRAPPER
        schema={'vizier.mtg.v2.CommittedBatch':[{'number':3,'name':'id','kind':'message','message':CARD_ID}],CARD_ID:WRAPPER}
        old=message(3,b'\x08\x01')+message(4,hash_value(1))+message(5,hash_value(2))
        new=message(3,b'\x08\x02')+message(4,hash_value(3))+message(5,hash_value(4))
        maps={CARD_ID:{1:2}}
        self.assertEqual(trace.check_batch(old,new,'01'*32,'03'*32,schema,maps),('02'*32,'04'*32))
        with self.assertRaisesRegex(ValueError,'independently replayed'):
            trace.check_batch(old,new,'01'*32,'05'*32,schema,maps)
        with self.assertRaises(ValueError):
            trace.check_batch(old,new+message(99,b'changed'),'01'*32,'03'*32,schema,maps)
