from contextlib import closing
import copy
import json
import unittest

import card_agent_optimistic as staging
import card_agent_optimistic_frontier as frontier
import card_agent_optimistic_intake as intake
import card_agent_optimistic_transfer_plan as transfer_plan
import card_agent_optimistic_reassessment as reassessment
import card_agent_optimistic_reassessment_contract as contract
import card_agent_store as store
import test_card_agent_optimistic_frontier as fixtures


class ReassessmentTests(unittest.TestCase):
    def setUp(self):
        fixtures.FrontierTests.setUp(self)
        self.refresh()

    def refresh(self, ids=None):
        inventory = frontier.plan(self.legacy, self.snapshot, ['TST'])
        chosen = ids or sorted(c['oracle_id'] for c in self.jobs[0]['cards'])
        sources = sorted({j for c in inventory['cards'] if c['oracle_id'] in chosen for j in c['source_jobs']})
        self.original = transfer_plan.plan(self.legacy, self.database, self.snapshot, ['TST'], {
            'inventory_digest': inventory['evidence_digest'], 'oracle_ids': chosen, 'source_jobs': sources,
            'max_cards': 16, 'max_source_jobs': 128, 'owner': 'optimistic-canary-reassessment',
            'approved_by': 'operator', 'reason': 'inspect complete retained investigation'})
        self.approval = {'transfer_plan_digest': self.original['plan_digest'], 'approved_by': 'operator',
                         'reason': 'one read-only new decision, no old grants', 'max_proposals': 4}

    def prepare(self):
        return reassessment.plan(self.original, self.approval)

    def result(self, plan):
        ids = plan['transfer']['selection']['oracle_ids']
        original = contract.seed(plan, ids)
        return {'contract': contract.RESULT, 'plan_digest': plan['plan_digest'], 'decision': 'planned',
            'summary': 'Canonical evidence assignment', 'proposals': [{'oracle_ids': ids,
                'assignment': {k: copy.deepcopy(original[k]) for k in contract.supervisor.ASSIGNMENT_FIELDS},
                'risk': {'kind': 'existing-semantics', 'hazards': [], 'owners': [], 'reason': 'No production owner changes'},
                'compatibility': None}]}

    def snapshots(self):
        result = []
        for path in (self.legacy, self.database):
            with closing(intake.readonly(path)) as db:
                result.append('\n'.join(db.iterdump()))
        return result

    def test_real_plan_and_result_are_readonly_and_exact_replay(self):
        before = self.snapshots()
        plan = self.prepare()
        self.assertEqual(plan, self.prepare())
        value = reassessment.validate(self.original, plan, self.result(plan))
        self.assertEqual(value['status'], 'proposal-validated')
        self.assertEqual(value['jobs'][0]['execution_profile'], 'luna-edit')
        self.assertFalse(any(value['permissions'].values()))
        self.assertEqual(before, self.snapshots())

    def test_old_grants_and_private_attempt_content_are_not_inherited(self):
        fixtures.FrontierTests.attempt(self)
        old = copy.deepcopy(self.jobs[0])
        old['path_grant']['exact'].append('crates/vizier-core/src/old_owner.rs')
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE jobs SET job_json=? WHERE id=?', (json.dumps(old), old['job_id']))
        self.refresh()
        plan = self.prepare()
        result = self.result(plan)
        self.assertNotIn('old_owner.rs', json.dumps(result))
        self.assertNotIn('never export', json.dumps(plan))
        self.assertEqual(plan['source_scope']['evidence']['spend'][0]['usage']['estimated_usd'], 0.08)

    def test_changed_attempt_and_base_reject_result(self):
        plan = self.prepare()
        result = self.result(plan)
        fixtures.FrontierTests.attempt(self)
        with self.assertRaisesRegex(ValueError, 'scope changed'):
            reassessment.validate(self.original, plan, result)
        self.refresh()
        plan = self.prepare()
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?', ('f' * 40,))
        with self.assertRaises(ValueError):
            reassessment.validate(self.original, plan, self.result(plan))

    def test_active_owner_and_explicit_bounds_fail_closed(self):
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE jobs SET status='leased',worker='owned' WHERE id=?", (self.jobs[0]['job_id'],))
        self.refresh()
        with self.assertRaisesRegex(ValueError, 'active ownership'):
            self.prepare()
        for change in ({'max_proposals': True}, {'approved_by': ''}, {'transfer_plan_digest': 'a' * 64}):
            with self.assertRaises(ValueError):
                reassessment.plan(self.original, {**self.approval, **change})

    def test_partial_and_transitive_lineage_require_checked_partition(self):
        self.refresh([self.jobs[0]['cards'][0]['oracle_id']])
        result = self.prepare()
        self.assertEqual(result['status'], 'partition-required')
        self.assertEqual(len(result['complete_selection']['oracle_ids']), 4)
        # Shared review connects otherwise disjoint jobs; closure must reach the second group.
        with closing(store.connect(self.legacy)) as db, db:
            # The review is a real retained row, not an invented linkage.
            row = dict(db.execute('SELECT * FROM jobs WHERE id=?', (self.jobs[0]['job_id'],)).fetchone())
            row['id'] = 'shared-review'
            row['job_json'] = json.dumps({'cards': []})
            db.execute('INSERT INTO jobs(' + ','.join(row) + ') VALUES(' + ','.join('?' for _ in row) + ')', tuple(row.values()))
            for job in self.jobs:
                db.execute("INSERT INTO card_worksets VALUES(?,?,NULL,?,?,'parked','retained','old','old')",
                           (job['job_id'], 'shared-review', self.base, 'a' * 64))
        with closing(intake.readonly(self.legacy)) as db:
            complete = reassessment.closure(db, [self.jobs[0]['cards'][0]['oracle_id']])
        self.assertEqual(len(complete['oracle_ids']), 8)
        self.assertIn('shared-review', complete['lineage_jobs'])

    def test_oversized_complete_group_is_partition_required_not_truncated(self):
        with closing(store.connect(self.legacy)) as db, db:
            row = json.loads(db.execute('SELECT job_json FROM jobs WHERE id=?', (self.jobs[0]['job_id'],)).fetchone()[0])
            for index in range(20, 37):
                oid = f'30000000-0000-4000-8000-{index:012d}'
                db.execute("INSERT INTO card_identities VALUES(?,?,'unsupported',NULL,'old','old')", (oid, f'Peer {index}'))
                row['cards'].append({'oracle_id': oid})
            db.execute('UPDATE jobs SET job_json=? WHERE id=?', (json.dumps(row), self.jobs[0]['job_id']))
        value = self.prepare()
        self.assertEqual(value['status'], 'partition-required')
        self.assertEqual(len(value['complete_selection']['oracle_ids']), 21)
        self.assertFalse(any(value['permissions'].values()))

    def test_result_binds_plan_and_cannot_change_identity_or_drop_coverage(self):
        plan = self.prepare()
        result = self.result(plan)
        for mutate in (
            lambda r: r.update(plan_digest='a' * 64),
            lambda r: r['proposals'][0]['oracle_ids'].pop(),
            lambda r: r['proposals'][0]['assignment'].update(cards=[]),
            lambda r: r['proposals'].append(copy.deepcopy(r['proposals'][0])),
        ):
            changed = copy.deepcopy(result)
            mutate(changed)
            with self.assertRaises(ValueError):
                contract.proposals(plan, changed, self.repo)

    def test_foreign_card_grants_and_missing_risk_reject(self):
        plan = self.prepare()
        result = self.result(plan)
        changed = copy.deepcopy(result)
        changed['proposals'][0]['assignment']['path_grant']['exact'].append(self.jobs[1]['path_grant']['exact'][0])
        with self.assertRaisesRegex(ValueError, 'path grant exceeds'):
            contract.proposals(plan, changed, self.repo)
        result['proposals'][0]['risk'] = None
        with self.assertRaisesRegex(ValueError, 'risk assessment'):
            contract.proposals(plan, result, self.repo)

    def test_park_refused_and_partition_are_not_successful_assignments(self):
        plan = self.prepare()
        for decision in ('park', 'refused', 'partition-required'):
            result = {**self.result(plan), 'decision': decision, 'proposals': []}
            value = reassessment.validate(self.original, plan, result)
            self.assertEqual(value['status'], decision)
            self.assertEqual(value['jobs'], [])
            self.assertFalse(any(value['permissions'].values()))

    def unsupported(self):
        path = self.repo/'fixtures/cards/sets/TST/audit.json'
        value = json.loads(path.read_text())
        for row in value['cards']:
            row.update(status='unsupported', provisional_route='A', blockers=[{'gap_kind': 'unsupported_syntax',
                'ability_clause': 'missing compiler operation', 'semantic_fragments': ['ability:activated'],
                'likely_primitives': [], 'provisional_route': 'A'}])
        path.write_text(json.dumps(value))
        staging.git(self.repo, 'add', '.')
        staging.git(self.repo, 'commit', '-qm', 'Retain unsupported current audit')
        base = staging.git(self.repo, 'rev-parse', 'HEAD')
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?', (base,))
        self.refresh()

    def compiler(self, plan):
        result = self.result(plan)
        entry = result['proposals'][0]
        assignment = entry['assignment']
        assignment.update(job_kind='compiler-cluster', delivery_scope='engine-local')
        assignment['claims']['semantic'] = ['compiler.example']
        assignment['evidence']['compiler_tests'] = ['vizier-content-magic-compiler::tests::example']
        assignment['evidence']['roundtrip_tests'] = ['vizier-content-magic-compiler::tests::roundtrip']
        path = 'crates/vizier-content-magic-compiler/src/example.rs'
        assignment['path_grant']['exact'].append(path)
        entry['risk'].update(kind='bounded-compiler', owners=[path])
        return result

    def test_unsupported_uses_new_compiler_proposal_not_forged_parsed_status(self):
        self.unsupported()
        plan = self.prepare()
        self.assertTrue(all(c['blockers'] for c in plan['cards']))
        with self.assertRaisesRegex(ValueError, 'unsupported canonical'):
            contract.proposals(plan, self.result(plan), self.repo)
        jobs = contract.proposals(plan, self.compiler(plan), self.repo)
        self.assertEqual(jobs[0]['job_kind'], 'compiler-cluster')
        self.assertEqual(jobs[0]['execution_profile'], 'luna-edit')

    def test_shared_risk_routes_astra_and_schema_paths_require_compatibility(self):
        plan = self.prepare()
        result = self.compiler(plan)
        result['proposals'][0]['risk'].update(kind='shared-foundation', hazards=['shared-foundation'])
        self.assertEqual(contract.proposals(plan, result, self.repo)[0]['execution_profile'], 'astra-implement')
        result['proposals'][0]['assignment']['path_grant']['exact'].append('policy/compatibility-versions.json')
        with self.assertRaisesRegex(ValueError, 'serialized claims'):
            contract.proposals(plan, result, self.repo)

    def test_a_typed_foundation_without_hazards_goes_to_the_foundation_editor(self):
        plan = self.prepare()
        result = self.compiler(plan)
        assignment = result['proposals'][0]['assignment']
        assignment.update(job_kind='typed-foundation', route='B')
        assignment['evidence']['foundation_cases'] = ['foundation.reassessment.example']
        assignment['evidence']['runtime_tests'] = ['vizier-core::tests::example']
        self.assertEqual(contract.proposals(plan, result, self.repo)[0]['execution_profile'], 'sol-foundation-edit')

    def test_serialized_foundation_requires_exact_compatibility_and_astra(self):
        plan = self.prepare()
        result = self.compiler(plan)
        entry = result['proposals'][0]
        assignment = entry['assignment']
        assignment.update(job_kind='typed-foundation', route='B')
        assignment['claims']['serialized_boundaries'] = ['semantic-hash']
        assignment['evidence']['foundation_cases'] = ['foundation.reassessment.example']
        assignment['evidence']['runtime_tests'] = ['vizier-core::tests::example']
        with self.assertRaises(ValueError):
            contract.proposals(plan, result, self.repo)
        entry['compatibility'] = {'strategy': 'unchanged', 'boundaries': ['semantic-hash'],
            'reason': 'Preserve pinned hashes', 'tests': {k: ['vizier-core::tests::example']
                for k in ('hash', 'checkpoint', 'replay', 'compatibility')}}
        jobs = contract.proposals(plan, result, self.repo)
        self.assertEqual(jobs[0]['execution_profile'], 'astra-implement')
        entry['compatibility']['boundaries'] = ['artifact-codec']
        with self.assertRaisesRegex(ValueError, 'match supported serialized'):
            contract.proposals(plan, result, self.repo)

    def test_self_rehashed_foreign_identity_plan_still_fails_current_source_check(self):
        plan = self.prepare()
        plan['cards'][0]['name'] = 'Different card'
        plan['plan_digest'] = contract.checksum(plan)
        with self.assertRaisesRegex(ValueError, 'plan changed'):
            reassessment.validate(self.original, plan, self.result(plan))

    def test_returned_plan_cannot_mutate_shared_authority_policy(self):
        plan = self.prepare()
        plan['permissions']['admission'] = True
        plan['authority']['max_total_paths'] = 1000
        plan['plan_digest'] = contract.checksum(plan)
        self.assertFalse(contract.NO_AUTHORITY['admission'])
        self.assertEqual(contract.AUTHORITY['max_total_paths'], 96)
        with self.assertRaisesRegex(ValueError, 'non-authorizing'):
            contract.parse_plan(plan)


if __name__ == '__main__':
    unittest.main()
