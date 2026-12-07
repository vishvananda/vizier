"""The baseline publisher preserves the active card batch across main movement."""

import base64
from contextlib import closing
import copy
import json
from pathlib import Path
import sqlite3
import unittest
from unittest.mock import patch

import card_agent_integrator_baseline as baseline
import card_agent_integrator_baseline_publish as transport
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_integrator as integrator
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
from card_agent_profiles import lane_receipt
from card_agent_integrator_lease import REQUEST_FIELDS
import test_card_agent_integrator_baseline as baseline_fixtures
import test_card_agent_optimistic_integrator as fixtures
from test_card_agent_characterization import example_baseline, example_probe


class BaselinePublicationTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.b = baseline_fixtures.TargetBaselineTests()
        self.b.directory, self.b.root = self.f.root, self.f.repo
        self.b.original = example_baseline()
        self.b.write(baseline.characterization.BASELINE, json.dumps(self.b.original))
        for name in (baseline.characterization.CHARACTERIZATION,
                     *baseline.characterization.baseline_case_paths(self.b.original)):
            self.b.write(name, 'retained proof instrumentation or assertion\n')
        self.b.target = self.f.case.base = self.b.commit('Stale main baseline')
        staging.advance_base(self.f.db, self.f.base)
        self.f.git('push', '-q', 'origin', self.f.base + ':refs/heads/main')
        self.b.probe = example_probe(self.b.original, changed=True)
        self.b.calls = []
        self.proof = self.b.prepare()
        self.gate = self.b.full_gate()
        job = baseline.review_job(self.f.repo, self.proof, self.gate)
        self.review = {'policy': review.POLICY, 'job_digest': review.digest(job),
            'commit': self.proof['commit'], 'tree': self.proof['tree'],
            'execution': lane_receipt('astra-review'),
            'result': {'decision': 'approve', 'summary': 'Baseline-only fixture repair.', 'findings': [],
                       'evidence': [item['label'] for item in job['evidence']]}}
        jobs = [self.f.job(), self.f.job('beta', 2)]
        for number, packet in enumerate(jobs):
            staging.admit(self.f.db, packet)
            self.f.candidate(packet, f'candidate {number}\n')
        integrator.tick(self.f.config)
        self.request = integrator.next_request(self.f.config)
        self.value = {'contract': transport.CONTRACT,
            'request': {key: self.request[key] for key in REQUEST_FIELDS},
            'artifacts': {name: base64.b64encode(data).decode() for name, data in zip(transport.FILES,
                ((self.f.root / 'repair/prepared.json').read_bytes(), self.gate.read_bytes(),
                 json.dumps(self.review).encode()), strict=True)}}
        self.legacy = Path(self.f.config['legacy_database'])
        with closing(store.connect(self.legacy)) as db, db:
            store.create_schema(db)
            for packet in jobs:
                card = packet['cards'][0]
                db.execute('INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) '
                           "VALUES(?,?,'unsupported','old','old')", (card['oracle_id'], card['name']))
        fence = cutover.reserve(self.f.config['legacy_database'], jobs, 'optimistic-canary-baseline-test')
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'legacy-canary-fence', fence)

    def publish(self, value=None):
        return transport.accept(self.f.config, value or self.value)

    def unchanged_card_state(self):
        with closing(staging.connect(self.f.db)) as db:
            return {table: [tuple(r) for r in db.execute('SELECT * FROM ' + table)]
                    for table in ('packets', 'batches', 'reservations')}

    def artifact(self, value, name, content):
        value['artifacts'][name] = base64.b64encode(json.dumps(content).encode()).decode()

    def test_reviewed_child_publishes_without_accepting_or_releasing_the_card_batch(self):
        before = self.unchanged_card_state()
        with closing(store.connect(self.legacy)) as db:
            reservations = [tuple(r) for r in db.execute('SELECT * FROM owner_reservations')]
        receipt = self.publish()
        self.assertEqual(receipt['outcome'], 'published')
        self.assertFalse(receipt['binding']['proof']['reviewed_baseline']['card_acceptance'])
        self.assertEqual(publisher.remote_head(self.f.repo), self.proof['commit'])
        self.assertEqual(self.unchanged_card_state(), before)
        self.assertEqual(integrator.next_request(self.f.config)['round'], self.request['round'])
        for kind in (integrator.REJECTED, integrator.SUBMITTED, 'publication-completed'):
            self.assertEqual(self.f.events(kind), [])
        self.assertEqual(len(self.f.events('target-baseline-publication-completed')), 1)
        with closing(store.connect(self.legacy)) as db:
            self.assertEqual([tuple(r) for r in db.execute('SELECT * FROM owner_reservations')], reservations)
            self.assertEqual(db.execute('SELECT COUNT(*) FROM claims').fetchone()[0], 0)

    def test_invalid_request_gate_proposal_and_review_never_reach_main(self):
        bad_gate = json.loads(self.gate.read_text())
        bad_gate['stages'].pop()
        cases = [('gate.json', bad_gate), ('review.json', {**self.review, 'commit': self.f.base}),
                 ('prepared.json', {**self.proof, 'tree': '0' * 40})]
        with patch.object(publisher, 'push') as push:
            for name, content in cases:
                value = copy.deepcopy(self.value)
                self.artifact(value, name, content)
                with self.subTest(name=name), self.assertRaises(ValueError):
                    self.publish(value)
            value = copy.deepcopy(self.value)
            value['request']['round'] += 1
            with self.assertRaisesRegex(ValueError, 'frozen integration request'):
                self.publish(value)
        push.assert_not_called()
        self.assertEqual(publisher.remote_head(self.f.repo), self.f.base)

    def test_lost_acknowledgement_recovers_once_then_replays_after_card_retarget(self):
        push = publisher.push
        def crash(*args):
            push(*args)
            raise RuntimeError('lost transport acknowledgement')
        with patch.object(publisher, 'push', side_effect=crash), self.assertRaisesRegex(RuntimeError, 'acknowledgement'):
            self.publish()
        with patch.object(publisher, 'push') as second:
            receipt = self.publish()
        second.assert_not_called()
        self.assertEqual(receipt['outcome'], 'recovered')
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='target-superseded' WHERE id=?", (self.request['batch'],))
        before = self.unchanged_card_state()
        with patch.object(publisher, 'push') as third:
            self.assertEqual(self.publish(), receipt)
        third.assert_not_called()
        self.assertEqual(self.unchanged_card_state(), before)

    def test_new_main_commit_is_preserved_and_keeps_the_unsubmitted_card_request(self):
        moved = self.f.advance_main('bot improvement\n')
        before = self.unchanged_card_state()
        with self.assertRaisesRegex(ValueError, 'moved unexpectedly'):
            self.publish()
        self.assertEqual(publisher.remote_head(self.f.repo), moved)
        self.assertEqual(self.unchanged_card_state(), before)
        self.assertEqual(self.f.events(integrator.REJECTED), [])
        self.assertEqual(self.f.events(integrator.SUBMITTED), [])

    def test_legacy_publication_authority_and_writer_lock_still_guard_the_child(self):
        with patch.object(transport.publication.turns, 'require_owner', side_effect=ValueError('retained turn')):
            with self.assertRaisesRegex(ValueError, 'retained turn'):
                self.publish()
        with publisher.locked(self.f.root / 'ledger', self.f.repo):
            with self.assertRaisesRegex(ValueError, 'publication lock'):
                self.publish()
        push = publisher.push
        def checked(*args):
            with closing(sqlite3.connect(self.f.config['legacy_database'], timeout=0)) as db:
                with self.assertRaisesRegex(sqlite3.OperationalError, 'locked'):
                    db.execute('BEGIN IMMEDIATE')
            return push(*args)
        with patch.object(publisher, 'push', side_effect=checked):
            self.assertEqual(self.publish()['outcome'], 'published')

    def test_closed_card_request_cannot_start_a_new_baseline_publication(self):
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='target-superseded' WHERE id=?", (self.request['batch'],))
        with self.assertRaisesRegex(ValueError, 'active integration request'):
            self.publish()
        self.assertEqual(publisher.remote_head(self.f.repo), self.f.base)


class BaselineTransportPacketTests(unittest.TestCase):
    def test_packet_is_bounded_and_cannot_choose_arbitrary_artifact_paths(self):
        value = {'contract': transport.CONTRACT, 'request': {key: 'a' for key in REQUEST_FIELDS},
                 'artifacts': {name: 'e30=' for name in transport.FILES}}
        value['request']['round'] = 1
        self.assertEqual(transport.decode(value), {name: b'{}' for name in transport.FILES})
        for change in ({'artifacts': {'../gate.json': 'e30='}},
                       {'artifacts': {**value['artifacts'], 'gate.json': 'not-base64'}},
                       {'request': {**value['request'], 'round': True}}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                transport.decode({**value, **change})
        with patch.object(transport, 'FILE_LIMIT', 1), self.assertRaisesRegex(ValueError, 'bounded JSON'):
            transport.decode(value)


if __name__ == '__main__':
    unittest.main()
