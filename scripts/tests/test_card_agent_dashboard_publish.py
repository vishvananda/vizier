import gzip
import json
import os
from pathlib import Path
import tempfile
import threading
import unittest

import card_agent_dashboard_publish as publisher

ENVELOPE = {'error': None, 'source': 'ralph', 'staging': {'data': {'packets': []}}, 'repair': {'status': 'idle'},
            'data': {'read_at': '2026-09-19T00:00:00+00:00', 'cards': [{'id': 'o', 'name': 'Card'}],
                     'jobs': [{'id': 'packet', 'route': 'staging'}, {'id': 'drk-parsed-01'}],
                     'builds': [1], 'build_stages': [1], 'worksets': [1], 'epochs': [1], 'lanes': [1],
                     'cost': {'estimated_usd': 1.0}, 'daily': [], 'phases': ['Closed'], 'notes': [], 'coverage': {}}}


class PublishTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.token = Path(self.temporary.name) / 'token'
        self.token.write_text('t' * 32 + '\n')
        self.token.chmod(0o600)

    def test_the_published_copy_keeps_what_the_page_reads_and_drops_the_retired_route(self):
        sent = json.loads(gzip.decompress(publisher.body(ENVELOPE)))
        self.assertEqual(sent['data']['jobs'], [{'id': 'packet', 'route': 'staging'}])
        self.assertEqual(sorted(sent['data']), ['cards', 'cost', 'coverage', 'daily', 'jobs', 'notes', 'phases', 'read_at'])
        self.assertEqual((sent['staging'], sent['repair']), (ENVELOPE['staging'], ENVELOPE['repair']))
        self.assertIn('builds', ENVELOPE['data'])  # the local snapshot is not mutated
        self.assertEqual(publisher.body(ENVELOPE), publisher.body(ENVELOPE))  # same snapshot, same bytes
        with self.assertRaisesRegex(ValueError, 'over the'):
            publisher.body({**ENVELOPE, 'pad': os.urandom(2_000_000).hex()})

    def test_the_published_copy_leaves_out_what_only_the_ledger_needs(self):
        envelope = {**ENVELOPE, 'staging': {'data': {'packets': [
                        {'id': 'packet', 'stage': 'editing', 'oracle_ids': ['b']},
                        {'id': 'done', 'stage': 'delivered', 'oracle_ids': ['a']}], 'delivered_packets': [{'id': 'old'}]}},
                    'data': {**ENVELOPE['data'], 'cards': [
                        {'id': 'a', 'phase': 'Closed', 'closure_seconds': 61.7, 'age_seconds': 99.2},
                        {'id': 'b', 'phase': 'Editing', 'closure_seconds': None, 'age_seconds': 30.4}]}}
        sent = json.loads(gzip.decompress(publisher.body(envelope)))
        # The page finds a delivered packet's cards in the ledger by job id.
        self.assertEqual(sent['staging'], {'data': {'packets': [{'id': 'packet', 'stage': 'editing', 'oracle_ids': ['b']},
                                                                {'id': 'done', 'stage': 'delivered'}]}})
        self.assertEqual(sent['data']['cards'], [{'id': 'a', 'phase': 'Closed', 'closure_seconds': 62},
                                                 {'id': 'b', 'phase': 'Editing', 'closure_seconds': None, 'age_seconds': 30}])
        self.assertIn('delivered_packets', envelope['staging']['data'])  # the local snapshot is not mutated

    def test_the_token_comes_only_from_a_private_file(self):
        self.assertEqual(publisher.token(self.token), 't' * 32)
        self.token.chmod(0o644)
        with self.assertRaisesRegex(ValueError, 'private'):
            publisher.token(self.token)
        self.token.chmod(0o600)
        self.token.write_text('short')
        with self.assertRaisesRegex(ValueError, 'too short'):
            publisher.token(self.token)

    def test_a_request_carries_the_token_the_encoding_and_an_agent_the_edge_accepts(self):
        seen = {}
        class Response:
            def __enter__(self): return self
            def __exit__(self, *_): return False
            def read(self, _): return b'{"published_at": 5, "sha256": "x"}'
        def opener(request, timeout):
            seen.update(method=request.get_method(), url=request.full_url, headers=dict(request.header_items()),
                        body=request.data, timeout=timeout)
            return Response()
        result = publisher.publish('https://vizier.fyi/api/workshop/snapshot', 't' * 32, b'gz', opener=opener)
        self.assertEqual(result['published_at'], 5)
        self.assertEqual((seen['method'], seen['body']), ('PUT', b'gz'))
        headers = {key.lower(): value for key, value in seen['headers'].items()}
        self.assertEqual(headers['authorization'], 'Bearer ' + 't' * 32)
        self.assertEqual(headers['content-encoding'], 'gzip')
        self.assertNotIn('python', headers['user-agent'].lower())

    def test_failures_are_logged_once_and_never_stop_the_loop_and_an_unavailable_snapshot_is_not_sent(self):
        stop, sent, lines = threading.Event(), [], []
        snapshots = iter([ENVELOPE, {**ENVELOPE, 'data': None}, ENVELOPE, ENVELOPE, ENVELOPE])
        def snapshot():
            try:
                return next(snapshots)
            except StopIteration:
                stop.set()
                return {**ENVELOPE, 'data': None}
        def send(url, bearer, payload):
            sent.append(len(payload))
            if len(sent) in (2, 3):
                raise OSError('edge unreachable')
        publisher.run(snapshot, 'https://vizier.fyi/api/workshop/snapshot', self.token, 0, stop=stop, send=send,
                      log=lines.append)
        self.assertEqual(len(sent), 4)  # the unavailable snapshot was skipped
        self.assertEqual(lines, ['workshop publish failed: OSError: edge unreachable', 'workshop publish recovered'])


if __name__ == '__main__':
    unittest.main()
