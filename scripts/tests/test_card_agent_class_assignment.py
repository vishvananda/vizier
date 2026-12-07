"""Template packets retain exact card-local ownership and promotion duties."""

import copy
import hashlib
import unittest
from unittest.mock import patch

import card_agent_class_assignment as assignment
import card_agent_contract as contract
import card_agent_coordinator as coordinator
import card_agent_tools as tools
import card_class_generation as generation
from test_card_class_generation import BASE, CARD, GATE, OID, OTHER, ROOT

# A card whose tap-mana-choice case is still a written file (its printed-face case is an instance).
FILE_CARD = {**GATE, 'oracle_id': OID}


def packet(cards=None):
    sources = cards or [CARD]
    generated = generation.render(ROOT, sources, {card['oracle_id']: True for card in sources})['TST']
    cards = [coordinator.card_packet('TST', {'blockers': []}, card) for card in sources]
    return assignment.packet(BASE, cards, generated)


class ClassAssignmentTests(unittest.TestCase):
    def test_exact_manifest_keeps_existing_card_local_contract(self):
        job = packet()
        self.assertEqual(contract.parse_job(job), job)
        self.assertEqual(job, packet())
        self.assertEqual(job['job_kind'], 'parsed-consumer')
        self.assertEqual(job['route'], 'A')
        self.assertNotIn('roots', job['path_grant'])
        self.assertEqual(job['claims']['semantic'], [])
        self.assertEqual(job['claims']['serialized_boundaries'], [])
        row = job[assignment.FIELD]['cards'][OID]
        self.assertGreater(len(row['case_ids']), 1)
        self.assertEqual(job['path_grant']['required'], [f'fixtures/card-support/TST/cards/aa/{OID}.json'])
        for path in row['files']:
            self.assertTrue(contract.grant_allows(job['path_grant'], path))
        self.assertFalse(contract.grant_allows(job['path_grant'], 'crates/vizier-magic/src/lib.rs'))

    def test_template_instances_make_a_v2_assignment_checked_in_the_support_record(self):
        import json
        import card_promotion
        squire = {**CARD, 'oracle_id': OTHER, 'name': 'Test Squire', 'oracle_text': 'Exalted',
                  'keywords': ['Exalted']}
        job = packet([squire])
        value = job[assignment.FIELD]
        self.assertEqual(value['contract'], assignment.INSTANCE_CONTRACT)
        # Every card's printed-face case is an instance, so a vanilla creature's packet is v2 as well.
        vanilla = {**CARD, 'name': 'Test Bear', 'oracle_text': '', 'keywords': []}
        self.assertEqual(packet([vanilla])[assignment.FIELD]['contract'], assignment.INSTANCE_CONTRACT)
        case_id = 'set.TST.test-squire.exalted'
        listed = value['cards'][OTHER]['instances']
        self.assertEqual(sorted(listed), ['set.TST.test-squire', case_id])
        self.assertIn(case_id, job['evidence']['set_cases'])
        self.assertFalse(any('test-squire' in path for path in job['path_grant']['exact']
                             if path.startswith('compliance/')))
        self.assertEqual(value['cards'][OTHER]['files'], {})
        (shard,) = assignment.instance_records(job)
        record = {'schema': 2, 'name': 'Test Squire', 'oracle_id': OTHER, 'collector_numbers': ['1'],
                  'import_status': 'compiled', 'verification_status': 'pending',
                  'foundation_cases': [], 'set_cases': []}
        rendered = generation.render(ROOT, [squire], {OTHER: True})['TST'][OTHER]['files']
        contents = {path: text.encode() for path, text in rendered.items()}
        listing = card_promotion.with_instances(record, listed)
        assignment.check_contents(job, {**contents, shard: json.dumps(listing).encode()}.__getitem__)
        for wrong in (record, card_promotion.with_instances(record, {case_id: {**listed[case_id],
                                                                               'bindings': {'bonus': 2}}})):
            with self.subTest(wrong=wrong), self.assertRaisesRegex(ValueError, 'instances differ'):
                assignment.check_contents(job, {**contents, shard: json.dumps(wrong).encode()}.__getitem__)
        for mutate in (lambda job: job[assignment.FIELD].update(contract=assignment.CONTRACT),
                       lambda job: job[assignment.FIELD]['cards'][OTHER].update(instances={})):
            changed = copy.deepcopy(job)
            mutate(changed)
            with self.assertRaises(ValueError):
                assignment.validate(changed)

    def test_per_card_promotions_include_its_own_templates_and_proofs(self):
        vanilla = {**CARD, 'oracle_id': OTHER, 'name': 'Test Bear', 'oracle_text': '', 'keywords': []}
        job = packet([CARD, vanilla])
        promoted = dict(tools.promotion_specs(job))
        for identity, row in job[assignment.FIELD]['cards'].items():
            self.assertEqual(promoted[identity], row['foundation_cases'] + row['case_ids'])
        self.assertNotIn('set.TST.test-drake.flying', promoted[OTHER])
        self.assertNotEqual(job[assignment.FIELD]['cards'][OID]['foundation_cases'],
                            job[assignment.FIELD]['cards'][OTHER]['foundation_cases'])

    def test_case_or_foundation_changes_cannot_silently_widen_the_assignment(self):
        job = packet([FILE_CARD])
        mutations = [
            lambda job: job.update(job_kind='compiler-cluster'),
            lambda job: job['claims']['semantic'].append('new-engine-behavior'),
            lambda job: job['dependencies'].append('another-foundation'),
            lambda job: job['path_grant'].update(roots=['crates/']),
            lambda job: job['path_grant']['exact'].append('crates/vizier-magic/src/lib.rs'),
            lambda job: job['path_grant']['required'].pop(),
            lambda job: job['cards'][0]['blockers'].append({'gap_kind': 'unsupported'}),
            lambda job: job['evidence']['set_cases'].pop(),
            lambda job: job['evidence']['foundation_cases'].append('foundation.unrelated'),
            lambda job: job[assignment.FIELD].update(contract='old'),
            lambda job: job[assignment.FIELD]['cards'].update({OTHER: job[assignment.FIELD]['cards'][OID]}),
            lambda job: job[assignment.FIELD]['cards'][OID]['case_ids'].append('set.TST.other'),
            lambda job: job[assignment.FIELD]['cards'][OID]['foundation_cases'].append('set.TST.unproven'),
            lambda job: job[assignment.FIELD]['cards'][OID]['files'].popitem(),
            lambda job: job[assignment.FIELD]['cards'][OID]['files'].update({'../escape': 'a' * 64}),
            lambda job: job[assignment.FIELD]['cards'][OID]['files'].update(
                {next(iter(job[assignment.FIELD]['cards'][OID]['files'])): 'not-a-digest'}),
        ]
        for index, mutate in enumerate(mutations):
            changed = copy.deepcopy(job)
            mutate(changed)
            with self.subTest(index=index), self.assertRaises(ValueError):
                contract.parse_job(changed)

    def test_completed_result_names_all_template_obligations(self):
        job = packet()
        result = {'contract': contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': job['job_id'],
                  'decision': 'completed', 'summary': 'Generated admitted templates.',
                  'case_ids': job['evidence']['foundation_cases'] + job['evidence']['set_cases'],
                  'test_filters': [], 'changed_semantics': [], 'changed_serialization': [],
                  'remaining_clauses': [], 'commit_message': 'Add generated card cases', 'reason': ''}
        self.assertEqual(contract.parse_result(result, job), result)
        result['case_ids'] = [job['cards'][0]['case_id']]
        with self.assertRaisesRegex(ValueError, 'every required compliance case'):
            contract.parse_result(result, job)

    def test_duplicate_names_cannot_share_output_paths(self):
        with self.assertRaisesRegex(ValueError, 'collide|distinct card owners'):
            packet([CARD, {**CARD, 'oracle_id': OTHER}])
        with self.assertRaisesRegex(ValueError, 'collide|distinct card owners'):
            packet([FILE_CARD, {**FILE_CARD, 'oracle_id': OTHER}])

    def test_planner_splits_a_class_cohort_with_existing_packet_bounds(self):
        sources = [drake('TST', index) for index in range(1, 18)]
        jobs = assignment.jobs(BASE, *sweep(sources))
        self.assertEqual([len(job['cards']) for job in jobs], [contract.CLASS_CARDS, 1])
        self.assertEqual({card['oracle_id'] for job in jobs for card in job['cards']},
                         {card['oracle_id'] for card in sources})
        for job in jobs:
            contract.parse_job(job)
            self.assertLessEqual(len(job['path_grant']['exact']), contract.CLASS_GRANT_PATHS)
        sources = sources[:9]
        with patch.object(assignment, 'CLASS_PACKET_CARDS', 4):
            self.assertEqual([len(job['cards']) for job in assignment.jobs(BASE, *sweep(sources))], [4, 4, 1])

    def test_sweep_fills_packets_across_sets_in_set_then_collector_order(self):
        sources = [drake('TSV', 2), drake('TST', 10), drake('TSV', 1), drake('TST', 9), drake('TSU', 3)]
        jobs = assignment.jobs(BASE, *sweep(sources))
        self.assertEqual(len(jobs), 1)
        job, = jobs
        self.assertEqual([(card['source']['set'], card['source']['collector_number']) for card in job['cards']],
                         [('TST', '9'), ('TST', '10'), ('TSU', '3'), ('TSV', '1'), ('TSV', '2')])
        self.assertTrue(job['job_id'].startswith(assignment.PREFIX))
        self.assertEqual(contract.parse_job(job), job)
        self.assertEqual(job['set_code'], 'TST')
        self.assertEqual(contract.job_sets(job), ['TST', 'TSU', 'TSV'])
        # Each card's cases, support shard and evidence are in its own set.
        for card in job['cards']:
            code = card['source']['set']
            row = job[assignment.FIELD]['cards'][card['oracle_id']]
            self.assertTrue(all(case.startswith(f'set.{code}.') for case in row['case_ids']))
            self.assertTrue(all(path.startswith(f'compliance/cases/sets/{code}/') for path in row['files']))
            self.assertIn(f"fixtures/card-support/{code}/cards/{card['oracle_id'][:2]}/{card['oracle_id']}.json",
                          job['path_grant']['required'])
        for code in ('TST', 'TSU', 'TSV'):
            self.assertIn(f'fixtures/cardpacks/sets/{code}-playtest.evidence', job['path_grant']['exact'])
        promoted = dict(tools.promotion_specs(job))
        self.assertEqual(set(tools.promotions_by_set(job['set_code'], promoted.items())), {'TST', 'TSU', 'TSV'})

    def test_same_admitted_printings_make_the_same_packets(self):
        sources = [drake(code, index) for code in ('TSU', 'TST') for index in range(1, 11)]
        frames, generated = sweep(sources)
        first = [job['job_id'] for job in assignment.jobs(BASE, frames, generated)]
        shuffled = {code: dict(reversed(list(rows.items()))) for code, rows in reversed(list(generated.items()))}
        self.assertEqual([job['job_id'] for job in assignment.jobs(BASE, dict(reversed(list(frames.items()))),
                                                                     shuffled)], first)
        self.assertEqual(len(first), 2)
        self.assertEqual(len(set(first)), 2)
        # Another admitted printing changes the packet it joins, and so its id.
        frames, generated = sweep(sources + [drake('TSU', 11)])
        self.assertNotEqual([job['job_id'] for job in assignment.jobs(BASE, frames, generated)], first)

    def test_a_reprint_is_planned_once_under_its_earliest_released_set(self):
        early, late = drake('TSU', 4), {**drake('TST', 1), 'oracle_id': drake('TSU', 4)['oracle_id']}
        early['name'] = late['name']
        frames, generated = sweep([late, early, drake('TST', 2)])
        frames['TSU']['released_at'], frames['TST']['released_at'] = '1994-01-01', '1995-01-01'
        job, = assignment.jobs(BASE, frames, generated)
        self.assertEqual([(card['source']['set'], card['name']) for card in job['cards']],
                         [('TST', 'Drake TST 2'), ('TSU', early['name'])])

    def test_unlimited_cards_never_share_a_cases_only_packet(self):
        jobs = assignment.jobs(BASE, *sweep([drake('2ED', 1), drake('TST', 1), drake('TST', 2)]))
        self.assertEqual([contract.job_sets(job) for job in jobs], [['2ED'], ['TST']])


