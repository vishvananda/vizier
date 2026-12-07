"""A batch is composed by kind: cases-only packets together without a model, the rest to the model."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator

HOUR = 3600
CONFIG = {'batch_size': 4, 'min_cases_only_batch': 2, 'cases_only_batch_size': 12, 'max_kind_wait_seconds': 3 * HOUR}


def ready(*identities):
    return [{'id': identity, 'job': {'job_id': identity}} for identity in identities]


def waiting(*names, now=100 * HOUR, spacing=HOUR):
    """Reviewed packets in `names` order, one `spacing` apart, the first the oldest; `-cases-` marks the kind."""
    return [{**value, 'cases_only': '-cases-' in value['id'], 'retained_at': now - (len(names) - index) * spacing}
            for index, value in enumerate(ready(*names))]


def chosen(composed):
    return [value['id'] for value in composed['packets']]


class BatchMemberTests(unittest.TestCase):
    def test_capability_packets_fill_the_batch_size_and_harvest_packets_ride_along(self):
        packets = ready('ice-cap-1', 'ice-ev-1', 'ice-cap-2', 'ice-cap-3', 'ice-ev-2', 'ice-cap-4', 'ice-ev-3')
        picked = [value['id'] for value in integrator.batch_members(packets, 3)]
        self.assertEqual(picked, ['ice-cap-1', 'ice-ev-1', 'ice-cap-2', 'ice-cap-3', 'ice-ev-2', 'ice-ev-3'])
        self.assertEqual([v['id'] for v in integrator.batch_members(ready('a-cap-1', 'a-cap-2'), 6)], ['a-cap-1', 'a-cap-2'])

    def test_a_model_batch_never_exceeds_what_a_model_turn_may_hold(self):
        limit = integrator.MAX_MODEL_PACKETS
        packets = ready(*[f'leg-ev-{n}' for n in range(limit + 4)])
        self.assertEqual(len(integrator.batch_members(packets, 6)), limit)
        mixed = ready(*[f'leg-cap-{n}' for n in range(limit + 1)], *[f'leg-ev-{n}' for n in range(limit)])
        picked = [v['id'] for v in integrator.batch_members(mixed, limit - 2)]
        self.assertEqual((len(picked), sum('-cap-' in c for c in picked)), (limit, limit - 2))
        # Since 2026-10-21 a model turn takes the whole manifest (owner: integrate everything pending).
        self.assertEqual(limit, staging.MAX_BATCH_PACKETS)
        self.assertEqual(limit, 128)

    def test_typed_foundations_past_the_cap_wait_while_the_cards_behind_them_are_taken(self):
        packets = ready('fnd-1', 'card-1', 'fnd-2', 'fnd-3', 'card-2', 'fnd-4', 'card-3')
        for value in packets:
            if value['id'].startswith('fnd'):
                value['job']['job_kind'] = 'typed-foundation'
        picked = [v['id'] for v in integrator.batch_members(packets, 4, 2)]
        self.assertEqual(picked, ['fnd-1', 'card-1', 'fnd-2', 'card-2'])   # fnd-3 and fnd-4 wait; card-3 is past batch_size
        self.assertEqual(len(integrator.batch_members(packets, 4)), 4)      # no cap: the oldest four
        self.assertEqual([v['id'] for v in integrator.batch_members(packets, 4, 1)], ['fnd-1', 'card-1', 'card-2', 'card-3'])


    def test_the_oldest_discovery_fix_leads_the_batch_one_a_batch(self):
        """On 2026-10-06 the first sweep fix sat 33rd of 39 reviewed packets, about a day and a half from main."""
        packets = ready('card-1', 'card-2', 'card-3', 'card-4', 'fix-1', 'card-5', 'fix-2')
        for value in packets:
            if value['id'].startswith('fix'):
                value['job']['job_kind'] = 'discovery-repair'
        self.assertEqual([v['id'] for v in integrator.batch_members(packets, 4)], ['fix-1', 'card-1', 'card-2', 'card-3'])
        # The next batch, once these publish, leads with the next fix.
        rest = [value for value in packets if value['id'] in ('card-4', 'card-5', 'fix-2')]
        self.assertEqual([v['id'] for v in integrator.batch_members(rest, 4)], ['fix-2', 'card-4', 'card-5'])
        # Without a fix the order is unchanged.
        plain = ready('card-1', 'card-2')
        self.assertEqual(integrator.batch_members(plain, 4), plain)

    def test_the_oldest_model_migration_joins_each_batch_behind_a_discovery_fix(self):
        """The first text-form and template-unit packets (2026-10-16) waited behind about fifty older foundations."""
        packets = ready('card-1', 'card-2', 'card-3', 'card-4', 'mig-1', 'fix-1', 'mig-2', 'conv-1')
        for value in packets:
            if value['id'].startswith(('mig', 'conv')):
                value['job']['job_kind'] = 'migration'
            if value['id'].startswith('fix'):
                value['job']['job_kind'] = 'discovery-repair'
        packets[-1]['cases_only'] = True   # a no-model template conversion rides along on its own
        self.assertEqual([v['id'] for v in integrator.batch_members(packets, 4)],
                         ['fix-1', 'mig-1', 'card-1', 'card-2', 'conv-1'])
        rest = [value for value in packets if value['id'] in ('card-3', 'card-4', 'mig-2')]
        self.assertEqual([v['id'] for v in integrator.batch_members(rest, 4)], ['mig-2', 'card-3', 'card-4'])


class WholeBacklogTests(unittest.TestCase):
    """The deployed whole-backlog configuration: batch_size 128 and a four-hour collecting wait (2026-10-21)."""

    PATHS = {key: f'/fixture/{key}' for key in integrator.REQUIRED}
    DEPLOYED = {'batch_size': 128, 'min_wait_seconds': 4 * HOUR}

    def test_the_deployed_configuration_is_valid_and_reaches_the_model_turn_limit(self):
        config = integrator.configuration({**self.PATHS, **self.DEPLOYED})
        self.assertEqual((config['batch_size'], config['min_wait_seconds']), (128, 4 * HOUR))
        integrator.configuration({**self.PATHS, 'batch_size': integrator.MAX_MODEL_PACKETS,
                                  'max_foundations': integrator.MAX_MODEL_PACKETS})
        with self.assertRaisesRegex(ValueError, 'batch_size'):
            integrator.configuration({**self.PATHS, 'batch_size': integrator.MAX_MODEL_PACKETS + 1})

    def test_a_model_lane_compose_takes_every_reviewed_model_packet(self):
        import card_agent_integrator_lanes as lanes
        heavy = [f'x-cap-{n}' for n in range(128)]
        backlog = waiting(*heavy, 'y-cases-1', spacing=60)
        backlog[5]['job']['job_kind'] = 'typed-foundation'
        backlog[9]['job']['job_kind'] = 'typed-foundation'
        backlog[40]['job']['job_kind'] = 'discovery-repair'
        config = {**CONFIG, **self.DEPLOYED}
        composed = lanes.compose(backlog, config, 100 * HOUR, {}, lanes.MODEL)
        self.assertEqual(composed['kind'], integrator.MODEL)
        self.assertEqual(sorted(chosen(composed)), sorted(heavy))   # every model packet, foundations included
        self.assertEqual(chosen(composed)[0], 'x-cap-40')           # the discovery fix still leads

    def test_a_partial_batch_waits_while_editors_run_until_its_oldest_packet_is_old_enough(self):
        from unittest import mock
        import card_agent_integrator_lanes as lanes
        now = 100 * HOUR
        backlog = [{**value, 'candidate': {}} for value in
                   waiting('a-cap-1', 'b-cap-2', 'c-fix-1', now=now, spacing=HOUR)]   # three, two and one hour old
        backlog[2]['job']['job_kind'] = 'discovery-repair'
        config = {**CONFIG, **self.DEPLOYED, 'parallel_lanes': True, 'repo': '/repo', 'database': '/db',
                  'state_dir': '/state'}

        class Rows:
            def execute(self, query, *arguments):
                return mock.Mock(fetchone=lambda: (2,))   # two editors still running
        with mock.patch.object(integrator, 'candidates', return_value=backlog), \
                mock.patch('card_agent_integrator_cases_only.is_cases_only', return_value=False), \
                mock.patch.object(integrator, 'passed_over', return_value={}), \
                mock.patch.object(integrator.staging, 'connect', return_value=mock.MagicMock(execute=Rows().execute)), \
                mock.patch.object(integrator.staging, 'config', return_value={'paused': 0}), \
                mock.patch.object(lanes, 'rows', return_value={lanes.MODEL: None, lanes.CASES_ONLY: None}), \
                mock.patch.object(lanes, 'past_seal', return_value=False), \
                mock.patch('card_agent_integrator_needs_model.standing', return_value={}):   # no needs-model marks
            collecting = integrator.start(config, now, lane=lanes.MODEL)
            # The oldest packet the batch holds is three hours old, though the discovery fix leads it.
            self.assertEqual((collecting['status'], collecting['ready']), ('collecting', 3))
            self.assertEqual(collecting['freeze_in_seconds'], HOUR)
            with mock.patch.object(integrator, 'remote_main', side_effect=RuntimeError('freezes')):
                with self.assertRaisesRegex(RuntimeError, 'freezes'):
                    integrator.start(config, now + HOUR, lane=lanes.MODEL)


class WholeBacklogBoundTests(unittest.TestCase):
    """Every size bound a frozen batch meets admits a batch of MAX_BATCH_PACKETS (128) and refuses one more."""

    def setUp(self):
        from card_agent_fixtures import OPTIMISTIC
        self.fixture = OPTIMISTIC.OptimisticTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)

    def manifest(self, size):
        from test_card_agent_epoch_build import job
        jobs = []
        for number in range(size):
            value = job('DRK', f'card{number}', f'00000000-0000-4000-8000-{number:012d}', self.fixture.path)
            extra = f'compliance/cases/sets/DRK/card{number}.check'
            value['path_grant'] = {**value['path_grant'], 'exact': sorted([self.fixture.path, extra])}
            jobs.append({**value, 'base_ref': self.fixture.base})
        return {'policy': staging.POLICY, 'target': self.fixture.base, 'base': self.fixture.base,
                'packets': [{'job': value, 'candidate': {'base_commit': self.fixture.base}} for value in jobs],
                'overlaps': staging.overlap(jobs), 'obligations': {value['job_id']: value['evidence'] for value in jobs}}

    def test_freeze_the_manifest_proof_and_the_test_inventory_take_a_whole_backlog(self):
        import card_agent_optimistic_handoff as handoff
        import card_agent_test_inventory as inventory
        import card_agent_tools as tools
        limit = staging.MAX_BATCH_PACKETS
        self.assertEqual((limit, tools.BATCH_PACKETS, inventory.MAX_TRUSTED_JOBS), (128, limit, limit))
        worktree = self.fixture.root / 'merge'
        with self.assertRaisesRegex(ValueError, f'select 1–{limit} distinct packets'):
            staging.freeze(self.fixture.db, [f'p{n}' for n in range(limit + 1)], self.fixture.base, worktree)
        with self.assertRaisesRegex(ValueError, 'Opus-reviewed'):   # past the size bound
            staging.freeze(self.fixture.db, [f'p{n}' for n in range(limit)], self.fixture.base, worktree)
        full = self.manifest(limit)
        self.assertEqual(len(handoff.manifest_proof(full)), limit)
        jobs = [packet['job'] for packet in full['packets']]
        self.assertEqual(inventory.declared_tests(jobs), [])
        with self.assertRaisesRegex(ValueError, 'at most 128 trusted jobs'):
            inventory.declared_tests(jobs + jobs[:1])
        over = self.manifest(limit + 1)
        with self.assertRaisesRegex(ValueError, 'overlap manifest changed'):
            handoff.manifest_proof(over)

    def test_scope_and_review_bounds_take_a_whole_backlog(self):
        import card_agent_optimistic_scope as scope
        full = self.manifest(staging.MAX_BATCH_PACKETS)
        self.assertGreater(len(scope.paths(full)), 32)
        card = full['packets'][0]['job']['cards'][0]
        case = {'oracle_id': card['oracle_id'], 'case_id': 'set.DRK.card0-witness',
                'path': 'compliance/cases/sets/DRK/card0-witness.mtg', 'obligation': 'Witness the sorcery timing.'}
        self.assertEqual(scope.check_additions(full, [case]), ['compliance/cases/sets/DRK/card0-witness.check',
                                                               'compliance/cases/sets/DRK/card0-witness.mtg'])
        # The review scope names directories once the paths outnumber the review contract's bound.
        named = staging.review_scope(scope.paths(full))
        self.assertLessEqual(len(named), staging.REVIEW_SCOPE_PATHS)
        self.assertIn('compliance/', ''.join(named))


class ComposeTests(unittest.TestCase):
    def compose(self, packets, now=100 * HOUR, passed_over=None, **overrides):
        return integrator.compose(packets, {**CONFIG, **overrides}, now, passed_over)

    def test_enough_cases_only_packets_make_a_batch_of_their_own(self):
        mixed = waiting('a-cap-1', 'b-cases-1', 'c-cap-2', 'd-cases-2', 'e-cases-3', 'f-cap-3')
        composed = self.compose(mixed)
        self.assertEqual((composed['kind'], chosen(composed)), (integrator.CASES_ONLY, ['b-cases-1', 'd-cases-2', 'e-cases-3']))
        self.assertEqual((composed['cases_only_ready'], composed['model_ready'], composed['cases_only_chosen']), (3, 3, 3))
        self.assertIn('at least min_cases_only_batch 2', composed['reason'])
        self.assertEqual(composed['waiting'][integrator.MODEL]['job_id'], 'a-cap-1')
        self.assertEqual(composed['waiting'][integrator.CASES_ONLY], {'job_id': 'b-cases-1', 'wait_seconds': 5 * HOUR, 'passed_over': 0})
        # The threshold is the setting, not the batch size.
        self.assertEqual(self.compose(mixed, min_cases_only_batch=4)['kind'], integrator.MODEL)
        self.assertEqual(self.compose(waiting('a-cases-1'), min_cases_only_batch=1)['kind'], integrator.CASES_ONLY)

    def test_fewer_cases_only_packets_ride_along_in_the_model_batch(self):
        one = waiting('a-cap-1', 'b-cases-1', 'c-cap-2')
        composed = self.compose(one)
        self.assertEqual((composed['kind'], chosen(composed)), (integrator.MODEL, ['a-cap-1', 'b-cases-1', 'c-cap-2']))
        self.assertIn('fewer than min_cases_only_batch 2', composed['reason'])
        # Items without the flag, as before this rule, never form a cases-only batch.
        composed = self.compose(waiting('a-ev-1', 'b-ev-2'))
        self.assertEqual((composed['kind'], composed['waiting'][integrator.CASES_ONLY]), (integrator.MODEL, None))

    def test_the_two_kinds_have_their_own_caps(self):
        light = waiting(*[f'x-cases-{n}' for n in range(14)], spacing=60)
        composed = self.compose(light)
        self.assertEqual(chosen(composed), [f'x-cases-{n}' for n in range(12)])
        self.assertEqual(len(self.compose(light, cases_only_batch_size=3)['packets']), 3)
        heavy = waiting(*[f'x-cap-{n}' for n in range(14)], spacing=60)
        self.assertEqual(len(self.compose(heavy, batch_size=8)['packets']), 8)
        self.assertEqual(len(self.compose(heavy)['packets']), 4)

    def test_a_model_packet_passed_over_too_long_gets_the_next_batch(self):
        mixed = waiting('a-cap-1', 'b-cases-1', 'c-cases-2', 'd-cases-3')
        passed = {integrator.MODEL: 2, integrator.CASES_ONLY: 0}
        # Four hours waiting and two batches frozen without it: the model batch, cases-only riding along.
        composed = self.compose(mixed, passed_over=passed)
        self.assertEqual((composed['kind'], chosen(composed)), (integrator.MODEL, ['a-cap-1', 'b-cases-1', 'c-cases-2', 'd-cases-3']))
        self.assertIn('a-cap-1 has waited 14400 s, over max_kind_wait_seconds 10800, while 2 batch(es)', composed['reason'])
        self.assertEqual(composed['waiting'][integrator.MODEL], {'job_id': 'a-cap-1', 'wait_seconds': 4 * HOUR, 'passed_over': 2})
        # Age alone does not decide: a packet no batch passed over was waiting on the integrator, not the other kind.
        self.assertEqual(self.compose(mixed)['kind'], integrator.CASES_ONLY)
        # Nor does being passed over while still inside the allowance.
        self.assertEqual(self.compose(mixed, passed_over=passed, max_kind_wait_seconds=5 * HOUR)['kind'], integrator.CASES_ONLY)

    def test_a_cases_only_packet_passed_over_too_long_gets_its_own_batch(self):
        crowd = waiting('y-cases-1', *[f'x-cap-{n}' for n in range(8)])
        passed = {integrator.MODEL: 0, integrator.CASES_ONLY: 1}
        composed = self.compose(crowd, passed_over=passed, batch_size=8, max_kind_wait_seconds=HOUR)
        self.assertEqual((composed['kind'], chosen(composed)), (integrator.CASES_ONLY, ['y-cases-1']))
        self.assertIn('y-cases-1 has waited', composed['reason'])
        # Not passed over, it would have ridden along in the model batch instead.
        composed = self.compose(crowd, batch_size=8, max_kind_wait_seconds=HOUR)
        self.assertEqual((composed['kind'], chosen(composed)[:2]), (integrator.MODEL, ['y-cases-1', 'x-cap-0']))
        # Both kinds over the allowance: the older packet's kind goes first.
        passed = {integrator.MODEL: 1, integrator.CASES_ONLY: 1}
        both = waiting('a-cases-1', 'b-cap-1')
        self.assertEqual(self.compose(both, passed_over=passed, max_kind_wait_seconds=0)['kind'], integrator.CASES_ONLY)
        both = waiting('a-cap-1', 'b-cases-1', 'c-cases-2')
        self.assertEqual(self.compose(both, passed_over=passed, max_kind_wait_seconds=0)['kind'], integrator.MODEL)


if __name__ == '__main__':
    unittest.main()
