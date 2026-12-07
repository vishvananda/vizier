from contextlib import closing
from http.server import ThreadingHTTPServer
import importlib.util
import json
from pathlib import Path
import sqlite3
import tempfile
import threading
import unittest
from unittest import mock
from urllib.request import urlopen

from card_agent_dashboard_optimistic import read
from card_agent_dashboard_staging import (PREPARED_BYTES, STATE_BYTES, overlay, with_generated_packets,
                                           with_local_packet_reviews, with_local_usage)

ORACLE = ['00000000-0000-4000-8000-00000000000' + str(n) for n in range(1, 5)]


def job(identity, cards, roots=True):
    return {'job_id': identity, 'set_code': 'LEG', 'prompt': 'SECRET',
            'cards': [{'name': f'Card {n}', 'oracle_id': ORACLE[n - 1]} for n in cards],
            'path_grant': {'exact': ['x'], **({'roots': ['crates/']} if roots else {})}}


class StagingReaderTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.database = self.root / 'staging.sqlite'
        with closing(sqlite3.connect(self.database)) as db, db:
            db.executescript('''
                CREATE TABLE staging_config(policy TEXT, repo TEXT, base TEXT, capacity INTEGER, paused INTEGER);
                INSERT INTO staging_config VALUES('card-optimistic-staging-v1', '/repo', 'base', 16, 0);
                CREATE TABLE packets(id TEXT,status TEXT,job TEXT,attempt TEXT);
                CREATE TABLE batches(id TEXT,status TEXT,manifest TEXT);
                CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT);
            ''')
            db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('p-old', 'released', json.dumps(job('p-old', [1, 2], False)), None))
            db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('p-open', 'consolidating', json.dumps(job('p-open', [1, 2])), None))
            db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('p-parked', 'parked', json.dumps(job('p-parked', [3])), None))
            db.execute('INSERT INTO batches VALUES(?,?,?)', ('batch-one', 'merging',
                       json.dumps({'packets': [{'job': {'job_id': 'p-open'}}]})))
            for at, kind, payload in [
                    (10, 'admitted', {'job_id': 'p-old'}),
                    (20, 'packet-superseded', {'predecessor': 'p-old', 'successor': 'p-open'}),
                    (21, 'admitted', {'job_id': 'p-parked'}),
                    (30, 'editor-parked', {'job_id': 'p-parked', 'error': 'needs /home/someone/secret/path fixed'}),
                    (40, 'batch-frozen', {'id': 'batch-one'}),
                    (41, 'integration-requested', {'batch': 'batch-one', 'round': 1}),
                    (42, 'integration-requested', {'batch': 'batch-one', 'round': 2}),
                    (43, 'integration-blocked', {'batch': 'batch-one', 'reason': 'budget spent in /tmp/x/log'})]:
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)', (at, kind, json.dumps(payload)))
        (self.root / 'integrator').mkdir()
        (self.root / 'integrator' / 'integrator.json').write_text(json.dumps(
            {'completed_at': 50, 'report': {'status': 'blocked', 'batch': 'batch-one', 'log': str(self.root / 'x')}}))
        (self.root / 'driver').mkdir()
        (self.root / 'driver' / 'driver.json').write_text(json.dumps(
            {'completed_at': 50, 'config': {'database': str(self.database)},
             'operations': {'campaign': {'ok': True, 'result': {'status': 'held', 'reason': 'bound'}}}}))
        events = self.root / 'integrator-worker' / 'batches' / 'batch-one'
        events.mkdir(parents=True)
        (events / 'claude-events.jsonl').write_text('\n'.join(json.dumps(e) for e in [
            {'type': 'assistant', 'message': {'content': 'result'}},
            {'type': 'result', 'total_cost_usd': 1.25}, {'type': 'result', 'total_cost_usd': 0.75}]) + '\n')

    def test_batches_integrator_and_driver_are_read_without_paths_or_prompts(self):
        result = read(self.database)
        text = json.dumps(result)
        for secret in ('SECRET', str(self.root), '/home/someone', '/tmp/x'):
            self.assertNotIn(secret, text)
        packets = {p['id']: p for p in result['packets']}
        self.assertEqual(packets['p-old']['stage'], 'superseded')
        self.assertEqual((packets['p-open']['batch'], packets['p-open']['open_grant']), ('batch-one', True))
        self.assertEqual(packets['p-open']['oracle_ids'], ORACLE[:2])
        self.assertEqual(packets['p-parked']['parked_reason'], 'needs <path> fixed')
        batch = result['batches'][0]
        self.assertEqual((batch['packets'], batch['rounds'], batch['blocked']), (['p-open'], 2, True))
        self.assertEqual(batch['blocked_reason'], 'budget spent in <path>')
        self.assertEqual(result['integrator']['status'], 'blocked')
        self.assertNotIn('log', result['integrator'])
        self.assertEqual(result['driver']['operations']['campaign']['reason'], 'bound')
        self.assertEqual(result['integration_cost'], {'estimated_usd': 2.0, 'sessions': 2, 'partial': False,
            'models': [{'model': None, 'estimated_usd': 2.0, 'input_tokens': 0, 'output_tokens': 0}]})

    def test_a_delivered_packet_past_the_detail_limit_still_names_its_cards(self):
        # 2026-10-28: past 1,000 packets the oldest deliveries fell out of the ledger, and the progress chart
        # counted their ~2,700 cards as implemented before the pipeline.
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('INSERT INTO packets(rowid,id,status,job,attempt) VALUES(0,?,?,?,?)',
                       ('p-done', 'released', json.dumps(job('p-done', [4])), None))
            db.execute('INSERT INTO batches VALUES(?,?,?)', ('batch-done', 'settled', json.dumps({'packets': []})))
            for at, kind, payload in [(5, 'admitted', {'job_id': 'p-done'}),
                                      (8, 'batch-settled', {'batch': 'batch-done', 'packets': ['p-done']})]:
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)', (at, kind, json.dumps(payload)))
        with mock.patch('card_agent_dashboard_optimistic.PACKET_LIMIT', 2):
            result = read(self.database)
        self.assertEqual([p['id'] for p in result['packets']], ['p-parked', 'p-open'])
        # The superseded packet past the limit delivered nothing, so it is not listed.
        done, = result['delivered_packets']
        self.assertEqual((done['id'], done['stage'], done['oracle_ids'], done['card_sets']),
                         ('p-done', 'delivered', [ORACLE[3]], ['LEG']))
        self.assertEqual((done['admitted_at'], done['delivered_at']),
                         ('1970-01-01T00:00:05+00:00', '1970-01-01T00:00:08+00:00'))
        self.assertNotIn('SECRET', json.dumps(result))

    def test_each_batch_shows_its_lane_and_each_lane_its_last_tick(self):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('INSERT INTO batches VALUES(?,?,?)', ('cases-root', 'target-superseded', json.dumps({'packets': []})))
            db.execute('INSERT INTO batches VALUES(?,?,?)', ('cases-next', 'merging', json.dumps({'packets': []})))
            for at, kind, payload in [
                    (44, 'batch-composed', {'batch': 'cases-root', 'kind': 'cases-only', 'lane': 'cases-only'}),
                    (45, 'consolidation-retargeted', {'batch': 'cases-next',
                                                      'reconciliation': {'prior_batch': 'cases-root'}})]:
                db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)', (at, kind, json.dumps(payload)))
        (self.root / 'integrator' / 'integrator-cases-only.json').write_text(json.dumps(
            {'completed_at': 51, 'report': {'status': 'sealed-for-retarget', 'batch': 'cases-next', 'lane': 'cases-only'}}))
        result = read(self.database)
        lanes = {batch['id']: batch['lane'] for batch in result['batches']}
        # A retarget successor keeps its lineage's lane; a batch composed before lanes is the model lane's.
        self.assertEqual(lanes, {'batch-one': 'model', 'cases-root': 'cases-only', 'cases-next': 'cases-only'})
        self.assertEqual(result['integrator']['status'], 'blocked')
        self.assertEqual((result['integrator']['cases_only_lane']['status'], result['integrator']['cases_only_lane']['lane']),
                         ('sealed-for-retarget', 'cases-only'))

    def test_an_unsplit_integrator_cost_belongs_to_the_model_its_stream_started(self):
        stream = self.root / 'integrator-worker-ralph' / 'batches' / 'batch-two' / 'threads'
        stream.mkdir(parents=True)
        (stream / 'claude-events.jsonl').write_text('\n'.join(json.dumps(e) for e in [
            {'type': 'system', 'subtype': 'init', 'model': 'claude-opus-5-5'},
            {'type': 'result', 'total_cost_usd': 4.0}]) + '\n')
        models = {m['model']: m['estimated_usd'] for m in read(self.database)['integration_cost']['models']}
        self.assertEqual(models, {None: 2.0, 'claude-opus-5-5': 4.0})


