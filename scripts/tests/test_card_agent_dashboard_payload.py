import copy
import gzip
from http.server import ThreadingHTTPServer
import importlib.util
import json
from pathlib import Path
import tempfile
import threading
import time
import unittest
from unittest import mock
from urllib.request import Request, urlopen

import card_agent_dashboard_payload as payload
from card_agent_dashboard_payload import Payload, RESTART_NOTE, accepts_gzip, served

# What dashboard.js and status.mjs read from each record, and the publisher's job route.
PAGE_JOB = ('id', 'kind', 'status', 'created_at', 'closed_at', 'closure_seconds', 'failure_reason', 'waiting_on',
            'cost', 'attempts', 'route')
PAGE_ATTEMPT_EXECUTION = ('profile', 'model', 'reasoning_effort', 'no_model', 'not_launched')
PAGE_CARD = ('id', 'name', 'sets', 'jobs', 'phase', 'route', 'job_id', 'closed_at', 'closure_seconds', 'age_seconds',
             'shared_batch', 'printing_id', 'cost')
PAGE_PACKET = ('id', 'cards', 'oracle_ids', 'families', 'card_sets', 'set_code', 'open_grant', 'status', 'stage',
               'admitted_at', 'status_at', 'delivered_at', 'batch', 'parked_reason', 'attempts', 'usage_coverage',
               'model', 'reasoning_effort', 'no_model', 'usage', 'usage_models', 'kind', 'unlocks')
ORACLE = '00000000-0000-4000-8000-000000000001'


def attempt(number):
    return {'id': f'x#{number}', 'job_id': 'x', 'started_at': f'2026-09-2{number}T00:00:00Z',
            'finished_at': None, 'stage': 'editing', 'worker': 'ralph', 'timing_source': 'staging',
            'execution': {'profile': 'Packet editor', 'model': 'gpt-6-luna', 'reasoning_effort': 'high',
                          'no_model': False, 'not_launched': True, 'lane': 'luna-edit',
                          'usage': {'input_tokens': 1000, 'output_tokens': 10}, 'host': 'ralph'}}


def job(identity, route):
    record = {key: f'{key}-value' for key in PAGE_JOB}
    record.update(id=identity, route=route, waiting_on=[], cost={'estimated_usd': 1.0},
                  attempts=[attempt(1), attempt(2)])
    record.update({key: 'unread' for key in payload.UNREAD_JOB})
    return record


def envelope():
    card = {key: f'{key}-value' for key in PAGE_CARD}
    card.update(id=ORACLE, sets=['LEG'], jobs=['p-1'], cost={'estimated_usd': 2.0, 'unknown_attempts': 1},
                inventory_status='verified')
    packet = {key: f'{key}-value' for key in PAGE_PACKET}
    packet.update(id='p-1', cards=['Card 1'], oracle_ids=[ORACLE])
    packet.update({key: 'unread' for key in payload.UNREAD_PACKET})
    data = {'read_at': '2026-09-25T00:00:00Z', 'cards': [card], 'jobs': [job('p-1', 'staging'), job('legacy-1', 'A')],
            'executions': [{'id': 'e', 'lane': {'current': True}}], 'daily': [], 'phases': ['Closed'], 'notes': [],
            'coverage': {}, 'inventory': {'sets': {'LEG': 1}}, 'cost': {'estimated_usd': 3.0},
            'build_stages': [{'stage': 'publication'}], 'builds': [1], 'closure': {'p50': 1}}
    return {'data': data, 'error': None, 'source': 'ralph', 'refresh_seconds': 15, 'repair': {'status': 'idle'},
            'staging': {'data': {'read_at': '2026-09-25T00:00:00Z', 'packets': [packet], 'batches': []},
                        'error': None},
            'integrator': {'status': 'idle'}, 'ui_revision': 'r1'}


class TrimTests(unittest.TestCase):
    def test_fields_the_page_reads_survive_and_unread_ones_do_not(self):
        original = envelope()
        before = copy.deepcopy(original)
        result = served(original)
        self.assertEqual(original, before)  # the readers' own records are not edited in place
        jobs = {j['id']: j for j in result['data']['jobs']}
        self.assertEqual(set(jobs['p-1']), set(PAGE_JOB))
        self.assertEqual(set(jobs['legacy-1']), set(PAGE_JOB) - {'attempts'})
        self.assertEqual(jobs['p-1']['attempts'], [
            {'started_at': a['started_at'], 'execution': {k: a['execution'][k] for k in PAGE_ATTEMPT_EXECUTION}}
            for a in (attempt(1), attempt(2))])
        self.assertEqual(result['data']['cards'], [{k: v for k, v in before['data']['cards'][0].items()
                                                    if k != 'inventory_status'}])
        (packet,) = result['staging']['data']['packets']
        self.assertEqual(set(packet), set(PAGE_PACKET))
        self.assertNotIn('executions', packet)
        self.assertNotIn('build_stages', result['data'])
        self.assertNotIn('builds', result['data'])
        for key in ('read_at', 'executions', 'daily', 'phases', 'notes', 'coverage', 'inventory', 'cost', 'closure'):
            self.assertEqual(result['data'][key], before['data'][key])
        self.assertEqual({k: v for k, v in result.items() if k not in ('data', 'staging')},
                         {k: v for k, v in before.items() if k not in ('data', 'staging')})

    def test_an_envelope_without_data_or_staging_passes_through(self):
        value = {'data': None, 'error': 'Refresh failed', 'staging': None}
        self.assertEqual(served(value), value)


