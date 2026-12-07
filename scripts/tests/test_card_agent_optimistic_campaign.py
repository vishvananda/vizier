from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
import copy
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_campaign as campaign
import card_agent_optimistic_campaign_schema as schema
import card_agent_optimistic_intake as intake
import card_agent_store as store
import test_card_agent_optimistic_intake as fixtures


class CampaignTests(unittest.TestCase):
    def setUp(self):
        fixtures.IntakeTests.setUp(self)
        self.prefix = 'optimistic-canary-campaign-test'
        self.campaign = {'sets': ['TST'], 'max_total_cards': 16, 'max_cohorts': 2,
                         'owner_prefix': self.prefix, 'approved_by': 'test operator', 'reason': 'bounded rollout'}

    def approve(self):
        return campaign.approve(self.database, self.legacy, self.repo, self.snapshot, self.campaign)

    def tick(self):
        return campaign.tick(self.database, self.legacy, self.prefix)

    def status(self):
        return campaign.status(self.database, self.legacy, self.prefix)

    def ledger(self):
        with closing(intake.readonly(self.legacy)) as db:
            return campaign.stored(db, self.prefix)

    def record(self, kind, payload):
        """Append a campaign event the way a tool that bypasses the ledger would."""
        with closing(store.connect(self.legacy)) as db, db:
            return store.record_event(db, campaign.ENTITY, self.prefix, kind, payload)

    def interrupted(self):
        with patch.object(intake, 'apply', side_effect=RuntimeError('interrupted')):
            with self.assertRaises(RuntimeError):
                self.tick()
        return self.status()['pending_intent']

    def forged_intent(self, number, max_cards):
        """The retained first intent renumbered, with the per-cohort card bound it claims."""
        with closing(intake.readonly(self.legacy)) as db:
            first = campaign.history(db, self.prefix)[1][2]
        manifest = {**first['manifest'], 'owner': f'{self.prefix}-{number:06d}',
                    'approval': {**first['manifest']['approval'], 'max_cards': max_cards}}
        return {**first, 'number': number, 'manifest': manifest, 'manifest_digest': staging.digest(manifest)}

    def test_real_generated_cohort_is_charged_once_and_never_dispatches(self):
        self.approve()
        result = self.tick()
        self.assertEqual(result['status'], 'admitted')
        self.assertEqual(self.status()['cards_charged'], 8)
        self.assertEqual(self.status()['cohorts_charged'], 1)
        self.assertEqual(self.tick()['status'], 'held')
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM jobs').fetchone()[0], 0)
            self.assertEqual(db.execute('SELECT COUNT(*) FROM attempts').fetchone()[0], 0)
        with closing(intake.readonly(self.database)) as db:
            jobs = [json.loads(row[0]) for row in db.execute('SELECT job FROM packets')]
            self.assertEqual(len(jobs), 2)
            self.assertTrue(all(any(path.startswith('fixtures/card-support/') for path in j['path_grant']['exact']) for j in jobs))

    def test_a_full_staging_queue_holds_the_campaign_instead_of_failing_it(self):
        """Retained capacity is backpressure, and the driver must read it that way.

        Capacity exists so admission stops rather than building an unlimited
        merge backlog. Raised as a bare ValueError it reached the driver as a
        failed campaign operation, so thirteen candidates waiting on a slow
        integrator reported the driver itself as needing repair, and
        `optimistic:driver` kept reopening with nothing a repair could do.
        """
        self.approve()
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET capacity=1')

        result = self.tick()

        self.assertEqual(result['status'], 'held')
        self.assertEqual(result['reason'], 'staging-capacity')
        self.assertEqual(result['capacity'], 1)
        self.assertEqual(self.status()['cohorts_charged'], 0)
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM packets').fetchone()[0], 0)

    def test_one_campaign_may_cover_the_whole_corpus(self):
        for bounds in ((16, 2), (16000, 1000), (32000, 2400), (64000, 8000)):
            campaign.approval({**self.campaign, 'max_total_cards': bounds[0], 'max_cohorts': bounds[1]})
        for bounds in ((64001, 8000), (64000, 8001), (1, 1), (16, 0)):
            with self.assertRaisesRegex(ValueError, 'bounded cards/cohorts'):
                campaign.approval({**self.campaign, 'max_total_cards': bounds[0], 'max_cohorts': bounds[1]})
        self.campaign.update(max_total_cards=32000, max_cohorts=2400)
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        self.assertEqual((self.status()['remaining_cards'], self.status()['remaining_cohorts']), (31992, 2399))

    def test_approval_replay_cannot_reset_or_expand_spend(self):
        original = self.approve()
        self.tick()
        self.assertEqual(self.approve(), original)
        self.campaign['max_total_cards'] += 1
        with self.assertRaisesRegex(ValueError, 'immutable'):
            self.approve()
        self.assertEqual(self.status()['cards_charged'], 8)

    def test_intent_crash_replays_exact_manifest_without_planning_again(self):
        self.approve()
        with patch.object(intake, 'apply', side_effect=RuntimeError('transport interrupted')):
            with self.assertRaisesRegex(RuntimeError, 'interrupted'):
                self.tick()
        pending = self.status()['pending_intent']
        self.assertEqual(self.status()['cards_charged'], 8)
        with patch.object(intake, 'plan', side_effect=AssertionError('never replace intent')):
            self.assertEqual(self.tick()['status'], 'admitted')
        self.assertEqual(self.status()['cohorts_charged'], 1)
        self.assertEqual(pending['manifest_digest'], campaign.staging.digest(pending['manifest']))

    def test_intake_commit_before_campaign_receipt_is_recovered(self):
        self.approve()
        original = store.record_event
        def record(db, entity, identity, kind, value):
            if kind == campaign.COMPLETED:
                raise RuntimeError('campaign completion transport failed')
            return original(db, entity, identity, kind, value)
        with patch.object(store, 'record_event', side_effect=record):
            with self.assertRaisesRegex(RuntimeError, 'transport failed'):
                self.tick()
        self.assertIsNotNone(self.status()['pending_intent'])
        with patch.object(intake, 'plan', side_effect=AssertionError('must replay')):
            self.assertEqual(self.tick()['status'], 'already-admitted')
        self.assertEqual(self.status()['cohorts_charged'], 1)

    def test_concurrent_ticks_never_authorize_two_cohorts(self):
        self.approve()
        with ThreadPoolExecutor(2) as pool:
            results = list(pool.map(lambda _: self.tick(), range(2)))
        self.assertTrue(all(result['status'] in {'admitted', 'already-admitted', 'held'} for result in results))
        self.assertEqual(self.status()['cohorts_charged'], 1)
        self.assertEqual(self.status()['cards_charged'], 8)

    def test_pauses_and_source_change_do_not_spend(self):
        self.approve()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE queue_control SET leasing_paused=1')
        self.assertEqual(self.tick()['status'], 'held')
        self.assertEqual(self.status()['cards_charged'], 0)
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE queue_control SET leasing_paused=0')
        self.snapshot.write_bytes(b'changed')
        with self.assertRaises(ValueError):
            self.tick()
        self.assertEqual(self.status()['cohorts_charged'], 0)

    def test_other_campaign_cannot_skip_an_interrupted_intent(self):
        self.approve()
        with patch.object(intake, 'apply', side_effect=RuntimeError('interrupted')):
            with self.assertRaises(RuntimeError):
                self.tick()
        second = {**self.campaign, 'owner_prefix': 'optimistic-canary-another'}
        campaign.approve(self.database, self.legacy, self.repo, self.snapshot, second)
        result = campaign.tick(self.database, self.legacy, second['owner_prefix'])
        self.assertEqual(result['status'], 'held')
        self.assertIn('prior intake intent', result['reason'])
        self.assertEqual(campaign.status(self.database, self.legacy, second['owner_prefix'])['cards_charged'], 0)

    def test_released_status_without_settlement_does_not_authorize_next(self):
        self.approve()
        self.tick()
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released'")
        with self.assertRaisesRegex(ValueError, 'settled leaf lineage'):
            self.tick()
        self.assertEqual(self.status()['cohorts_charged'], 1)

    @contextmanager
    def settle_fixture(self):
        with closing(staging.connect(self.database)) as db:
            jobs = [json.loads(row[0]) for row in db.execute("SELECT job FROM packets WHERE status!='released'")]
        (self.repo/'delivered.txt').write_text('delivered')
        staging.git(self.repo, 'add', '.')
        staging.git(self.repo, 'commit', '-qm', 'Fixture delivery')
        tip = staging.git(self.repo, 'rev-parse', 'HEAD')
        binding = {'database': str(self.database.resolve()), 'legacy_database': str(self.legacy.resolve()),
                   'proof': {'batch_id': 'delivered', 'delivery_commit': tip}}
        artifact = self.root/'publication.json'
        artifact.write_text(json.dumps({'binding': binding}))
        receipt = {'batch': 'delivered', 'binding': binding, 'ledger': str(self.root/'ledger'),
                   'publication': campaign.publication.reports.describe(artifact),
                   'packets': [job['job_id'] for job in jobs], 'previous_base': self.base, 'next_base': tip}
        with closing(staging.connect(self.database)) as db, db:
            db.execute('INSERT INTO batches VALUES(?,?,?,?,?)', ('delivered', json.dumps({'packets': [{'job': job} for job in jobs]}),
                'settled', str(self.repo), '{}'))
            db.execute("UPDATE packets SET status='released'")
            db.execute('DELETE FROM reservations')
            db.execute('UPDATE staging_config SET base=?', (tip,))
            staging.record(db, 'batch-settled', receipt)
        with patch.object(campaign.publication, 'verify_bound_receipt', return_value={'binding': binding}) as verify, \
                patch.object(campaign.publication.publisher, 'paths', return_value=(None, artifact)):
            yield tip, verify

    def test_settlement_proof_gates_exhaustion_and_is_not_status_only(self):
        self.campaign.update(max_total_cards=8, max_cohorts=1)
        self.approve()
        self.tick()
        with self.settle_fixture() as (_, verify):
            self.assertEqual(self.tick()['status'], 'budget-exhausted')
            verify.assert_called_once()
            verify.return_value = None
            with self.assertRaisesRegex(ValueError, 'verified retained publication'):
                self.tick()

    def test_next_generated_cohort_uses_settled_base_and_remaining_budget(self):
        cards = [json.loads(line) for line in gzip.decompress(self.snapshot.read_bytes()).splitlines()]
        for index in range(9, 33):
            cards.append({**cards[0], 'oracle_id': f'30000000-0000-4000-8000-{index:012d}',
                          'id': f'printing-{index}', 'name': f'Card {index}', 'collector_number': str(index)})
        packed = gzip.compress(''.join(json.dumps(card)+'\n' for card in cards).encode(), mtime=0)
        self.snapshot.write_bytes(packed)
        checksum = hashlib.sha256(packed).hexdigest()
        path = self.repo/'research/snapshot-manifest.json'
        manifest = json.loads(path.read_text())
        manifest['entries']['default_cards']['sha256'] = checksum
        path.write_text(json.dumps(manifest))
        path = self.repo/'fixtures/card-support/TST/collection.json'
        collection = json.loads(path.read_text())
        collection.update(oracle_card_count=32, membership_source_sha256=checksum)
        path.write_text(json.dumps(collection))
        (self.repo/'fixtures/cards/sets/TST/audit.json').write_text(json.dumps({'schema_version': 3,
            'cards': [{'oracle_id': c['oracle_id'], 'name': c['name'], 'status': 'parsed', 'blockers': []} for c in cards]}))
        (self.repo/'fixtures/cards/sets/TST/candidates.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in cards))
        staging.git(self.repo, 'add', '.')
        staging.git(self.repo, 'commit', '-qm', 'Expand fixture inventory')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?', (self.base,))
        with closing(store.connect(self.legacy)) as db, db:
            for card in cards[8:]:
                db.execute("INSERT INTO card_identities VALUES(?,?,'unsupported',NULL,'old','old')", (card['oracle_id'], card['name']))
                db.execute("INSERT INTO card_sets VALUES(?,'TST','',NULL)", (card['oracle_id'],))
        self.campaign.update(max_total_cards=32)
        self.approve()
        self.assertEqual(self.tick()['cohort'], 1)
        self.assertEqual(self.status()['cards_charged'], 16)
        with self.settle_fixture() as (tip, verify):
            self.assertEqual(self.tick()['cohort'], 2)
            verify.assert_called_once()
        self.assertEqual(self.status()['cards_charged'], 32)
        with closing(staging.connect(self.database)) as db:
            active = [json.loads(row[0]) for row in db.execute("SELECT job FROM packets WHERE status='queued'")]
        self.assertEqual(len(active), 4)
        self.assertTrue(all(job['base_ref'] == tip for job in active))

    def test_recovery_hold_reads_indexes_instead_of_retained_manifests(self):
        """The hold parsed every intake intent's manifest, about 180 KB each, on every tick.

        A live coordinator never reruns create_schema, so the first tick adds
        the indexes, and the hold's query must repeat their terms exactly.
        """
        import card_agent_optimistic_transfer as transfer
        self.assertEqual(schema.INTENTS, (campaign.INTENDED, intake.INTENDED, transfer.INTENDED))
        self.assertEqual(schema.CLOSINGS, (campaign.COMPLETED, intake.COMPLETED, transfer.COMPLETED, campaign.WITHDRAWN))
        self.approve()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('DROP INDEX events_intake_intent')
            db.execute('DROP INDEX events_intake_closing')
        with patch.object(intake, 'apply', side_effect=RuntimeError('interrupted')):
            with self.assertRaises(RuntimeError):
                self.tick()
        with closing(intake.readonly(self.legacy)) as db:
            self.assertTrue(schema.ready(db))
            plan = ' '.join(row[3] for row in db.execute('EXPLAIN QUERY PLAN '+schema.INTENTS_FOR, ('x',)))
            self.assertIn('USING INDEX events_intake_intent', plan)
            self.assertEqual(schema.pending_intent(db, self.database.resolve()), self.prefix)

    def test_recovery_hold_reads_each_intent_manifest_once(self):
        """On 2026-10-25 intents carried 10 MB manifests, and the hold read all 1,834 of them on every tick."""
        self.approve()
        with patch.object(intake, 'apply', side_effect=RuntimeError('interrupted')):
            with self.assertRaises(RuntimeError):
                self.tick()
        statements = []
        with closing(intake.readonly(self.legacy)) as db:
            db.set_trace_callback(statements.append)
            self.assertEqual(schema.pending_intent(db, self.database.resolve()), self.prefix)
            first = len([sql for sql in statements if 'manifest_digest' in sql and ' id IN ' in sql])
            statements.clear()
            self.assertEqual(schema.pending_intent(db, self.database.resolve()), self.prefix)
            self.assertEqual(first, 1)
            self.assertFalse([sql for sql in statements if 'manifest_digest' in sql and ' id IN ' in sql])
        with closing(store.connect(self.legacy)) as db, db:
            intents = db.execute(f"SELECT entity_type, entity_id, payload_json FROM events WHERE event_type IN "
                                 f"('{campaign.INTENDED}','{intake.INTENDED}')").fetchall()
            self.assertTrue(intents)
            for entity_type, entity_id, payload in intents:
                db.execute('INSERT INTO events(entity_type, entity_id, event_type, payload_json, created_at) '
                           'VALUES (?,?,?,?,?)', (entity_type, entity_id, intake.COMPLETED,
                                                  json.dumps({'manifest_digest': json.loads(payload)['manifest_digest']}),
                                                  '2026-10-25T00:00:00Z'))
        with closing(intake.readonly(self.legacy)) as db:
            self.assertIsNone(schema.pending_intent(db, self.database.resolve()))

    def test_tick_reads_the_ledger_instead_of_replaying_history(self):
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        row = self.ledger()
        self.assertEqual((row['cohorts'], row['cards_charged'], row['open_number']), (1, 8, None))
        with patch.object(campaign, 'history', side_effect=AssertionError('tick replayed history')), \
                patch.object(campaign, 'replay', side_effect=AssertionError('tick replayed history')):
            self.assertEqual(self.tick()['status'], 'held')
            self.assertEqual(self.status()['cards_charged'], 8)
        self.assertEqual(self.ledger(), row)

    def test_an_invalid_event_written_past_the_ledger_stops_the_campaign(self):
        self.approve()
        pending = self.interrupted()
        before = self.ledger()
        self.record(campaign.COMPLETED, {'number': 1, 'manifest_digest': pending['manifest_digest'], 'intake': {}})
        with patch.object(intake, 'apply', side_effect=AssertionError('must not resume')):
            with self.assertRaisesRegex(ValueError, 'exact intake receipt'):
                self.tick()
        with self.assertRaisesRegex(ValueError, 'exact intake receipt'):
            self.status()
        self.assertEqual(self.ledger(), before)

    def test_a_withdrawal_written_past_the_ledger_is_folded_with_its_refund(self):
        """A refund restores the next cohort's card bound, whoever recorded it."""
        self.approve()
        pending = self.interrupted()
        self.assertEqual(self.ledger()['cards_charged'], 8)
        withdrawn = self.record(campaign.WITHDRAWN, {'number': 1, 'manifest_digest': pending['manifest_digest'],
                                                     'approved_by': 'test operator', 'reason': 'never reserved'})
        self.assertEqual(self.status()['cards_charged'], 0)
        self.assertLess(self.ledger()['last_event'], withdrawn)
        with patch.object(campaign, 'replay', side_effect=AssertionError('fold, do not replay')):
            self.assertEqual(self.tick()['cohort'], 2)
        row = self.ledger()
        self.assertEqual((row['cohorts'], row['cards_charged'], row['open_number']), (2, 8, None))
        self.assertEqual(self.status()['completed_cohorts'], [1, 2])
        with closing(intake.readonly(self.legacy)) as db:
            second = campaign.load(db, row['latest_intent'], self.prefix, campaign.INTENDED)
        self.assertEqual(second['manifest']['approval']['max_cards'], 16)

    def test_the_base_does_not_move_over_an_open_intent(self):
        """An intent planned on the old base could never apply after the move; refuse until it is closed."""
        self.approve()
        self.interrupted()
        (self.repo/'moved.txt').write_text('main moved\n')
        staging.git(self.repo, 'add', '.'); staging.git(self.repo, 'commit', '-qm', 'Main moves')
        moved = staging.git(self.repo, 'rev-parse', 'HEAD')
        with self.assertRaisesRegex(ValueError, f'{self.prefix} cohort 1'):
            staging.advance_base(self.database, moved, legacy=self.legacy)
        self.assertEqual(staging.config(intake.readonly(self.database))['base'], self.base)
        campaign.withdraw(self.database, self.legacy, self.prefix, 1, 'test operator', 'never reserved')
        self.assertEqual(staging.advance_base(self.database, moved, legacy=self.legacy)['base'], moved)

    def test_withdrawal_refunds_through_the_ledger(self):
        self.approve()
        self.interrupted()
        with self.assertRaisesRegex(ValueError, 'only the pending'):
            campaign.withdraw(self.database, self.legacy, self.prefix, 2, 'test operator', 'wrong cohort')
        result = campaign.withdraw(self.database, self.legacy, self.prefix, 1, 'test operator', 'never reserved')
        self.assertEqual(result['cards_refunded'], 8)
        row = self.ledger()
        self.assertEqual((row['cohorts'], row['cards_charged'], row['open_number']), (1, 0, None))
        with self.assertRaisesRegex(ValueError, 'only the pending'):
            campaign.withdraw(self.database, self.legacy, self.prefix, 1, 'test operator', 'again')
        self.assertEqual(self.tick()['cohort'], 2)
        self.assertEqual(self.status()['cards_charged'], 8)

    def test_a_cohort_card_bound_follows_the_charged_ledger(self):
        """After eight of sixteen cards, a cohort may claim at most eight."""
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        self.record(campaign.INTENDED, self.forged_intent(2, 16))
        with self.assertRaisesRegex(ValueError, 'charged budget'):
            self.status()
        with self.assertRaisesRegex(ValueError, 'charged budget'):
            self.tick()

    def test_a_cohort_within_the_charged_ledger_folds(self):
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        self.record(campaign.INTENDED, self.forged_intent(2, 8))
        self.assertEqual((self.status()['cards_charged'], self.status()['cohorts_charged']), (16, 2))
        self.assertEqual(self.status()['pending_intent']['number'], 2)

    def test_a_campaign_from_before_the_ledger_gets_one_from_a_single_replay(self):
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        expected = self.ledger()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('DROP TABLE optimistic_campaign_ledger')
        self.assertIsNone(self.ledger())
        self.assertEqual(self.status()['cards_charged'], 8)  # read-only callers replay until a tick writes it
        with patch.object(campaign, 'replay', wraps=campaign.replay) as replayed:
            self.assertEqual(self.tick()['status'], 'held')
            self.assertEqual(self.tick()['status'], 'held')
        self.assertEqual(replayed.call_count, 1)
        self.assertEqual(self.ledger(), expected)

    def test_ledger_approval_must_match_its_retained_event(self):
        self.approve()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE optimistic_campaign_ledger SET approval_digest='changed'")
        with self.assertRaisesRegex(ValueError, 'approval changed'):
            self.tick()

    def audit(self):
        command = [sys.executable, str(Path(campaign.__file__).with_name('card-agent-optimistic-campaign.py')),
                   '--database', str(self.database), '--legacy', str(self.legacy), 'audit', self.prefix]
        run = subprocess.run(command, capture_output=True, text=True)
        return run.returncode, json.loads(run.stdout)

    def test_audit_matches_a_ledger_built_on_append(self):
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        code, report = self.audit()
        self.assertEqual((code, report['status'], report['differences']), (0, 'match', {}))
        self.assertEqual(report['ledger'], self.ledger())

    def test_replay_reads_history_a_page_at_a_time(self):
        self.approve()
        pending = self.interrupted()
        self.record(campaign.WITHDRAWN, {'number': 1, 'manifest_digest': pending['manifest_digest'],
                                         'approved_by': 'test operator', 'reason': 'never reserved'})
        self.assertEqual(self.tick()['cohort'], 2)
        pages = campaign.pages
        with closing(intake.readonly(self.legacy)) as db, \
                patch.object(campaign, 'history', wraps=campaign.history) as read, \
                patch.object(campaign, 'pages', lambda db, prefix: pages(db, prefix, size=1)):
            self.assertEqual(campaign.replay(db, self.database, self.prefix)[1], self.ledger())
        self.assertTrue(all(call.args[3] == 1 for call in read.call_args_list))
        self.assertEqual(read.call_count, 6)  # approval, two intents, withdrawal, completion, then the empty page

    def test_audit_catches_a_ledger_that_disagrees_with_history(self):
        """Tick trusts the row for folded events; only the audit replays them."""
        self.approve()
        self.assertEqual(self.tick()['status'], 'admitted')
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE optimistic_campaign_ledger SET cards_charged=0')
        self.assertEqual(self.status()['cards_charged'], 0)
        code, report = self.audit()
        self.assertEqual((code, report['status']), (1, 'mismatch'))
        self.assertEqual(report['differences'], {'cards_charged': {'ledger': 0, 'replay': 8}})

    def test_audit_reports_a_missing_ledger_and_unfolded_events(self):
        self.approve()
        pending = self.interrupted()
        with closing(store.connect(self.legacy)) as db, db:
            row = campaign.stored(db, self.prefix)
            db.execute('DELETE FROM optimistic_campaign_ledger')
        code, report = self.audit()
        self.assertEqual((code, report['status']), (1, 'missing'))
        with closing(store.connect(self.legacy)) as db, db:
            campaign.save(db, row)
        self.record(campaign.WITHDRAWN, {'number': 1, 'manifest_digest': pending['manifest_digest'],
                                         'approved_by': 'test operator', 'reason': 'never reserved'})
        code, report = self.audit()
        self.assertEqual((code, report['status'], report['unfolded_events']), (0, 'match', True))
        self.record(campaign.WITHDRAWN, {'number': 1, 'manifest_digest': pending['manifest_digest'],
                                         'approved_by': 'test operator', 'reason': 'twice'})
        code, report = self.audit()
        self.assertEqual((code, report['status']), (1, 'invalid-history'))


if __name__ == '__main__':
    unittest.main()