def legacy(phases):
    return {'read_at': '2026-09-11T20:00:00+00:00', 'cards': [
        {'id': oracle, 'name': f'Card {n + 1}', 'sets': ['LEG'], 'jobs': [], 'phase': phase, 'job_id': None,
         'closed_at': None, 'closure_seconds': None, 'shared_batch': False, 'age_seconds': None,
         'cost': {'estimated_usd': None, 'unknown_attempts': 0, 'partial_attempts': 0}}
        for n, (oracle, phase) in enumerate(zip(ORACLE, phases))],
        'jobs': [], 'executions': [], 'daily': [{'day': '2026-09-10', 'cards': 3}],
        'cost': {'estimated_usd': 10.0, 'models': [{'model': 'gpt-5.6-luna', 'estimated_usd': 1.0,
                                                    'input_tokens': 5, 'output_tokens': 1}]}, 'notes': []}


def packet(identity, status, cards, **extra):
    return {'id': identity, 'status': status, 'cards': [f'Card {n}' for n in cards],
            'oracle_ids': [ORACLE[n - 1] for n in cards], 'set_code': 'LEG', 'open_grant': True,
            'admitted_at': '2026-09-11T19:00:00+00:00', 'attempts': 1, 'model': 'gpt-5.6-luna',
            'usage': {'estimated_usd': 0.5, 'input_tokens': 100, 'output_tokens': 10}, **extra}


