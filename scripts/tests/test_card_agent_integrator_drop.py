"""An integrator drops the packets it cannot integrate; the coordinator publishes the rest and parks those.

Since 2026-10-21 a model batch holds everything reviewed when it starts, and one packet that needs a design
decision or foundation work no longer blocks it (card_agent_integrator_drop).
"""

from contextlib import closing
import json
from pathlib import Path
import unittest

import card_agent_integrator_drop as drop
import card_agent_integrator_lanes as lanes
import card_agent_integrator_session as sessions
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_integrator_worker as worker
import card_agent_optimistic_publication as publication
import card_agent_optimistic_release as release
import card_agent_optimistic_retarget as retarget
import card_agent_store as store
from test_card_agent_optimistic_handoff import ValidatedHandoff
from test_card_agent_optimistic_integrator import Fixture

REASON = 'needs the hybrid-mana foundation, which no packet in this batch builds'


class DropTests(ValidatedHandoff, unittest.TestCase):
    def setUp(self):
        self.f = Fixture()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config, self.repo, self.db, self.base = self.f.config, self.f.repo, self.f.db, self.f.base
        self.jobs = [self.f.job(), self.f.job('beta', 2), self.f.job('gamma', 3)]
        for job, text in zip(self.jobs, ('helper_a\n', 'helper_b\n', 'helper_c\n')):
            staging.admit(self.db, job)
            self.f.candidate(job, text)
        self.alpha, self.beta, self.gamma = (job['job_id'] for job in self.jobs)
        self.legacy = Path(self.config['legacy_database'])
        with closing(store.connect(self.legacy)) as db, db:
            store.create_schema(db)
            for job in self.jobs:
                card = job['cards'][0]
                db.execute('INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) '
                           "VALUES(?,?,'unsupported','old','old')", (card['oracle_id'], card['name']))
        fence = cutover.reserve(self.legacy, self.jobs, 'optimistic-canary-drop-test')
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'legacy-canary-fence', fence)
        self.assertEqual(integrator.tick(self.config)['status'], 'requested')
        self.request = integrator.next_request(self.config)
        self.original = self.request['batch']

    def submit_drop(self, entries, commit=None):
        if commit is None:
            commit, _ = self.f.resolve(self.request)
        return integrator.submit(self.config, self.original, self.request['round'], commit, {'dropped': entries})

    def row(self, table, identity):
        with closing(staging.connect(self.db)) as db:
            return dict(db.execute(f'SELECT * FROM {table} WHERE id=?', (identity,)).fetchone())

    def dropped(self):
        result = self.submit_drop([{'job_id': self.gamma, 'reason': REASON}])
        self.assertEqual(result['status'], 'dropped')
        return result

    def test_a_dropped_packet_is_parked_and_the_rest_publish_and_settle(self):
        result = self.dropped()
        successor = result['successor']
        self.assertEqual((result['dropped'], result['kept']), ([self.gamma], [self.alpha, self.beta]))
        self.assertEqual(self.row('batches', self.original)['status'], drop.SUPERSEDED)
        parked = self.row('packets', self.gamma)
        self.assertEqual((parked['status'], parked['candidate']), ('parked', None))
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT packet FROM reservations WHERE packet=?', (self.gamma,)).fetchone()[0],
                             self.gamma)   # its cards stay held, so the planner does not plan them again
            self.assertTrue(drop.awaiting_operator(db, self.gamma))
        record, = self.f.events(drop.DROPPED)
        frozen = self.request['manifest']['packets'][2]['candidate']
        self.assertEqual((record['job_id'], record['batch'], record['successor'], record['reason']),
                         (self.gamma, self.original, successor, REASON))
        self.assertEqual((record['candidate'], record['candidate_digest']), (frozen, staging.digest(frozen)))
        manifest = json.loads(self.row('batches', successor)['manifest'])
        self.assertEqual([p['job']['job_id'] for p in manifest['packets']], [self.alpha, self.beta])
        self.assertEqual(set(manifest['obligations']), {self.alpha, self.beta})
        self.assertEqual(manifest['overlaps'], staging.overlap([self.jobs[0], self.jobs[1]]))
        self.assertEqual(handoff.manifest_proof(manifest), self.jobs[:2])

        # The next tick prepares the successor from the submitted work and asks the same session to go on.
        opened = integrator.tick(self.config)
        self.assertEqual((opened['status'], opened['batch'], opened['cause']), ('requested', successor, drop.CAUSE))
        self.assertIn(f'{self.gamma}: {REASON}', opened['feedback'])
        request = integrator.next_request(self.config)
        self.assertEqual((request['batch'], request['continuation_batches']), (successor, [self.original]))
        commit, report = self.f.resolve(request)
        self.assertEqual(integrator.submit(self.config, successor, request['round'], commit, report)['status'],
                         'sealed')

        # The handoff, publication and settlement hold the batch to the two packets it kept.
        self.batch = successor
        with closing(staging.connect(self.db)) as db:
            receipt = json.loads(db.execute('SELECT receipt FROM batches WHERE id=?', (successor,)).fetchone()[0])
        self.validate_receipt(receipt, self.f.root)
        accepted = self.prove()
        self.assertEqual([p['job_id'] for p in accepted['candidate_lineage']], [self.alpha, self.beta])
        packets, fences = publication.cohort(self.db, successor)
        self.assertEqual(sorted(fences), [self.alpha, self.beta])
        self.assertTrue(all(fence['jobs'][job] for job, fence in fences.items()))
        options = {'expected_main': self.base}
        arguments = (self.db, successor, self.legacy, self.repo, self.config['ledger'])
        self.assertEqual(publication.publish(*arguments, **options)['outcome'], 'published')
        settled = publication.settle(*arguments, **options)
        self.assertEqual(settled['packets'], [self.alpha, self.beta])
        self.assertEqual([self.row('packets', job)['status'] for job in (self.alpha, self.beta, self.gamma)],
                         ['released', 'released', 'parked'])

        # An operator releases it later, as any parked packet: no unretired batch lists it any more.
        released = release.release_parked(self.db, self.gamma, approved_by='operator', reason='re-plan on main')
        self.assertEqual((released['status'], released['cards']), ('released', [self.jobs[2]['cards'][0]['oracle_id']]))

    def test_an_operator_retries_a_dropped_packets_editor(self):
        self.dropped()
        retried = execution.retry(self.db, 'editor', self.gamma, 'retry once the foundation is on main')
        self.assertEqual(retried['status'], 'queued')

    def test_the_successor_carries_the_drop_through_its_lineage(self):
        result = self.dropped()
        successor = result['successor']
        manifest = json.loads(self.row('batches', successor)['manifest'])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(retarget.require_history(db, manifest), [successor, self.original])
            self.assertEqual(retarget.prior_commit(db, manifest), manifest[drop.KEY]['prior_commit'])
            self.assertEqual(lanes.root_of(db, successor), self.original)
            for change in ({'packets': manifest['packets'][:1]}, {'target': '0' * 40}):
                with self.subTest(change=sorted(change)), self.assertRaises(ValueError):
                    retarget.require_history(db, {**manifest, **change, drop.KEY: manifest[drop.KEY]})
        work = retarget.retained_work(manifest)
        self.assertEqual((work['prior_commit'], work['prior_checkpoint_digest']),
                         (manifest[drop.KEY]['prior_commit'], staging.digest(manifest[drop.KEY])))
        # The worker continues the provider session of the batch it dropped from.
        state = Path(self.config['state_dir']) / 'worker'
        sessions.save(state / self.original, 'codex', {'thread_id': '01234567-89ab-cdef-0123-456789abcdef'})
        handed = sessions.inherit(state / successor, {'manifest': manifest, 'continuation_batches': [self.original]},
                                  'codex')
        self.assertEqual((handed['prior_batch'], handed['reason'], handed['session_batch']),
                         (self.original, drop.KEY, self.original))

    def test_a_drop_of_every_packet_or_a_non_member_is_refused_as_the_round(self):
        for entries, message in (
                ([{'job_id': job['job_id'], 'reason': REASON} for job in self.jobs], 'keeps at least one packet'),
                ([{'job_id': 'drk-parsed-consumer-delta', 'reason': REASON}], 'not members of the batch'),
                ([{'job_id': self.gamma, 'reason': ' '}], 'a reason of 1 to'),
                ([{'job_id': self.gamma, 'reason': REASON}] * 2, 'each packet once')):
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    drop.report_value({'dropped': entries}, self.request['manifest'])
        result = self.submit_drop([{'job_id': job['job_id'], 'reason': REASON} for job in self.jobs])
        self.assertEqual(result['status'], 'rejected')
        self.assertIn('keeps at least one packet', result['error'])
        self.assertEqual(self.row('batches', self.original)['status'], 'conflict')
        self.assertEqual([self.row('packets', job['job_id'])['status'] for job in self.jobs], ['consolidating'] * 3)
        self.assertEqual(self.f.events(drop.DROPPED), [])
        request = integrator.next_request(self.config)
        self.assertEqual((request['batch'], request['round'], request['cause']), (self.original, 2, 'submission'))
        result = integrator.submit(self.config, self.original, 2, self.f.resolve(request)[0],
                                   {'dropped': [{'job_id': 'drk-parsed-consumer-delta', 'reason': REASON}]})
        self.assertEqual(result['status'], 'rejected')
        self.assertIn('not members of the batch', result['error'])

    def test_a_drop_that_still_ships_the_packets_cards_is_refused_in_the_turn_and_at_submission(self):
        commit, _ = self.f.resolve(self.request)
        root = self.f.root / f"resolve-{self.request['batch']}-{self.request['round']}"
        case = root / self.jobs[2]['cards'][0]['case_path']
        case.parent.mkdir(parents=True, exist_ok=True)
        case.write_text('case\n')
        staging.git(root, 'add', '-A')
        staging.git(root, 'commit', '-qm', 'Keep the gamma case')
        report = {'dropped': [{'job_id': self.gamma, 'reason': REASON}]}
        problem = worker.local_check(root, self.request, report)
        self.assertIn('still carries a dropped packet', problem)
        self.assertIn(self.jobs[2]['cards'][0]['case_path'], problem)
        import card_agent_integrator_preflight as preflight
        checked = preflight.drop(self.config, self.request, root, report)   # --checks drop, in the turn
        self.assertEqual((checked['status'], checked['submitted']), ('failed', False))
        self.assertIn('still carries a dropped packet', checked['failures'][0]['message'])
        result = integrator.submit(self.config, self.original, 1, staging.git(root, 'rev-parse', 'HEAD'), report)
        self.assertEqual(result['status'], 'rejected')
        self.assertIn('still carries a dropped packet', result['error'])
        staging.git(root, 'rm', '-q', self.jobs[2]['cards'][0]['case_path'])
        staging.git(root, 'commit', '-qm', 'Drop the gamma case')
        self.assertIsNone(worker.local_check(root, self.request, report))
        self.assertEqual(drop.check(root, self.request, report)['kept'], [self.alpha, self.beta])
        current = integrator.next_request(self.config)   # the rejection opened round 2
        checked = preflight.drop(self.config, current, root, report)
        self.assertEqual((checked['status'], checked['binding']['round']), ('passed', 2))

    def test_a_lost_drop_response_replays_and_a_retried_park_waits_for_an_operator(self):
        commit, _ = self.f.resolve(self.request)
        report = {'dropped': [{'job_id': self.gamma, 'reason': REASON}]}
        first = integrator.submit(self.config, self.original, 1, commit, report)
        self.assertEqual(integrator.submit(self.config, self.original, 1, commit, report), first)
        self.assertEqual(len(self.f.events(drop.EVENT)), 1)
        with closing(staging.connect(self.db)) as db, db:
            self.assertTrue(drop.awaiting_operator(db, self.gamma))
            staging.record(db, 'editor-parked', {'job_id': self.gamma, 'attempt': '/later'})
            self.assertFalse(drop.awaiting_operator(db, self.gamma))   # a later park is the editor's again


if __name__ == '__main__':
    unittest.main()
