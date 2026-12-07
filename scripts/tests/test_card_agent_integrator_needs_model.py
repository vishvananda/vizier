"""A cases-only lane batch whose no-model path falls back is dissolved, and its packets join the next model batch."""

from contextlib import closing
import json
import time
import unittest
from unittest.mock import patch

import card_agent_dashboard_optimistic as dashboard
import card_agent_integrator_cases_only as cases_only
import card_agent_integrator_lanes as lanes
import card_agent_integrator_needs_model as needs_model
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_release as release
import card_agent_optimistic_retarget as retarget
from test_card_agent_integrator_cases_only import row
from test_card_agent_integrator_lanes import LaneFixture

# beta rewrites another card's rows of the set's evidence, so the no-model merge cannot carry them.
REFUSAL = 'unassigned Oracle identity'


class NeedsModelTests(LaneFixture):
    def fall_back(self):
        """Freeze alpha and beta in the cases-only lane, whose no-model merge then falls back."""
        jobs = [self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2, row(7, 'b'))]
        return sorted(job['job_id'] for job in jobs), self.tick('cases-only')

    def packets(self):
        with closing(staging.connect(self.f.db)) as db:
            return {value['id']: (value['status'], json.loads(value['candidate'])['commit'])
                    for value in db.execute('SELECT id,status,candidate FROM packets')}

    def standing(self):
        with closing(staging.connect(self.f.db)) as db:
            return sorted(needs_model.standing(db))

    def test_a_fallen_back_merge_dissolves_the_batch_and_the_packet_that_failed_joins_the_model_batch(self):
        ids, result = self.fall_back()
        alpha, beta = ids
        batch = result['batch']
        held = {packet['job']['job_id']: packet['candidate']['commit']
                for packet in json.loads(self.row(batch)['manifest'])['packets']}
        self.assertEqual((result['status'], result['cause'], result['stage'], result['lane'], result['round']),
                         ('dissolved', needs_model.CAUSE, 'merge', 'cases-only', None), result)
        self.assertEqual((sorted(result['frozen']), result['kept'], result['withdrawn_round']), (ids, ids, None))
        # Only beta's rows could not be carried, so only beta is marked.
        self.assertEqual(result['marked'], [beta])
        # The ordinary dissolution, decided by the integrator, keeping every member.
        self.assertEqual(self.row(batch)['status'], release.DISSOLVED_BATCH)
        dissolution = json.loads(self.row(batch)['manifest'])['dissolution']
        self.assertEqual({key: dissolution[key] for key in ('contract', 'cause', 'lane', 'released', 'kept',
                                                             'approved_by', 'fallback')},
                         {'contract': release.DISSOLUTION_CONTRACT, 'cause': 'needs-model', 'lane': 'cases-only',
                          'released': [], 'kept': ids, 'approved_by': 'staging-integrator',
                          'fallback': {'round': None, 'stage': 'merge'}})
        self.assertIn(REFUSAL, dissolution['reason'])
        self.assertEqual([value['previous_status'] for value in self.events(release.BATCH_EVENT, batch)], ['conflict'])
        # Every member is reviewed again with its candidate; the one that failed is marked with the batch and the
        # fallback, which names it.
        self.assertEqual(self.packets(), {packet: ('reviewed', commit) for packet, commit in held.items()})
        self.assertEqual([(value['stage'], value['round'], value['jobs'])
                          for value in self.events(cases_only.FALLBACK, batch)], [('merge', None, [beta])])
        marks = self.f.events(needs_model.EVENT)
        self.assertEqual([value['job_id'] for value in marks], [beta])
        for value in marks:
            self.assertEqual((value['batch'], value['stage'], value['round'], value['candidate']),
                             (batch, 'merge', None, held[value['job_id']]))
            self.assertIn(REFUSAL, value['reason'])
        self.assertEqual(self.standing(), [beta])
        # No model round was asked for in the cases-only lane, and the lane is free.
        self.assertEqual(self.events(integrator.REQUESTED, batch), [])
        self.assertIsNone(self.lane_rows()['cases-only'])
        self.assertIsNone(integrator.status(self.config)['lanes']['cases-only']['active'])
        task = integrator.next_request(self.config)
        self.assertEqual(task['kind'], 'idle')
        self.assertIn(batch, task['retired'])
        # The cases-only lane never composes beta again; alpha waits there for a second cases-only packet and the
        # next model batch takes beta.
        idle = self.tick('cases-only')
        self.assertEqual((idle['status'], idle['cases_only_ready'], idle['model_ready']), ('idle', 1, 1), idle)
        result = self.tick('model')
        model_batch = result['batch']
        self.assertEqual((result['kind'], result['frozen']), ('model', [beta]), result)
        composed = self.events(integrator.COMPOSED)[-1]
        self.assertEqual((composed['batch'], composed['lane'], composed['needs_model']), (model_batch, 'model', [beta]))
        # A model-lane batch falls back to a model round as before.
        self.assertEqual((result['status'], result['cause']), ('requested', 'merge'), result)
        self.assertEqual(self.events(cases_only.FALLBACK, model_batch)[-1]['stage'], 'merge')
        task = integrator.next_request(self.config)
        self.assertEqual((task['kind'], task['lane'], task['batch']), ('integrate', 'model', model_batch))
        self.assertEqual(len(self.f.events(needs_model.EVENT)), 1)
        # alpha merged cleanly, so with another cases-only packet it integrates without the model.
        gamma = self.f.admit_cases('gamma', 3)['job_id']
        result = self.tick('cases-only')
        self.assertEqual((result['status'], result['kind'], sorted(result['frozen'])),
                         ('sealed', 'cases-only', [alpha, gamma]), result)

    def test_a_merge_clash_marks_only_the_packets_left_clashing(self):
        # beta and gamma write the same case pair; whichever merges second clashes, and alpha merges cleanly.
        alpha = self.f.admit_cases('alpha', 1)['job_id']
        beta = self.f.admit_cases('beta', 2)
        gamma = self.f.cases_job('gamma', 3)
        case = beta['cards'][0]['case_path']
        gamma['path_grant']['exact'].append(case)
        staging.admit(self.f.db, gamma)
        self.f.reviewed(gamma, {gamma['cards'][0]['case_path']: 'case gamma\n', case: 'case gamma\n'})
        beta, gamma = beta['job_id'], gamma['job_id']
        result = self.tick('cases-only')
        self.assertEqual((result['status'], result['stage'], result['kept']),
                         ('dissolved', 'merge', sorted([alpha, beta, gamma])), result)
        self.assertEqual(len(result['marked']), 1, result)
        self.assertIn(result['marked'][0], (beta, gamma))
        self.assertEqual(self.standing(), result['marked'])

    def test_a_failure_that_names_no_packet_marks_the_whole_batch_and_refreezes_it(self):
        ids = sorted(job['job_id'] for job in (self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2)))
        failed = {'status': 'failed', 'failures': [{'check': 'workspace-tests', 'message': 'cards::quicksand_taps'}],
                  'failed_tests': 1, 'canceled_tests': 0, 'logs': []}
        with patch.object(preflight, 'narrow', return_value=failed):
            batch = self.tick('cases-only')['batch']
        self.assertEqual(self.standing(), ids)
        result = self.tick('model')
        self.assertEqual((result['kind'], sorted(result['frozen'])), ('model', ids), result)
        # The same packets on the same target: the new batch names the dissolved one, so its identity is its own.
        self.assertEqual(json.loads(self.row(result['batch'])['manifest'])['refreezes'], batch)

    def test_the_dissolved_batch_is_closed_on_the_dashboard(self):
        ids, result = self.fall_back()
        view = dashboard.read(self.f.db)
        shown = {value['id']: value for value in view['batches']}
        self.assertEqual((shown[result['batch']]['status'], shown[result['batch']]['packets']), ('dissolved', []))
        self.assertEqual(shown[result['batch']]['lane'], 'cases-only')
        packets = {value['id']: value for value in view['packets']}
        self.assertEqual({packet: (packets[packet]['status'], packets[packet]['batch']) for packet in ids},
                         {packet: ('reviewed', None) for packet in ids})

    def test_a_new_cases_only_packet_composes_in_the_cases_only_lane_right_after(self):
        (alpha, beta), _ = self.fall_back()
        fresh = sorted(job['job_id'] for job in (self.f.admit_cases('gamma', 3), self.f.admit_cases('delta', 4)))
        result = self.tick('cases-only')
        self.assertEqual((result['status'], result['kind'], sorted(result['frozen'])),
                         ('sealed', 'cases-only', sorted([alpha, *fresh])), result)
        composed = self.events(integrator.COMPOSED)[-1]
        self.assertEqual((composed['lane'], composed['cases_only_ready'], composed['needs_model']),
                         ('cases-only', 3, [beta]))
        self.assertEqual(self.lane_rows()['cases-only']['id'], result['batch'])

    def ready(self):
        """The reviewed packets as `start` classifies them for a lane."""
        with closing(staging.connect(self.f.db)) as db:
            ready = integrator.candidates(db)
            for value in ready:
                value['cases_only'] = cases_only.is_cases_only(self.config['repo'], value['candidate'])
            return needs_model.classify(db, ready)

    def test_a_mark_older_than_a_fresh_review_or_for_another_candidate_is_ignored(self):
        (alpha, beta), _ = self.fall_back()
        gamma = self.f.admit_cases('gamma', 3)['job_id']
        # A newer review of alpha, as the review records it, clears its mark; beta's still stands.
        with closing(staging.connect(self.f.db)) as db, db:
            review = db.execute("SELECT payload FROM history WHERE kind='packet-reviewed' "
                                "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (alpha,)).fetchone()
            staging.record(db, 'packet-reviewed', json.loads(review[0]))
        self.assertEqual(self.standing(), [beta])
        now = time.time()
        composed = lanes.compose(self.ready(), self.config, now, {}, lanes.CASES_ONLY)
        self.assertEqual((composed['kind'], [value['id'] for value in composed['packets']], composed['needs_model']),
                         ('cases-only', [alpha, gamma], [beta]))
        composed = lanes.compose(self.ready(), self.config, now, {}, lanes.MODEL)
        self.assertEqual((composed['kind'], [value['id'] for value in composed['packets']]), ('model', [beta]))
        # A mark names the candidate it was made on.
        with closing(staging.connect(self.f.db)) as db, db:
            candidate = json.loads(db.execute('SELECT candidate FROM packets WHERE id=?', (beta,)).fetchone()[0])
            db.execute('UPDATE packets SET candidate=? WHERE id=?',
                       (json.dumps({**candidate, 'commit': '0' * 40}), beta))
        self.assertEqual(self.standing(), [])

    def test_a_failed_check_closes_the_coordinators_round_and_dissolves(self):
        ids = sorted(job['job_id'] for job in (self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2)))
        failed = {'status': 'failed', 'failures': [{'check': 'workspace-tests', 'message': 'cards::quicksand_taps'}],
                  'failed_tests': 1, 'canceled_tests': 0, 'logs': []}
        with patch.object(preflight, 'narrow', return_value=failed):
            result = self.tick('cases-only')
        batch = result['batch']
        self.assertEqual((result['status'], result['stage'], result['round'], result['kept']),
                         ('dissolved', 'narrow', 1, ids), result)
        opened = self.events(integrator.REQUESTED, batch)
        self.assertEqual([(value['round'], value.get('executor')) for value in opened], [(1, 'coordinator')])
        closed = self.events(integrator.SUBMITTED, batch)
        self.assertEqual([(value['round'], value['failed'], value['commit']) for value in closed],
                         [(1, 'narrow', None)])
        self.assertEqual(self.events(integrator.WITHDRAWN, batch), [])
        self.assertIn('quicksand_taps', self.events(needs_model.EVENT)[0]['reason'])
        record = json.loads((cases_only.directory(self.config, batch, 1) / 'turn-resource.json').read_text())
        self.assertEqual(record['phase'], 'released')
        self.assertEqual(self.standing(), ids)

    def refuse_the_seal(self):
        """The coordinator's report passes its checks and `accept` refuses it: accept asks the model for round 2."""
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2)
        return patch.object(staging, 'seal', side_effect=ValueError('the proposal check refused the report'))

    def test_a_refused_report_withdraws_the_model_request_accept_opened(self):
        with self.refuse_the_seal():
            result = self.tick('cases-only')
        batch = result['batch']
        self.assertEqual((result['status'], result['stage'], result['round'], result['withdrawn_round']),
                         ('dissolved', 'accept', 1, 2), result)
        self.assertEqual([value['round'] for value in self.events(integrator.REJECTED, batch)], [1])
        withdrawn = self.events(integrator.WITHDRAWN, batch)
        self.assertEqual([(value['round'], value['cause'], value['dissolution']) for value in withdrawn],
                         [(2, 'submission', needs_model.CAUSE)])
        with closing(staging.connect(self.f.db)) as db:
            self.assertIsNone(integrator.open_request(db, batch))
        self.assertEqual(integrator.next_request(self.config)['kind'], 'idle')
        self.assertEqual(len(self.standing()), 2)

    def test_a_request_a_worker_claimed_runs_to_its_submission(self):
        with self.refuse_the_seal(), patch.object(retarget, 'claimed', return_value=True):
            result = self.tick('cases-only')
        batch = result['batch']
        self.assertEqual((result['status'], result['next']['status'], result['next']['round']),
                         ('rejected', 'requested', 2), result)
        self.assertEqual(self.lane_rows()['cases-only']['id'], batch)
        self.assertEqual([value['stage'] for value in self.events(cases_only.FALLBACK, batch)], ['accept'])
        self.assertEqual(self.events(release.BATCH_EVENT) + self.f.events(needs_model.EVENT), [])
        task = integrator.next_request(self.config)
        self.assertEqual((task['kind'], task['lane'], task['round']), ('integrate', 'cases-only', 2))