class NativeClassBoundTests(unittest.TestCase):
    """Native class jobs take the larger bounds; every model job keeps the old ones."""

    def sixteen(self):
        """A 16-card class packet over two sets, eight cards each."""
        sources = [drake(code, index) for code in ('TST', 'TSU') for index in range(1, 9)]
        job, = assignment.jobs(BASE, *sweep(sources))
        return job

    def test_a_sixteen_card_two_set_class_packet_validates(self):
        job = self.sixteen()
        self.assertEqual((len(job['cards']), contract.job_sets(job)), (16, ['TST', 'TSU']))
        self.assertTrue(assignment.native(job))
        self.assertEqual(contract.parse_job(job), job)
        self.assertGreater(len(job['evidence']['set_cases']), contract.EVIDENCE_ITEMS)
        result = {'contract': contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': job['job_id'],
                  'decision': 'completed', 'summary': 'Generated admitted templates.',
                  'case_ids': job['evidence']['foundation_cases'] + job['evidence']['set_cases'],
                  'test_filters': [], 'changed_semantics': [], 'changed_serialization': [],
                  'remaining_clauses': [], 'commit_message': 'Add generated card cases', 'reason': ''}
        self.assertGreater(len(result['case_ids']), contract.RESULT_CASES)
        self.assertEqual(contract.parse_result(result, job), result)

    def test_the_grant_is_a_case_pair_per_case_a_shard_per_card_and_an_evidence_file_per_set(self):
        job = self.sixteen()
        # Instances are listed in the support records the grant already holds; only the other cases are files.
        listed = sum(len(row.get('instances', {})) for row in job[assignment.FIELD]['cards'].values())
        self.assertEqual(len(job['path_grant']['exact']),
                         contract.class_grant_paths(16, len(job['evidence']['set_cases']) - listed, 2))
        self.assertEqual(job['path_grant']['max_changed_files'], len(job['path_grant']['exact']))
        self.assertEqual(contract.CLASS_GRANT_PATHS,
                         min(contract.OPEN_GRANT_MAX_FILES,
                             2 * contract.CLASS_SET_CASES + 2 * contract.CLASS_CARDS))
        self.assertLessEqual(contract.CLASS_GRANT_PATHS, contract.OPEN_GRANT_MAX_FILES)
        self.assertEqual(assignment.CLASS_PACKET_CARDS, contract.CLASS_CARDS)

    def test_a_model_job_claiming_the_class_bounds_is_refused(self):
        job = self.sixteen()
        # The same assignment under a model review profile is a model job.
        reviewed = {**copy.deepcopy(job), 'execution_profile': 'opus-packet-review'}
        self.assertFalse(assignment.native(reviewed))
        with self.assertRaisesRegex(ValueError, 'one to 8 cards'):
            contract.parse_job(reviewed)
        # A model-edited packet of sixteen cards, and one of nine, are refused as before.
        import card_agent_optimistic_capability as capability
        cards = job['cards']
        for count in (16, 9):
            with self.subTest(count=count), self.assertRaisesRegex(ValueError, 'one to 8 cards'):
                contract.parse_job(capability.packet(BASE, cards[:count], harvest=True))
        contract.parse_job(capability.packet(BASE, cards[:8], harvest=True))
        # Nor may a model job's result name more cases than the old bound, whatever it claims.
        model = contract.parse_job(capability.packet(BASE, cards[:8], harvest=True))
        result = {'contract': contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': model['job_id'],
                  'decision': 'completed', 'summary': 's', 'case_ids': [f'set.TST.case-{n}' for n in range(33)],
                  'test_filters': [], 'changed_semantics': [], 'changed_serialization': [],
                  'remaining_clauses': [], 'commit_message': 'm', 'reason': ''}
        with self.assertRaisesRegex(ValueError, 'case_ids has an invalid item count'):
            contract.parse_result(result, model)

    def test_a_campaign_tail_gets_packets_no_larger_than_its_budget(self):
        sources = [drake(code, index) for code in ('TST', 'TSU') for index in range(1, 9)]
        frames, generated = sweep(sources)
        self.assertEqual([len(job['cards']) for job in assignment.jobs(BASE, frames, generated, 5)], [5, 5, 5, 1])
        self.assertEqual([len(job['cards']) for job in assignment.jobs(BASE, frames, generated, 16)], [16])
        self.assertEqual([len(job['cards']) for job in assignment.jobs(BASE, frames, generated, 40)], [16])