class EncodingTests(unittest.TestCase):
    def test_accept_encoding_admits_gzip_unless_refused(self):
        for header in ('gzip', 'gzip, deflate, br', 'br;q=1.0, GZIP;q=0.5', 'deflate, gzip;q=1'):
            self.assertTrue(accepts_gzip(header), header)
        for header in (None, '', 'identity', 'br, deflate', 'gzip;q=0', 'gzip;q=0.0', 'x-gzip'):
            self.assertFalse(accepts_gzip(header), header)

    def test_the_gzip_body_is_the_identity_body(self):
        value = Payload.of(envelope())
        self.assertEqual(gzip.decompress(value.gzip), value.identity)
        self.assertEqual(json.loads(value.identity), envelope())


def server_module():
    path = Path(__file__).resolve().parents[1] / 'card-agent-dashboard.py'
    spec = importlib.util.spec_from_file_location('payload_dashboard_server', path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Gate:
    """A legacy source that answers only once released, like a first SSH read after a restart."""

    def __init__(self, data):
        self.data, self.open = data, threading.Event()

    def get(self):
        self.open.wait(10)
        return {'data': self.data, 'error': None, 'source': 'ralph', 'refresh_seconds': 15}


class ServerTests(unittest.TestCase):
    def setUp(self):
        self.server = server_module()
        for name, value in (('integrator_status', {'status': 'idle'}), ('repair_status', {'status': 'idle'}),
                            ('with_printings', lambda data, _printings: data)):
            patcher = mock.patch.object(self.server, name, value if callable(value) else mock.Mock(return_value=value))
            patcher.start()
            self.addCleanup(patcher.stop)
        patcher = mock.patch.object(self.server.Printings, 'get', return_value={})
        patcher.start()
        self.addCleanup(patcher.stop)

    def fetch(self, handler, headers=None):
        with ThreadingHTTPServer(('127.0.0.1', 0), handler) as http:
            thread = threading.Thread(target=http.handle_request)
            thread.start()
            try:
                request = Request(f'http://127.0.0.1:{http.server_port}/api/snapshot', headers=headers or {})
                with urlopen(request, timeout=5) as response:
                    return response.headers, response.read()
            finally:
                thread.join(timeout=5)

    def test_snapshot_is_gzip_only_for_a_client_that_accepts_it(self):
        data = envelope()['data']
        handler = self.server.handler(mock.Mock(get=mock.Mock(return_value={'data': data, 'error': None})))
        plain_headers, plain = self.fetch(handler)
        zipped_headers, zipped = self.fetch(handler, {'Accept-Encoding': 'gzip, deflate'})
        self.assertIsNone(plain_headers['Content-Encoding'])
        self.assertEqual(zipped_headers['Content-Encoding'], 'gzip')
        for headers, body in ((plain_headers, plain), (zipped_headers, zipped)):
            self.assertEqual(headers['Vary'], 'Accept-Encoding')
            self.assertEqual(int(headers['Content-Length']), len(body))
        self.assertLess(len(zipped), len(plain))
        self.assertEqual(gzip.decompress(zipped), plain)
        served_data = json.loads(plain)['data']
        self.assertNotIn('inventory_status', served_data['cards'][0])
        self.assertNotIn('build_stages', served_data)
        self.assertEqual(served_data['cards'][0]['printing_id'], 'printing_id-value')

    def test_a_restart_serves_the_saved_snapshot_until_the_first_build(self):
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory) / 'snapshot.json.gz'
            saved = envelope()
            saved['data']['read_at'] = '2026-09-24T00:00:00Z'
            payload.save(cache, Payload.of(saved))
            live = envelope()['data']
            source = Gate(live)
            handler = self.server.handler(source, prebuild_seconds=3600, snapshot_cache=cache)
            started = time.monotonic()
            headers, body = self.fetch(handler, {'Accept-Encoding': 'gzip'})
            self.assertLess(time.monotonic() - started, 2)  # no wait on the gated source
            before = json.loads(gzip.decompress(body))
            self.assertEqual(before['error'], RESTART_NOTE)
            self.assertEqual(before['data']['read_at'], '2026-09-24T00:00:00Z')
            self.assertEqual(before['ui_revision'], self.server.ui_revision())
            source.open.set()
            deadline = time.monotonic() + 5
            while json.loads(gzip.decompress(cache.read_bytes()))['data']['read_at'] != live['read_at']:
                self.assertLess(time.monotonic(), deadline, 'the first build never saved')
                time.sleep(0.02)
            _, body = self.fetch(handler)
            after = json.loads(body)
            self.assertIsNone(after['error'])
            self.assertEqual(after['data']['read_at'], live['read_at'])
            self.assertEqual(json.loads(gzip.decompress(cache.read_bytes())), after)
            self.assertEqual(list(Path(directory).iterdir()), [cache])  # no temporary file left behind

    def test_a_missing_or_damaged_cache_is_ignored(self):
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory) / 'snapshot.json.gz'
            self.assertIsNone(payload.load(cache, 'r'))
            cache.write_bytes(b'not gzip')
            with mock.patch('builtins.print'):
                self.assertIsNone(payload.load(cache, 'r'))
            cache.write_bytes(gzip.compress(json.dumps({'data': None, 'error': 'x'}).encode()))
            self.assertIsNone(payload.load(cache, 'r'))


if __name__ == '__main__':
    unittest.main()