class SerialNeedsModelTests(LaneFixture):
    """Without `parallel_lanes` a fallback asks the model and the composer reads no mark."""

    def test_the_serial_path_still_asks_the_model_and_ignores_marks(self):
        serial = {**self.config, 'parallel_lanes': False}
        self.f.admit_cases('alpha', 1)
        self.f.admit_cases('beta', 2, row(7, 'b'))
        result = integrator.tick(serial)
        self.assertEqual((result['status'], result['round'], result['cause'], result['kind']),
                         ('requested', 1, 'merge', 'cases-only'), result)
        self.assertIn(REFUSAL, result['feedback'])
        self.assertEqual(self.f.events(release.BATCH_EVENT) + self.f.events(needs_model.EVENT), [])
        self.assertIsNone(needs_model.dissolve(serial, result['batch'], {'round': None, 'stage': 'merge'}))
        self.assertEqual(integrator.next_request(serial)['kind'], 'integrate')

    def test_marks_left_by_the_lanes_do_not_change_serial_composition(self):
        jobs = (self.f.admit_cases('alpha', 1), self.f.admit_cases('beta', 2, row(7, 'b')))
        ids = sorted(job['job_id'] for job in jobs)
        self.assertEqual(self.tick('cases-only')['status'], 'dissolved')
        result = integrator.tick({**self.config, 'parallel_lanes': False})
        self.assertEqual((result['kind'], sorted(result['frozen']), result['status']), ('cases-only', ids, 'requested'),
                         result)
        self.assertNotIn('needs_model', self.events(integrator.COMPOSED)[-1])


if __name__ == '__main__':
    unittest.main()
