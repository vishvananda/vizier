"""Exact-tree acceptance boundaries using real Git, bundles and gate parsers."""

import copy
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
import unittest.mock

import card_agent_baseline as baseline
import card_agent_class_review as class_review
import card_agent_foundation_review as foundation_review
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_reports as reports
from card_agent_fixtures import OPTIMISTIC as fixtures
from card_agent_profiles import lane_receipt
from test_card_agent_class_execution import TemplateRepository


class BatchBasesTests(unittest.TestCase):
    def manifest(self, packet_bases, **declared):
        # A candidate names the base it was built on: its assignment base, or the newer one its review was pinned to.
        return {'packets': [{'job': {'base_ref': 'a'}, 'candidate': {'base_commit': base}} for base in packet_bases], **declared}

    def test_a_uniform_batch_names_one_base_and_a_mixed_one_names_each(self):
        self.assertEqual(handoff.batch_bases(self.manifest(['a', 'a'], base='a')), ['a'])
        self.assertEqual(handoff.batch_bases(self.manifest(['b', 'a', 'a'], bases=['a', 'b'])), ['a', 'b'])

    def test_the_declaration_must_be_exactly_the_packets_bases(self):
        for manifest in (self.manifest(['a', 'b'], base='a'), self.manifest(['a'], bases=['a']),
                         self.manifest(['a', 'b'], bases=['b', 'a']), self.manifest(['a', 'b'], bases=['a', 'b', 'c']),
                         self.manifest(['a', 'b'], base='a', bases=['a', 'b']), self.manifest(['a', 'b'])):
            with self.subTest(manifest=manifest), self.assertRaisesRegex(ValueError, "candidates' bases"):
                handoff.batch_bases(manifest)


class ValidatedHandoff:
    """Freeze, seal and validate one reviewed packet into a handoff the proof can check."""

    def validate_handoff(self, identity, root):
        merge = root / 'merge'
        self.batch = staging.freeze(self.db, [identity], self.base, merge)
        prepared = staging.prepare(self.db, self.batch)
        manifest = json.loads(Path(prepared['packet']).read_text())
        receipt = staging.seal(self.db, self.batch, {
            'target': staging.git(merge, 'rev-parse', 'HEAD'),
            'manifest_digest': staging.digest(manifest), 'obligations': manifest['obligations'],
            'resolutions': {}, 'remaining_duplication': []})
        self.validate_receipt(receipt, root)

    def validate_receipt(self, receipt, root):
        """Record `self.batch`'s sealed `receipt` as validated, with retained logs and a passing exact-tree gate."""
        receipt['proposal_commit'] = receipt['commit']
        self.log = root / 'check.log'
        self.log.write_text('completed successfully\n')
        receipt['normalization'] = [{'command': ['trusted-normalization'],
            'log': reports.describe(self.log), 'commit': receipt['commit']} for _ in range(3)]
        self.gate = root / 'gate.json'
        self.gate.write_text(json.dumps({'schema_version': 1, 'lane': 'required',
            'verification_lane': 'production-integration', 'failures': [], 'failed_stage': None,
            'worktree_changed': False, 'budgets_enforced': True,
            'git': {'commit': receipt['commit']},
            'stages': [{'name': name, 'result_code': 0} for name in sorted(baseline.STAGES)]}))
        receipt['validation'] = {'commit': receipt['commit'], 'tree': receipt['tree'],
            'checks': [{'command': ['focused'], 'log': reports.describe(self.log)}
                       for _ in range(len(receipt['manifest']['packets']) + 2)] + [
                {'command': ['scripts/verify.sh', '--report', str(self.gate)], 'log': reports.describe(self.log)}],
            'gate': reports.describe(self.gate),
            'gate_proof': baseline.gate_proof(self.repo, receipt['commit'], self.gate)}
        receipt['status'] = 'validated-consolidation'
        self.receipt = receipt
        self.save()

    def save(self, rebind_validation=False):
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",
                       (json.dumps(self.receipt), self.batch))
            value = {'batch': self.batch, 'receipt_digest': staging.digest(self.receipt)}
            prior = db.execute("SELECT 1 FROM history WHERE kind='combined-validation-passed'").fetchone()
            if prior:
                db.execute("UPDATE history SET payload=? WHERE kind='combined-validation-passed'",
                           (json.dumps(value),))
            else:
                staging.record(db, 'combined-validation-passed', value)

    def prove(self):
        return handoff.proof(self.db, self.batch, self.repo, self.base)

    def edit_history(self, kind, change):
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute('SELECT id,payload FROM history WHERE kind=? ORDER BY id DESC', (kind,)).fetchone()
            value = json.loads(row['payload'])
            change(value)
            db.execute('UPDATE history SET payload=? WHERE id=?', (json.dumps(value), row['id']))


