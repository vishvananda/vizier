import json
from pathlib import Path
import sqlite3
import tempfile
import unittest

import card_agent_dashboard as dashboard
import card_agent_dashboard_read as reader
import card_agent_dashboard_reassessment as decisions


class ReassessmentDashboardTests(unittest.TestCase):
    def setUp(self):
        self.events = []
        self.owner = {'stage': '/private/coordinator/do-not-export', 'attempt': 'token',
                      'host': 'ralph', 'executor': 'a' * 40}
        self.resource = {'token': 'reassessment-attempt', 'owner': self.owner}
        self.add('approved', {'budget': {'max_attempts': 2}, 'plan': {'cards': [{'name': 'Miracle Worker', 'oracle_id': 'oracle'}],
                    'source_scope': {'secret': 'DO-NOT-EXPORT'}}})
        self.add('reserved', self.resource, entity='fleet-resource', owner='reassessment-attempt')
        self.add('started', {'attempt': 'attempt', 'number': 1, 'reservation': self.resource,
                 'job': {'execution_profile': 'astra-supervise', 'evidence': 'DO-NOT-EXPORT'}})
        self.add('registered', {'attempt': 'attempt', 'runner': {'host': 'Mac', 'started': 'private process receipt'}})

    def add(self, kind, payload, entity='optimistic-reassessment', owner='pilot'):
        self.events.append({'id': len(self.events) + 1, 'entity_type': entity, 'entity_id': owner,
                            'event_type': kind, 'payload_json': json.dumps(payload), 'created_at': '2026-09-10T12:00:00+00:00'})

    def raw(self):
        events = []
        for row in self.events:
            value = {k: v for k, v in row.items() if k != 'payload_json'}
            value['decision_fact'] = reader.decision_fact(row['entity_type'], row['event_type'], json.loads(row['payload_json']))
            events.append(value)
        return events

    def summary(self):
        return decisions.summarize(self.raw(), '2026-09-10T12:01:00+00:00')['attempts']

    def finish(self, status='park'):
        self.add('finished', {'attempt': 'attempt', 'status': status,
            'usage': {'status': 'recorded', 'estimated_usd': 0.08, 'input_tokens': 100, 'output_tokens': 20,
                      'private_source': 'DO-NOT-EXPORT'},
            'payload': {'receipt': {'wall_seconds': 45, 'execution': {'model': 'gpt-6-astra', 'reasoning_effort': 'low'},
                                   'result': {'summary': 'DO-NOT-EXPORT'}}, 'failure': None},
            'proof': {'stopped': True, 'raw_private_data': 'DO-NOT-EXPORT'}})

    def test_registered_is_pending_not_live_editing_and_usage_unknown(self):
        row = self.summary()[0]
        self.assertEqual(row['status'], 'registered-completion-pending')
        self.assertEqual(row['elapsed_seconds'], 60)
        self.assertEqual(row['model'], 'gpt-6-astra')
        self.assertEqual(row['model_basis'], 'prepared profile')
        self.assertEqual(row['cleanup'], 'reserved')
        self.assertIsNone(row['usage']['estimated_usd'])
        self.assertFalse(row['implementation_credit'])

    def test_terminal_park_and_exact_resource_release(self):
        self.finish()
        self.add('released', self.resource, entity='fleet-resource', owner='reassessment-attempt')
        self.add('resource-released', {'attempt': 'attempt', 'release': self.resource})
        row = self.summary()[0]
        self.assertEqual(row['status'], 'park')
        self.assertEqual(row['cleanup'], 'released')
        self.assertEqual(row['wall_seconds'], 45)
        self.assertEqual(row['usage']['estimated_usd'], 0.08)
        self.assertEqual(row['model_basis'], 'receipt')

    def test_terminal_failure_or_stopped_flag_does_not_imply_release(self):
        self.finish('transport-failed')
        row = self.summary()[0]
        self.assertEqual(row['status'], 'transport-failed')
        self.assertEqual(row['cleanup'], 'retained after terminal decision')

    def test_wrong_owner_and_missing_stage_release_do_not_claim_closed(self):
        self.finish()
        self.add('released', {**self.resource, 'owner': {'different': 'owner'}}, entity='fleet-resource', owner='reassessment-attempt')
        self.assertEqual(self.summary()[0]['cleanup'], 'retained after terminal decision')
        self.add('released', self.resource, entity='fleet-resource', owner='reassessment-attempt')
        self.assertEqual(self.summary()[0]['cleanup'], 'fleet released; stage release receipt missing')

    def test_prior_attempt_spend_stays_separate_from_current_unknown(self):
        self.finish('transport-failed')
        self.add('started', {'attempt': 'attempt-2', 'number': 2, 'reservation': {'token': 'next', 'owner': self.owner},
                           'job': {'execution_profile': 'astra-supervise'}})
        rows = self.summary()
        self.assertEqual(len(rows), 2)
        self.assertEqual(rows[0]['usage']['estimated_usd'], 0.08)
        self.assertIsNone(rows[1]['usage']['estimated_usd'])
        self.assertEqual(rows[1]['status'], 'prepared-awaiting-registration')

    def test_reader_ssh_export_sanitizes_and_summary_does_not_count_cards(self):
        self.finish()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'queue.sqlite'
            with sqlite3.connect(path) as db:
                db.execute('CREATE TABLE jobs(id TEXT)')
                db.execute('CREATE TABLE events(id INTEGER,entity_type TEXT,entity_id TEXT,event_type TEXT,payload_json TEXT,created_at TEXT)')
                db.executemany('INSERT INTO events VALUES(:id,:entity_type,:entity_id,:event_type,:payload_json,:created_at)', self.events)
            raw = reader.read(path)
            self.assertNotIn('DO-NOT-EXPORT', json.dumps(raw))
            self.assertNotIn('/private', json.dumps(raw))
            value = dashboard.summarize(raw)
            self.assertEqual(value['cards'], [])
            self.assertEqual(value['reassessments']['attempts'][0]['status'], 'park')

    def test_missing_events_and_bad_numeric_fields_are_explicit(self):
        self.assertEqual(decisions.summarize(None, 'now')['coverage'], 'events unavailable')
        fact = reader.decision_fact('optimistic-reassessment', 'finished',
            {'attempt': 'attempt', 'usage': {'estimated_usd': {'secret': 'DO-NOT-EXPORT'}},
             'payload': {'receipt': {'wall_seconds': float('nan')}}})
        self.assertIsNone(fact['wall_seconds'])
        self.assertIsNone(fact['usage']['estimated_usd'])
        self.assertNotIn('DO-NOT-EXPORT', json.dumps(fact))


if __name__ == '__main__':
    unittest.main()
