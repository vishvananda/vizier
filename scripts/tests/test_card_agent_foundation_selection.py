import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import card_agent_foundation_selection as selection
import card_agent_provenance as provenance
from test_card_agent_foundation_evidence import repair_job, write_shards, SOLDIER_CASES
from test_card_agent_workflow import card_tools


class FoundationSelectionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.job = repair_job()
        self.shards = write_shards(self.root,self.job)
        self.job['evidence']['foundation_cases'] = []
        self.job['allowed_paths'] = [p.relative_to(self.root).as_posix() for p in self.shards]
        self.job['path_grant']['exact'] = list(self.job['allowed_paths'])
        source = Path(__file__).resolve().parents[2]/'compliance/cases/foundation/03-combat/bear-damages-player.mtg'
        self.case = self.root/'compliance/cases/foundation/03-combat/bear-damages-player.mtg'
        self.case.parent.mkdir(parents=True)
        self.case.write_text(source.read_text())
        self.case.with_suffix('.check').write_text(source.with_suffix('.check').read_text())
        self.card = self.job['cards'][1]
        self.shard = self.shards[1]
        value = json.loads(self.shard.read_text())
        value['foundation_cases'] = []
        self.shard.write_text(json.dumps(value))

    def select(self, *cases):
        return selection.select(self.root,self.job,[self.card['oracle_id'],*cases])

    def test_selection_changes_only_links_and_feeds_existing_promotion(self):
        before = json.loads(self.shard.read_text())
        assignment = copy.deepcopy(self.job)
        result = self.select(*SOLDIER_CASES)
        self.assertEqual(json.loads(self.shard.read_text()),{**before,'foundation_cases':SOLDIER_CASES})
        self.assertEqual(self.job,assignment)
        self.assertIn('unverified',result['verification'])
        self.assertEqual(card_tools.promotion_specs(self.job,self.root)[1],
                         (self.card['oracle_id'],[*SOLDIER_CASES,self.card['case_id']]))

    def test_unassigned_identity_and_missing_grant_fail_without_writes(self):
        before = self.shard.read_bytes()
        with self.assertRaisesRegex(ValueError,'assigned implementation card'):
            selection.select(self.root,self.job,['00000000-0000-4000-8000-000000000000',*SOLDIER_CASES])
        self.job['path_grant']['exact'] = []
        with self.assertRaisesRegex(ValueError,'outside the exact grant'):
            self.select(*SOLDIER_CASES)
        self.assertEqual(self.shard.read_bytes(),before)

    def test_unknown_duplicate_and_unpaired_cases_fail_without_writes(self):
        before = self.shard.read_bytes()
        for cases in ([*SOLDIER_CASES,*SOLDIER_CASES],['foundation.missing.unknown']):
            with self.assertRaises(ValueError):
                self.select(*cases)
        self.case.with_suffix('.check').unlink()
        with self.assertRaisesRegex(ValueError,'regular .check pair'):
            self.select(*SOLDIER_CASES)
        self.assertEqual(self.shard.read_bytes(),before)

    def test_wrong_shard_identity_is_not_rewritten(self):
        value = json.loads(self.shard.read_text())
        value['name'] = 'Unassigned card'
        self.shard.write_text(json.dumps(value))
        with self.assertRaisesRegex(ValueError,'identity differs'):
            self.select(*SOLDIER_CASES)

    def test_symlink_shard_cannot_redirect_helper_write(self):
        saved = self.root/'saved.json'
        self.shard.replace(saved)
        self.shard.symlink_to(saved)
        before = saved.read_bytes()
        with self.assertRaisesRegex(ValueError,'symlinks'):
            self.select(*SOLDIER_CASES)
        self.assertEqual(saved.read_bytes(),before)

    def test_selection_helper_is_bound_to_executor_provenance(self):
        root = Path(__file__).resolve().parents[2]
        captured = provenance.capture(root,'compiler-cluster')
        self.assertEqual(captured['foundation_selection_sha256'],
                         hashlib.sha256((root/'scripts/card_agent_foundation_selection.py').read_bytes()).hexdigest())


if __name__ == '__main__':
    unittest.main()