def drake(code, number):
    """A flying creature printed in `code` at collector number `number`, with an identity of its own."""
    return {**CARD, 'set': code, 'collector_number': str(number), 'name': f'Drake {code} {number}',
            'oracle_id': hashlib.md5(f'{code}-{number}'.encode()).hexdigest()[:8] + '-aaaa-aaaa-aaaa-aaaaaaaaaaaa'}


def gate(code, number):
    """A two-color tap land printed in `code`: its tap-mana-choice case is still a written file."""
    return {**GATE, 'set': code, 'collector_number': str(number), 'name': f'Gate {code} {number}',
            'oracle_id': hashlib.md5(f'{code}-gate-{number}'.encode()).hexdigest()[:8] + '-aaaa-aaaa-aaaa-aaaaaaaaaaaa'}


def sweep(sources):
    """The frames and generated inventories an admission sweep over `sources` yields, every card admitted."""
    frames = {}
    for card in sources:
        frame = frames.setdefault(card['set'], {'sources': {}, 'audited': {}})
        frame['sources'][card['oracle_id']] = card
        frame['audited'][card['oracle_id']] = {'blockers': []}
    return frames, generation.render(ROOT, sources, {card['oracle_id']: True for card in sources})

if __name__ == '__main__':
    unittest.main()