class HandoffTests(ValidatedHandoff, unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.OptimisticTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        self.repo, self.db, self.base = f.repo, f.db, f.base
        job = f.job()
        staging.admit(self.db, job)
        self.candidate = f.candidate(job, 'implemented\n')
        self.validate_handoff(job['job_id'], f.root)

    def test_native_review_evidence_is_refused_for_a_packet_without_template_generation(self):
        native = class_review.execution()
        self.edit_history('packet-reviewed', lambda value: value['review'].update(execution=native))
        with self.assertRaisesRegex(ValueError, 'without template_generation'):
            self.prove()

    def test_no_model_foundation_evidence_is_refused_for_a_packet_its_role_did_not_edit(self):
        native = foundation_review.execution()
        self.edit_history('packet-reviewed', lambda value: value['review'].update(execution=native))
        with self.assertRaisesRegex(ValueError, 'foundation role did not edit'):
            self.prove()

    def test_history_outside_the_batch_does_not_count_against_its_bound(self):
        # Batch 777f82e3 blocked on 2026-09-24 once the staging database passed 10,000 events, nearly all
        # of them dispatcher rows about other packets.
        expected = self.prove()
        with closing(staging.connect(self.db)) as db, db:
            db.executemany('INSERT INTO history(at,kind,payload) VALUES(0,?,?)',
                           [('editor-dispatch-completed', json.dumps({'token': f'other-{number}'}))
                            for number in range(10001)])
        self.assertEqual(self.prove(), expected)
        with closing(staging.connect(self.db)) as db:
            own = db.execute('SELECT COUNT(*) FROM history WHERE instr(payload, ?) > 0',
                             (json.dumps(self.batch),)).fetchone()[0]
        with unittest.mock.patch.object(handoff, 'MAX_HISTORY_ROWS', own - 1), \
                self.assertRaisesRegex(ValueError, 'exceeds bounded verification capacity'):
            self.prove()

    def in_turn(self):
        """What the integrator's turn reads for the same batch (card_agent_integrator_preflight.context)."""
        with closing(staging.connect(self.db)) as db:
            return handoff.candidate_proofs(db, self.batch, self.receipt['manifest'], self.repo)

    def test_the_turn_runs_the_handoffs_candidate_proof_and_refuses_what_it_refuses(self):
        # Batch edd316af passed every in-turn check and then failed this proof three times after its turn.
        self.assertEqual(self.in_turn(), [(self.receipt['manifest']['packets'][0]['job']['job_id'], None)])
        bundle = Path(self.candidate['bundle'])
        original = bundle.read_bytes()

        def tamper_bundle():
            bundle.write_bytes(original + b'tampered')

        with closing(staging.connect(self.db)) as db:
            reviewed = db.execute("SELECT id,payload FROM history WHERE kind='packet-reviewed'").fetchone()

        def wrong_role():
            self.edit_history('packet-reviewed', lambda value: value['review']['execution'].update(profile='luna-edit'))

        for change in (tamper_bundle, wrong_role):
            with self.subTest(change=change.__name__):
                change()
                with self.assertRaises(ValueError) as refused:
                    self.prove()
                (_, message), = self.in_turn()
                self.assertEqual(message, str(refused.exception))
                self.assertNotIsInstance(refused.exception, handoff.ProposalRefused)   # no tree change repairs it
                bundle.write_bytes(original)
                with closing(staging.connect(self.db)) as db, db:
                    db.execute('UPDATE history SET payload=? WHERE id=?', (reviewed['payload'], reviewed['id']))
        self.assertEqual(self.prove()['status'], 'accepted-handoff')

    def test_a_refused_proposal_report_is_the_integrators_to_repair(self):
        self.receipt['review']['remaining_duplication'] = ['a second copy of the helper']
        self.save()
        with self.assertRaisesRegex(handoff.ProposalRefused, 'original obligations'):
            self.prove()

    def test_valid_handoff_is_read_only_and_not_publication(self):
        before = self.db.read_bytes()
        refs = staging.git(self.repo, 'show-ref')
        result = self.prove()
        self.assertEqual(result['status'], 'accepted-handoff')
        self.assertFalse(result['publishable'])
        self.assertEqual(result['commit'], self.receipt['commit'])
        self.assertEqual(result['candidate_lineage'][0]['commit'], self.candidate['commit'])
        self.assertEqual(before, self.db.read_bytes())
        self.assertEqual(refs, staging.git(self.repo, 'show-ref'))

    def test_reviewable_editor_draft_is_retained_packet_lineage(self):
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute(
                "SELECT id,payload FROM history WHERE kind='candidate-retained'"
            ).fetchone()
            retained = json.loads(row['payload'])
            escalated = {
                'job_id': retained['job_id'],
                'draft': {
                    'decision': 'needs_review',
                    'reason': 'The reviewer must finish the retained draft.',
                    'attempt': '/retained/editor-attempt',
                    'checkpoint_sha256': 'a' * 64,
                },
                'candidate_digest': retained['digest'],
                'verification': 'unverified',
            }
            db.execute(
                "UPDATE history SET kind='editor-escalated-to-review',payload=? WHERE id=?",
                (json.dumps(escalated), row['id']),
            )
        self.assertEqual(self.prove()['status'], 'accepted-handoff')

        with closing(staging.connect(self.db)) as db, db:
            row = db.execute(
                "SELECT id,payload FROM history WHERE kind='editor-escalated-to-review'"
            ).fetchone()
            escalated = json.loads(row['payload'])
            escalated['candidate_digest'] = '0' * 64
            db.execute('UPDATE history SET payload=? WHERE id=?',
                       (json.dumps(escalated), row['id']))
        with self.assertRaisesRegex(ValueError, 'editor-escalated-to-review'):
            self.prove()

    def test_a_review_successor_is_proven_by_its_supersession_not_by_an_editor(self):
        """`supersede` carries a failed review's draft to a successor: no editor ever retains its seed."""
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute("SELECT id,payload FROM history WHERE kind='candidate-retained'").fetchone()
            retained = json.loads(row['payload'])
            admitted = db.execute("SELECT id FROM history WHERE kind='admitted' AND "
                                  "json_extract(payload,'$.job_id')=?", (retained['job_id'],)).fetchone()[0]
            db.execute('DELETE FROM history WHERE id=?', (row['id'],))
        with self.assertRaisesRegex(ValueError, 'review packet-superseded'):
            self.prove()
        superseded = {'predecessor': retained['job_id'] + '-v0', 'successor': retained['job_id'],
                      'review_base': 'a' * 40, 'candidate_digest': retained['digest']}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("INSERT INTO history(id,at,kind,payload) VALUES(?,0,'packet-superseded',?)",
                       (admitted - 1, json.dumps(superseded)))
        self.assertEqual(self.prove()['status'], 'accepted-handoff')
        for change in ({'candidate_digest': '0' * 64}, {'successor': 'somebody-else'}):
            with closing(staging.connect(self.db)) as db, db:
                db.execute('UPDATE history SET payload=? WHERE id=?',
                           (json.dumps({**superseded, **change}), admitted - 1))
            with self.assertRaisesRegex(ValueError, 'review packet-superseded'):
                self.prove()

    def test_moved_main_requires_reconciliation(self):
        with self.assertRaisesRegex(ValueError, 'main moved'):
            handoff.proof(self.db, self.batch, self.repo, self.receipt['commit'])

    def test_bundle_and_log_tampering_rejected(self):
        bundle = Path(self.candidate['bundle'])
        original = bundle.read_bytes()
        bundle.write_bytes(original + b'tampered')
        with self.assertRaisesRegex(ValueError, 'bundle digest'):
            self.prove()
        bundle.write_bytes(original)
        self.log.write_text('different evidence')
        with self.assertRaisesRegex(ValueError, 'evidence digest'):
            self.prove()

    def test_missing_history_and_changed_packet_rejected(self):
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='consolidation-sealed'")
        with self.assertRaisesRegex(ValueError, 'consolidation-sealed'):
            self.prove()

    def test_packet_digest_is_checked_against_original(self):
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET digest=?", ('0' * 64,))
        with self.assertRaisesRegex(ValueError, 'assignment'):
            self.prove()

    def test_failing_production_gate_rejected_even_with_rebound_artifact(self):
        gate = json.loads(self.gate.read_text())
        gate['stages'][0]['result_code'] = 1
        self.gate.write_text(json.dumps(gate))
        self.receipt['validation']['gate'] = reports.describe(self.gate)
        self.save(rebind_validation=True)
        with self.assertRaisesRegex(ValueError, 'complete passing'):
            self.prove()

    def test_same_tree_descendant_does_not_reuse_an_earlier_gate(self):
        staging.git(self.repo, 'checkout', '--detach', self.receipt['commit'])
        staging.git(self.repo, 'commit', '--allow-empty', '-qm', 'Post-gate commit')
        final = staging.git(self.repo, 'rev-parse', 'HEAD')
        self.receipt['commit'] = final
        self.receipt['normalization'][-1]['commit'] = final
        self.receipt['validation']['commit'] = final
        self.receipt['validation']['gate_proof'] = baseline.gate_proof(self.repo, final, self.gate)
        self.save(rebind_validation=True)
        with self.assertRaisesRegex(ValueError, 'exact final commit'):
            self.prove()

    def test_wrong_packet_review_model_rejected(self):
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute("SELECT id,payload FROM history WHERE kind='packet-reviewed'").fetchone()
            value = json.loads(row['payload'])
            value['review']['execution']['profile'] = 'luna-edit'
            db.execute('UPDATE history SET payload=? WHERE id=?', (json.dumps(value), row['id']))
        with self.assertRaisesRegex(ValueError, 'wrong role'):
            self.prove()

    def test_packet_review_must_finish_the_packet(self):
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute("SELECT id,payload FROM history WHERE kind='packet-reviewed'").fetchone()
            value = json.loads(row['payload'])
            value['review']['result']['decision'] = 'needs_review'
            db.execute('UPDATE history SET payload=? WHERE id=?', (json.dumps(value), row['id']))
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            self.prove()

    def test_stale_exact_tree_rejected(self):
        self.receipt['tree'] = '0' * 40
        self.save()
        with self.assertRaisesRegex(ValueError, 'final tree'):
            self.prove()

    def test_exact_grant_dependencies_fail_before_candidate_admission(self):
        changed = copy.deepcopy(self.receipt['manifest']['packets'][0])
        changed['job']['dependencies'] = ['parent-job']
        with self.assertRaisesRegex(ValueError, 'unresolved dependencies'):
            handoff.packet_proof(None, [], changed, self.receipt['manifest'], self.repo,
                                 self.receipt['proposal_commit'])

    def test_normalization_cannot_end_on_another_commit(self):
        self.receipt['normalization'][-1]['commit'] = self.base
        self.save(rebind_validation=True)
        with self.assertRaisesRegex(ValueError, 'ancestry'):
            self.prove()

    def test_missing_log_and_legacy_database_rejected(self):
        self.log.unlink()
        with self.assertRaisesRegex(ValueError, 'missing retained evidence'):
            self.prove()
        legacy = self.fixture.root / 'legacy.sqlite'
        with closing(sqlite3.connect(legacy)) as db, db:
            db.execute('CREATE TABLE jobs(id TEXT)')
        before = legacy.read_bytes()
        with self.assertRaisesRegex(ValueError, 'isolated staging'):
            handoff.proof(legacy, self.batch, self.repo, self.base)
        self.assertEqual(before, legacy.read_bytes())



class TemplateHandoffTests(ValidatedHandoff, unittest.TestCase):
    """A template packet is accepted on native review evidence the proof repeats from Git."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.fixture = TemplateRepository(self.root)
        self.repo, self.base, self.job = self.fixture.repo, self.fixture.base, self.fixture.job
        self.db = self.root / 'staging.sqlite'
        staging.initialize(self.db, self.repo, self.base, 4)
        staging.admit(self.db, self.job)

    def native(self, candidate=None):
        self.candidate = candidate or self.fixture.candidate()
        staging.candidate(self.db, self.job['job_id'], self.candidate)
        self.assertEqual(execution.run_packet_review(self.db, self.job['job_id'], self.root / 'review')['status'],
                         'reviewed')
        self.validate_handoff(self.job['job_id'], self.root)

    def model(self, candidate):
        """Review a template candidate the way a model reviewer did before the native check."""
        self.candidate = {**candidate, 'execution': lane_receipt('opus-packet-review')}
        staging.candidate(self.db, self.job['job_id'], candidate)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='reviewing' WHERE id=?", (self.job['job_id'],))
            staging.record(db, 'packet-review-started', {'job_id': self.job['job_id'],
                                                         'implementation_digest': staging.digest(candidate)})
        staging.reviewed_candidate(self.db, self.job['job_id'], candidate, self.candidate, {
            'contract': 'card-packet-review-v1', 'job_id': self.job['job_id'],
            'implementation_digest': staging.digest(candidate), 'reviewed_digest': staging.digest(self.candidate),
            'result': {'decision': 'completed'}, 'execution': self.candidate['execution']})
        self.validate_handoff(self.job['job_id'], self.root)

    def test_native_review_is_accepted_for_a_template_packet(self):
        self.native()
        result = self.prove()
        self.assertEqual(result['status'], 'accepted-handoff')
        self.assertEqual(result['candidate_lineage'][0]['commit'], self.candidate['commit'])

    def test_a_template_packet_without_its_review_is_rejected(self):
        self.native()
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='packet-reviewed'")
        with self.assertRaisesRegex(ValueError, 'lacks one exact'):
            self.prove()

    def test_native_evidence_must_match_a_fresh_review(self):
        self.native()
        self.edit_history('packet-reviewed', lambda value: value['review']['template_review'].update(
            support_records={next(iter(value['review']['template_review']['support_records'])): '0' * 64}))
        with self.assertRaisesRegex(ValueError, 'fresh review'):
            self.prove()

    def test_native_evidence_needs_its_native_start(self):
        self.native()
        self.edit_history('packet-review-started', lambda value: value.pop('mode'))
        with self.assertRaisesRegex(ValueError, 'native review start'):
            self.prove()

    def test_native_evidence_needs_the_editors_retained_declaration(self):
        self.native()
        state = Path(self.candidate['bundle']).parent / 'state.json'
        state.write_text(json.dumps({**json.loads(state.read_text()), 'generated_without_model': False}))
        with self.assertRaisesRegex(ValueError, 'generated-without-model'):
            self.prove()

    def test_a_model_reviewed_template_packet_still_carries_its_exact_outputs(self):
        """Template packets a model reviewed before this check existed stay acceptable, on their bytes."""
        self.model(self.fixture.candidate())
        self.assertEqual(self.prove()['status'], 'accepted-handoff')

    def test_a_template_candidate_off_its_descriptor_is_rejected_whoever_reviewed_it(self):
        generated = next(iter(self.fixture.generated[self.job['cards'][0]['oracle_id']]['files']))
        self.model(self.fixture.candidate(lambda f: f.write(generated, 'edited\n')))
        with self.assertRaisesRegex(ValueError, 'assigned content'):
            self.prove()


if __name__ == '__main__':
    unittest.main()