class StagingOverlayTests(unittest.TestCase):
    def setUp(self):
        # The overlay folds in the checkout's generated class cards; fixtures start with none.
        patcher = mock.patch('card_agent_dashboard.generated_cards', return_value={})
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_generated_class_cards_count_as_integrated_when_their_cases_landed(self):
        generated = {ORACLE[2]: {'name': 'Card 3', 'sets': {'LEG'}, 'closed_at': '2026-09-23T07:57:44Z'},
                     ORACLE[0]: {'name': 'Card 1', 'sets': {'LEG'}, 'closed_at': '2026-09-23T07:57:44Z'},
                     'new-oracle': {'name': 'Unlisted', 'sets': {'10E'}, 'closed_at': '2026-09-20T20:35:00Z'}}
        staging = {'read_at': '2026-09-23T10:00:00+00:00', 'batches': [], 'packets': [
            packet('p-done', 'released', [1], stage='delivered', admitted_at='2026-09-11T19:00:00+00:00',
                   delivered_at='2026-09-11T19:50:00+00:00')]}
        with mock.patch('card_agent_dashboard.generated_cards', return_value=generated):
            result = overlay(legacy(['Unscheduled'] * 4), staging)
        cards = {card['id']: card for card in result['cards']}
        # A packet's delivery keeps its own record; generated cards close when their cases landed, at no cost.
        self.assertEqual(cards[ORACLE[0]]['route'], 'staging')
        self.assertEqual((cards[ORACLE[2]]['phase'], cards[ORACLE[2]]['route']), ('Closed', 'generated'))
        self.assertEqual(cards[ORACLE[2]]['cost']['estimated_usd'], 0.0)
        self.assertEqual(cards['new-oracle']['sets'], ['10E'])
        self.assertEqual(result['daily'], [{'day': '2026-09-10', 'cards': 3}, {'day': '2026-09-11', 'cards': 1},
                                           {'day': '2026-09-20', 'cards': 1},
                                           {'day': '2026-09-23', 'cards': 1}])

    def test_a_delivered_card_the_inventory_calls_verified_stays_delivered(self):
        staging = {'read_at': '2026-09-23T10:00:00+00:00', 'batches': [], 'packets': [
            packet('p-done', 'released', [1], stage='delivered', admitted_at='2026-09-11T19:00:00+00:00',
                   delivered_at='2026-09-11T19:50:00+00:00')]}
        result = overlay(legacy(['Baseline', 'Baseline']), staging)
        cards = {card['id']: card for card in result['cards']}
        self.assertEqual((cards[ORACLE[0]]['phase'], cards[ORACLE[0]]['route']), ('Closed', 'staging'))
        self.assertEqual(cards[ORACLE[1]]['phase'], 'Baseline')

    def test_a_delivered_packet_past_the_detail_limit_closes_its_cards(self):
        staging = {'read_at': '2026-09-23T10:00:00+00:00', 'batches': [],
                   'packets': [packet('p-open', 'running', [2])],
                   'delivered_packets': [{'id': 'p-done', 'status': 'released', 'stage': 'delivered',
                                          'cards': ['Card 1'], 'oracle_ids': [ORACLE[0]], 'card_sets': ['LEG'],
                                          'set_code': 'LEG', 'kind': 'capability',
                                          'admitted_at': '2026-09-11T19:00:00+00:00',
                                          'delivered_at': '2026-09-11T19:50:00+00:00'}]}
        result = overlay(legacy(['Baseline', 'Unscheduled']), staging)
        cards = {card['id']: card for card in result['cards']}
        self.assertEqual((cards[ORACLE[0]]['phase'], cards[ORACLE[0]]['closed_at']),
                         ('Closed', '2026-09-11T19:50:00+00:00'))
        self.assertEqual(cards[ORACLE[1]]['phase'], 'Editing')
        self.assertIn({'day': '2026-09-11', 'cards': 1}, result['daily'])
        # It carries no attempt record, so it adds no spend.
        self.assertEqual(result['cost']['staging']['editors_usd'], 0.5)

    def test_each_class_promotion_landing_reads_as_a_delivered_template_packet(self):
        generated = {ORACLE[0]: {'name': 'Card 1', 'sets': {'LEG'}, 'closed_at': '2026-09-23T07:57:44Z'},
                     ORACLE[1]: {'name': 'Card 2', 'sets': {'ICE'}, 'closed_at': '2026-09-23T07:57:44Z'},
                     ORACLE[2]: {'name': 'Card 3', 'sets': {'LEG'}, 'closed_at': '2026-09-20T20:35:00Z'}}
        with mock.patch('card_agent_dashboard.generated_cards', return_value=generated):
            staging = with_generated_packets({'read_at': '2026-09-23T10:00:00+00:00', 'batches': [], 'packets': []})
            result = overlay(legacy(['Unscheduled'] * 4), staging)
        landed = {packet['delivered_at']: packet for packet in staging['packets']}
        self.assertEqual(sorted(len(packet['cards']) for packet in landed.values()), [1, 2])
        self.assertTrue(all(packet['kind'] == 'template' and packet['stage'] == 'delivered'
                            and packet['usage']['estimated_usd'] == 0.0 for packet in landed.values()))
        cards = {card['id']: card for card in result['cards']}
        self.assertEqual({cards[oracle]['phase'] for oracle in ORACLE[:3]}, {'Closed'})

    def test_a_staging_card_the_legacy_snapshot_does_not_list_is_kept(self):
        staging = {'read_at': '2026-09-23T10:00:00+00:00', 'batches': [], 'packets': [
            packet('p-done', 'released', [1], stage='delivered', admitted_at='2026-09-11T19:00:00+00:00',
                   delivered_at='2026-09-11T19:50:00+00:00')]}
        result = overlay(legacy([]), staging)
        cards = {card['id']: card for card in result['cards']}
        self.assertEqual((cards[ORACLE[0]]['phase'], cards[ORACLE[0]]['route']), ('Closed', 'staging'))
        self.assertEqual(result['daily'], [{'day': '2026-09-10', 'cards': 3}, {'day': '2026-09-11', 'cards': 1}])

    def test_a_corpus_packet_lists_every_set_and_files_each_card_under_its_own(self):
        """A corpus-wide packet gathers a feature's cards from several sets."""
        staging = {'read_at': '2026-09-23T10:00:00+00:00', 'batches': [], 'packets': [
            packet('corpus-cap-x', 'running', [1, 2], card_sets=['ICE', 'LEG'], set_code='ICE')]}
        result = overlay(legacy([]), staging)
        cards = {card['id']: card for card in result['cards']}
        self.assertEqual((cards[ORACLE[0]]['sets'], cards[ORACLE[1]]['sets']), (['ICE'], ['LEG']))
        record, = [job for job in result['jobs'] if job['id'] == 'corpus-cap-x']
        self.assertEqual((record['set_code'], record['sets']), ('ICE', ['ICE', 'LEG']))
        # A reader from before per-card sets names only the packet's set.
        older = overlay(legacy([]), {**staging, 'packets': [packet('p-old', 'running', [3])]})
        self.assertEqual({card['id']: card for card in older['cards']}[ORACLE[2]]['sets'], ['LEG'])

    def test_the_reader_records_each_cards_own_set(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / 'staging.sqlite'
            corpus = {**job('corpus-cap-x', [1, 2]), 'set_code': 'ICE'}
            for card, code in zip(corpus['cards'], ('ICE', 'LEG')):
                card['source'] = {'set': code}
            with closing(sqlite3.connect(database)) as db, db:
                db.executescript('''
                    CREATE TABLE staging_config(policy TEXT, repo TEXT, base TEXT, capacity INTEGER, paused INTEGER);
                    INSERT INTO staging_config VALUES('card-optimistic-staging-v1', '/repo', 'base', 16, 0);
                    CREATE TABLE packets(id TEXT,status TEXT,job TEXT,attempt TEXT);
                    CREATE TABLE batches(id TEXT,status TEXT,manifest TEXT);
                    CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT);
                ''')
                db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('corpus-cap-x', 'queued', json.dumps(corpus), None))
                db.execute('INSERT INTO packets VALUES(?,?,?,?)', ('p-old', 'queued', json.dumps(job('p-old', [3])), None))
            packets = {packet['id']: packet for packet in read(database)['packets']}
        self.assertEqual(packets['corpus-cap-x']['card_sets'], ['ICE', 'LEG'])
        self.assertEqual(packets['p-old']['card_sets'], ['LEG'])

    def test_local_packet_review_identity_overlays_pending_remote_state(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            attempt = root / 'packet-attempt'
            state = attempt / 'attempt' / 'jobs' / 'p-review'
            state.mkdir(parents=True)
            (attempt / 'prepared.json').write_text(json.dumps({'job_id': 'p-review'}))
            (state / 'state.json').write_text(json.dumps({
                'stage': 'editing', 'model': 'gpt-5.6-sol', 'reasoning_effort': 'high',
                'profile': 'opus-packet-review', 'host': 'pewter.local',
            }))
            staging = {'packets': [packet('p-review', 'reviewing', [1], model=None)]}
            result = with_local_packet_reviews(staging, [root])
        self.assertIsNone(staging['packets'][0]['model'])
        self.assertEqual(
            {key: result['packets'][0][key] for key in
             ('model', 'reasoning_effort', 'profile', 'host')},
            {'model': 'gpt-5.6-sol', 'reasoning_effort': 'high',
             'profile': 'opus-packet-review', 'host': 'pewter.local'},
        )

    def test_gateway_reviewer_model_overlays_instead_of_vanishing(self):
        """A gateway slug is a valid binding, so the overlay must render it.

        The overlay exists to show a reviewer that has not reached Ralph yet.
        A model pattern narrower than the binding validator dropped only the
        model key, leaving a reviewer with no identity, so the run looked
        absent exactly when an operator was watching for it.
        """
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            attempt = root / 'packet-attempt'
            state = attempt / 'attempt' / 'jobs' / 'p-review'
            state.mkdir(parents=True)
            (attempt / 'prepared.json').write_text(json.dumps({'job_id': 'p-review'}))
            (state / 'state.json').write_text(json.dumps({
                'stage': 'editing', 'model': '~deepseek/deepseek-flash-latest',
                'reasoning_effort': 'high', 'profile': 'opus-packet-review',
                'host': 'pewter.local',
            }))
            staging = {'packets': [packet('p-review', 'reviewing', [1], model=None)]}
            result = with_local_packet_reviews(staging, [root])
        self.assertEqual(
            {key: result['packets'][0][key] for key in
             ('model', 'reasoning_effort', 'profile', 'host')},
            {'model': '~deepseek/deepseek-flash-latest', 'reasoning_effort': 'high',
             'profile': 'opus-packet-review', 'host': 'pewter.local'},
        )

    def test_a_resumed_reviewer_still_shows_with_its_continuation_envelope(self):
        """A continuation makes prepared.json large; that must not hide the run.

        The overlay reads only `job_id` from that file, but it guarded it with
        the small state bound. A reviewer resuming a retained draft therefore
        disappeared from the dashboard at the exact moment it mattered, while an
        ordinary first attempt of the same packet rendered fine.
        """
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            attempt = root / 'packet-attempt'
            state = attempt / 'attempt' / 'jobs' / 'p-review'
            state.mkdir(parents=True)
            envelope = 'x' * (STATE_BYTES + 1)
            (attempt / 'prepared.json').write_text(
                json.dumps({'job_id': 'p-review', 'continuation': envelope}))
            (state / 'state.json').write_text(json.dumps({
                'stage': 'editing', 'model': '~deepseek/deepseek-flash-latest',
                'reasoning_effort': 'high', 'profile': 'opus-packet-review',
                'host': 'pewter.local',
            }))
            staging = {'packets': [packet('p-review', 'reviewing', [1], model=None)]}
            result = with_local_packet_reviews(staging, [root])
        self.assertEqual(result['packets'][0]['model'], '~deepseek/deepseek-flash-latest')
        self.assertEqual(result['packets'][0]['reasoning_effort'], 'high')

    def test_an_oversized_prepared_state_is_still_refused(self):
        """The bigger allowance stays a real bound rather than an open door."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            attempt = root / 'packet-attempt'
            state = attempt / 'attempt' / 'jobs' / 'p-review'
            state.mkdir(parents=True)
            (attempt / 'prepared.json').write_text(
                json.dumps({'job_id': 'p-review', 'continuation': 'x' * (PREPARED_BYTES + 1)}))
            (state / 'state.json').write_text(json.dumps({
                'stage': 'editing', 'model': '~deepseek/deepseek-flash-latest',
                'reasoning_effort': 'high', 'profile': 'opus-packet-review',
                'host': 'pewter.local',
            }))
            staging = {'packets': [packet('p-review', 'reviewing', [1], model=None)]}
            result = with_local_packet_reviews(staging, [root])
        self.assertIsNone(result['packets'][0]['model'])

    def test_a_request_never_waits_on_a_slow_source(self):
        path = Path(__file__).resolve().parents[1] / 'card-agent-dashboard.py'
        spec = importlib.util.spec_from_file_location('prefetch_dashboard_server', path)
        server = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(server)
        calls = []

        class Slow:
            def get(self):
                calls.append(1)
                if len(calls) > 1:
                    threading.Event().wait(0.5)   # a stale remote read
                return {'reads': len(calls)}

        import time
        source = server.Prefetched(Slow(), 0.05)
        self.assertEqual(source.get(), {'reads': 1})
        started = time.monotonic()
        for _ in range(5):
            self.assertIn('reads', source.get())
        self.assertLess(time.monotonic() - started, 0.2)

    def test_http_snapshot_preserves_staging_counts_with_local_astra(self):
        path = Path(__file__).resolve().parents[1] / 'card-agent-dashboard.py'
        spec = importlib.util.spec_from_file_location('staging_dashboard_server', path)
        server = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(server)
        data = legacy(['Closed', 'Unscheduled', 'Unscheduled', 'Unscheduled'])
        staging = {'packets': [packet('delivered', 'released', [2], stage='delivered'),
                               packet('waiting', 'candidate', [3])], 'batches': []}
        local = {'status': 'running', 'executions': [
            {'id': 'astra', 'kind': 'staging-integrator', 'model': 'gpt-6-astra'}]}
        cache = mock.Mock(get=mock.Mock(return_value={'data': data}))
        staged = mock.Mock(get=mock.Mock(return_value={'data': staging}))
        usage = {'estimated_usd': 2.5, 'sessions': 1, 'partial': False, 'models': [
            {'model': 'gpt-5.6-sol', 'estimated_usd': 2.5, 'input_tokens': 1000, 'output_tokens': 100}]}
        with (mock.patch.object(server, 'integrator_status', return_value=local),
              mock.patch.object(server.LocalIntegrationUsage, 'get', return_value=usage)):
            with ThreadingHTTPServer(('127.0.0.1', 0), server.handler(
                    cache, staging_cache=staged, integrator_state=Path('/local-state'))) as http:
                thread = threading.Thread(target=http.handle_request)
                thread.start()
                try:
                    with urlopen(f'http://127.0.0.1:{http.server_port}/api/snapshot', timeout=5) as response:
                        value = json.load(response)
                finally:
                    thread.join(timeout=5)
            self.assertEqual([card['phase'] for card in value['data']['cards']],
                         ['Closed', 'Closed', 'Review', 'Unscheduled'])
            self.assertEqual(value['integrator'], local)
            self.assertEqual(value['staging']['data'], with_local_usage(staging, usage))
            self.assertEqual(value['data']['cost']['estimated_usd'], 13.5)
            self.assertTrue(any(m['model'] == 'gpt-5.6-sol' and m['estimated_usd'] == 2.5
                                for m in value['data']['cost']['models']))

    def test_cards_take_their_staging_phase_and_spend(self):
        staging = {'read_at': '2026-09-11T20:00:00+00:00', 'batches': [],
            'packets': [packet('p-review', 'reviewing', [1], stage='reviewing',
                               model='claude-opus-5', started_at='2026-09-11T19:35:00+00:00'),
                        packet('p-run', 'running', [2], stage='editing', started_at='2026-09-11T19:40:00+00:00'),
                        packet('p-parked', 'parked', [3], parked_reason='needs a rule'),
                        packet('p-done', 'released', [4], stage='delivered', delivered_at='2026-09-11T19:50:00+00:00'),
                        packet('p-gone', 'released', [2], stage='superseded')],
            'integration_cost': {'estimated_usd': 3.0, 'sessions': 2}}
        result = overlay(legacy(['Unscheduled'] * 4), staging)
        cards = {card['id']: card for card in result['cards']}
        self.assertEqual([cards[o]['phase'] for o in ORACLE], ['Review', 'Editing', 'Blocked', 'Closed'])
        self.assertEqual({card['route'] for card in cards.values()}, {'staging'})
        self.assertEqual(cards[ORACLE[1]]['cost']['estimated_usd'], 1.0)  # its own attempt plus the superseded one
        self.assertEqual(result['daily'], [{'day': '2026-09-10', 'cards': 3}, {'day': '2026-09-11', 'cards': 1}])
        jobs = {job['id']: job for job in result['jobs']}
        self.assertEqual(jobs['p-parked']['failure_reason'], 'needs a rule')
        self.assertNotIn('p-gone', jobs)
        kinds = [(e['kind'], e['subject']) for e in result['executions']]
        self.assertIn(('staging-editor', 'Card 2'), kinds)
        self.assertEqual(kinds[0], ('staging-reviewer', 'Card 1'))
        reviewer = result['executions'][0]
        self.assertEqual((reviewer['model'], reviewer['worker']), ('claude-opus-5', 'ralph'))
        self.assertFalse(any(kind == 'integration' for kind, _ in kinds))
        self.assertEqual(result['cost']['estimated_usd'], 10.0 + 2.5 + 3.0)
        luna = next(m for m in result['cost']['models'] if m['model'] == 'gpt-5.6-luna')
        self.assertEqual((luna['estimated_usd'], luna['input_tokens']), (3.0, 405))
        opus = next(m for m in result['cost']['models'] if m['model'] == 'claude-opus-5')
        self.assertEqual((opus['estimated_usd'], opus['input_tokens']), (0.5, 100))
        self.assertEqual(next(m for m in result['cost']['models'] if m['model'] == 'Unrecorded model')['estimated_usd'], 3.0)

    def test_a_native_template_review_is_not_shown_as_a_model_reviewer(self):
        staging = {'read_at': '2026-09-11T20:00:00+00:00', 'batches': [], 'packets': [
            packet('p-template', 'reviewing', [1], stage='native-template-review',
                   started_at='2026-09-11T19:59:00+00:00'),
            packet('p-review', 'reviewing', [2], stage='reviewing', model='claude-opus-5',
                   started_at='2026-09-11T19:35:00+00:00')]}
        result = overlay(legacy(['Unscheduled'] * 4), staging)
        roles = {e['job']: (e['kind'], e['role'], e['model']) for e in result['executions'] if e.get('job')}
        self.assertEqual(roles['p-template'], ('staging-reviewer', 'Native template review (no model)', None))
        self.assertEqual(roles['p-review'], ('staging-reviewer', 'Packet reviewer-editor', 'claude-opus-5'))


    def test_a_foundation_review_repaired_with_a_model_shows_its_model(self):
        staging = {'read_at': '2026-09-23T13:40:00+00:00', 'batches': [], 'packets': [
            packet('p-native', 'reviewing', [1], editor_profile='sol-foundation-edit', model='gpt-6-sol',
                   started_at='2026-09-23T13:30:00+00:00'),
            packet('p-repair', 'reviewing', [2], editor_profile='sol-foundation-edit', model_repair=True,
                   stage='reviewing', model='gpt-6-sol', reasoning_effort='high',
                   started_at='2026-09-23T13:04:00+00:00')]}
        result = overlay(legacy(['Unscheduled'] * 4), staging)
        rows = {e['job']: e for e in result['executions'] if e.get('job')}
        self.assertTrue(rows['p-native']['no_model'])
        self.assertEqual((rows['p-repair']['no_model'], rows['p-repair']['role'], rows['p-repair']['model']),
                         (False, 'Packet reviewer-editor', 'gpt-6-sol'))

    def test_publication_names_the_rest_verified_and_never_takes_a_delivered_card(self):
        """Applied before the overlay this marked delivered cards Baseline, and the loop then skipped them:
        488 lost their delivered phase, their closure time and their day in the per-day count (2026-09-21)."""
        staging = {'batches': [], 'packets': [
            packet('p-done', 'released', [1], stage='delivered', delivered_at='2026-09-11T19:50:00+00:00'),
            packet('p-run', 'running', [2], stage='editing', started_at='2026-09-11T19:40:00+00:00')]}
        every = frozenset(ORACLE)   # publication has verified all four, including the two staging holds
        with mock.patch('card_agent_dashboard.published_oracles', return_value=every):
            result = overlay(legacy(['Unscheduled'] * 4), staging)
        cards = {card['id']: card for card in result['cards']}
        # Staging keeps what it delivered and what it is working on.
        self.assertEqual(cards[ORACLE[0]]['phase'], 'Closed')
        self.assertEqual(cards[ORACLE[0]]['closed_at'], '2026-09-11T19:50:00+00:00')
        self.assertEqual(cards[ORACLE[1]]['phase'], 'Editing')
        self.assertEqual(result['daily'], [{'day': '2026-09-10', 'cards': 3}, {'day': '2026-09-11', 'cards': 1}])
        # The cards staging never claimed read as verified rather than as unscheduled work.
        self.assertEqual([cards[o]['phase'] for o in ORACLE[2:]], ['Baseline', 'Baseline'])
        self.assertIsNone(cards[ORACLE[2]]['age_seconds'])
    def test_spend_is_named_by_the_model_that_incurred_it(self):
        """A candidate awaiting review names no current model; its spend is still its editor's."""
        waiting = packet('p-wait', 'candidate', [1])
        waiting.pop('model', None)
        waiting['usage'] = {'estimated_usd': 2.0, 'input_tokens': 30, 'output_tokens': 3}
        waiting['usage_models'] = [{'model': 'gpt-5.6-luna', 'estimated_usd': 0.5, 'input_tokens': 20, 'output_tokens': 2},
                                   {'model': 'claude-opus-5', 'estimated_usd': 1.5, 'input_tokens': 10, 'output_tokens': 1}]
        staging = {'read_at': '2026-09-11T20:00:00+00:00', 'batches': [], 'packets': [waiting],
                   'integration_cost': {'estimated_usd': 3.0, 'sessions': 2, 'models': [
                       {'model': 'claude-opus-5', 'estimated_usd': 2.0, 'input_tokens': 5, 'output_tokens': 1},
                       {'model': None, 'estimated_usd': 1.0, 'input_tokens': 0, 'output_tokens': 0}]}}
        models = {m['model']: m for m in overlay(legacy(['Unscheduled'] * 4), staging)['cost']['models']}
        self.assertEqual((models['claude-opus-5']['estimated_usd'], models['claude-opus-5']['input_tokens']), (3.5, 15))
        # Only the integration stream that named no model is unrecorded; the packet's spend is all named.
        self.assertEqual((models['Unrecorded model']['estimated_usd'], models['Unrecorded model']['input_tokens']),
                         (1.0, 0))

    def test_a_template_editor_is_priced_at_zero_under_no_model(self):
        """The no-model lane adds no unnamed model and leaves no attempt unknown."""
        template = packet('leg-class-1', 'candidate', [1], kind='template', no_model=True, usage_models=[],
                          usage={'estimated_usd': 0, 'input_tokens': 0, 'output_tokens': 0},
                          usage_coverage={'recorded_attempts': 0, 'missing_attempts': 0,
                                          'priced_attempts': 0, 'no_model_attempts': 1})
        template.pop('model')
        staging = {'read_at': '2026-09-11T20:00:00+00:00', 'batches': [], 'packets': [template]}
        result = overlay(legacy(['Unscheduled'] * 4), staging)
        self.assertEqual([m['model'] for m in result['cost']['models']], ['gpt-5.6-luna'])
        self.assertEqual(result['cost']['estimated_usd'], 10.0)
        card = next(card for card in result['cards'] if card['id'] == ORACLE[0])
        self.assertEqual(card['cost'], {'estimated_usd': 0, 'unknown_attempts': 0, 'partial_attempts': 0})
        job = next(job for job in result['jobs'] if job['id'] == 'leg-class-1')
        self.assertEqual(job['cost'], {'estimated_usd': 0, 'unknown_attempts': 0, 'partial_attempts': 0})

    def roles_fixture(self):
        def run(role, started, finished, usd=None, model=None, **extra):
            return {'role': role, 'started_at': f'2026-09-22T{started}:00+00:00',
                    'finished_at': f'2026-09-22T{finished}:00+00:00' if finished else None, 'failed': False,
                    'recorded': usd is not None, 'no_model': False,
                    **({'model': model} if model else {}), **extra,
                    'usage': {'estimated_usd': usd, 'input_tokens': 100, 'output_tokens': 10} if usd is not None else None,
                    'usage_models': [{'model': model, 'estimated_usd': usd, 'input_tokens': 100,
                                      'output_tokens': 10}] if usd is not None else []}
        foundation = packet('leg-cap-pioneer', 'reviewing', [1], editor_profile='sol-foundation-edit',
                            stage='native-foundation-review', no_model=True, started_at='2026-09-22T11:00:00+00:00',
                            executions=[
                                run('editor', '10:00', '10:40', 2.0, 'gpt-6-sol', profile='sol-foundation-edit',
                                    reasoning_effort='high', stage='candidate'),
                                run('review', '11:00', None, profile='sol-foundation-edit', stage='certifying',
                                    no_model=True)])
        foundation.pop('model')
        consumer = packet('leg-cap-consumer', 'reviewed', [2], editor_profile='luna-edit', attempts=3, executions=[
            run('editor', '09:00', '09:30', 0.1, 'gpt-6-luna', profile='luna-edit', reasoning_effort='max',
                failed=True),
            run('editor', '09:40', '10:00', 0.2, 'gpt-6-luna', profile='luna-edit', reasoning_effort='max'),
            run('review', '10:10', '10:50', 1.5, 'gpt-6-sol', profile='opus-packet-review', reasoning_effort='high')])
        lost = packet('leg-cap-lost', 'reviewed', [3], editor_profile='luna-edit', executions=[
            run('editor', '07:00', '07:01', prepared=False, failed=True),
            run('review', '08:00', '08:10', transport='cd' * 16)])
        return {'read_at': '2026-09-22T12:00:00+00:00', 'batches': [], 'packets': [foundation, consumer, lost],
                'integration_cost': {'estimated_usd': 11.1, 'sessions': 1, 'models': [
                    {'model': 'gpt-6-sol', 'estimated_usd': 11.1, 'input_tokens': 900, 'output_tokens': 9}]}}

    def test_each_attempt_is_named_by_its_role_and_the_model_it_ran(self):
        result = overlay(legacy(['Unscheduled'] * 4), self.roles_fixture())
        jobs = {job['id']: job for job in result['jobs']}
        executions = [attempt['execution'] for attempt in jobs['leg-cap-consumer']['attempts']]
        self.assertEqual([(e['profile'], e['model'], e['reasoning_effort']) for e in executions], [
            ('Luna editor', 'gpt-6-luna', 'max'), ('Luna editor', 'gpt-6-luna', 'max'),
            ('Packet reviewer', 'gpt-6-sol', 'high')])
        self.assertEqual(jobs['leg-cap-consumer']['attempts'][0]['duration_seconds'], 1800)
        foundation = [attempt['execution'] for attempt in jobs['leg-cap-pioneer']['attempts']]
        self.assertEqual([(e['profile'], e['model'], e['no_model']) for e in foundation], [
            ('Sol foundation editor', 'gpt-6-sol', False),
            ('Reviewed without a model (foundation editor)', None, True)])
        running = next(e for e in result['executions'] if e.get('job') == 'leg-cap-pioneer')
        self.assertEqual((running['role'], running['model'], running['effort']),
                         ('Reviewed without a model (foundation editor)', None, None))
        metrics = {(row['role'], row['model']): row for row in result['worker_metrics'] if row.get('route') == 'staging'}
        sol = metrics[('Sol foundation editor', 'gpt-6-sol')]
        self.assertEqual((sol['effort'], sol['attempts'], sol['total']), ('high', 1, 2400))
        luna = metrics[('Luna editor', 'gpt-6-luna')]
        self.assertEqual((luna['attempts'], luna['failed'], luna['effort']), (2, 1, 'max'))
        review = metrics[('Reviewed without a model (foundation editor)', 'No model')]
        self.assertEqual((review['active'], review['effort']), (1, None))
        self.assertEqual(metrics[('Packet reviewer', 'Unrecorded model')]['attempts'], 1)
        self.assertEqual(metrics[('Luna editor', 'No model (failed before launch)')]['failed'], 1)
        never = jobs['leg-cap-lost']['attempts'][0]['execution']
        self.assertEqual((never['profile'], never['no_model'], never['not_launched']), ('Luna editor', True, True))
        cost = {(row['role'], row['model']): row for row in result['cost']['roles']}
        self.assertEqual(cost[('Sol foundation editor', 'gpt-6-sol')]['estimated_usd'], 2.0)
        self.assertEqual(cost[('Packet reviewer', 'gpt-6-sol')]['estimated_usd'], 1.5)
        self.assertAlmostEqual(cost[('Luna editor', 'gpt-6-luna')]['estimated_usd'], 0.3)
        self.assertEqual(cost[('Reviewed without a model (foundation editor)', 'No model')]['estimated_usd'], 0)
        self.assertEqual(cost[('Packet reviewer', 'Unrecorded model')]['unrecorded_attempts'], 1)
        self.assertEqual(cost[('Integrator', 'gpt-6-sol')]['estimated_usd'], 11.1)

    def test_an_inherited_total_is_set_apart_and_unpriced_tokens_say_so(self):
        forked = packet('p-fork', 'released', [1], stage='delivered', usage_models=[
            {'model': None, 'inherited': True, 'estimated_usd': 0.0, 'input_tokens': 68336744, 'output_tokens': 258050},
            {'model': 'gpt-5.6-sol', 'estimated_usd': 15.15, 'input_tokens': 29473104, 'output_tokens': 85011}])
        unknown = packet('p-unknown', 'released', [2], stage='delivered', usage_models=[
            {'model': None, 'estimated_usd': 0.0, 'input_tokens': 500, 'output_tokens': 5}])
        cost = overlay(legacy(['Unscheduled'] * 4), {'batches': [], 'packets': [forked, unknown]})['cost']
        models = {model['model']: model for model in cost['models']}
        self.assertEqual(models['gpt-5.6-sol']['input_tokens'], 29473104)
        self.assertEqual(cost['inherited'], {'input_tokens': 68336744, 'output_tokens': 258050, 'attempts': 1})
        self.assertEqual((models['Unrecorded model']['input_tokens'], models['Unrecorded model']['unpriced']),
                         (500, True))
        self.assertFalse(models['gpt-5.6-sol']['unpriced'])

    def test_a_remote_review_takes_its_model_and_spend_from_its_local_state(self):
        staging = self.roles_fixture()
        lost = staging['packets'][2]
        lost['usage_coverage'] = {'recorded_attempts': 0, 'missing_attempts': 1, 'priced_attempts': 0,
                                  'no_model_attempts': 0}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            attempt = root / f"leg-cap-lost-{'cd' * 6}"
            (attempt / 'attempt/jobs/leg-cap-lost').mkdir(parents=True)
            (attempt / 'prepared.json').write_text(json.dumps({
                'job_id': 'leg-cap-lost', 'attempt': f"/home/x/packet-review-transports/{'cd' * 16}"}))
            (attempt / 'delivered.json').write_text('null')
            (attempt / 'attempt/jobs/leg-cap-lost/state.json').write_text(json.dumps({
                'stage': 'candidate', 'profile': 'opus-packet-review', 'model': 'gpt-5.6-sol',
                'reasoning_effort': 'high', 'usage': {'input_tokens': 40, 'output_tokens': 4, 'estimated_usd': 9.12}}))
            result = with_local_packet_reviews(staging, [root])
        filled = result['packets'][2]
        run = filled['executions'][1]
        self.assertEqual((run['model'], run['reasoning_effort'], run['recorded']), ('gpt-5.6-sol', 'high', True))
        self.assertEqual(filled['usage']['estimated_usd'], 0.5 + 9.12)
        self.assertEqual(filled['usage_coverage']['missing_attempts'], 0)
        self.assertIn({'model': 'gpt-5.6-sol', 'input_tokens': 40, 'output_tokens': 4, 'estimated_usd': 9.12},
                      filled['usage_models'])
        self.assertNotIn('model', staging['packets'][2]['executions'][1])  # the input is not mutated

    def test_closed_legacy_cards_and_missing_staging_stay_as_they_were(self):
        data = legacy(['Closed', 'Unscheduled', 'Unscheduled', 'Unscheduled'])
        self.assertIs(overlay(data, None), data)
        result = overlay(data, {'packets': [packet('p', 'running', [1])], 'batches': []})
        self.assertEqual(result['cards'][0]['phase'], 'Closed')
        self.assertEqual(data['cards'][1]['phase'], 'Unscheduled')  # the input is not mutated


if __name__ == '__main__':
    unittest.main()
