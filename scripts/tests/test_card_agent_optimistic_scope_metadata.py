import copy
import json
from pathlib import Path
import tempfile
import unittest
import card_agent_optimistic_scope_metadata as metadata
import card_agent_optimistic_scope as scope
from test_card_agent_foundation_evidence import repair_job, write_shards


class ScopeMetadataTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup)
        self.root=Path(self.tmp.name).resolve();job=repair_job()
        self.shards=write_shards(self.root,job);self.card=job['cards'][1]
        job['path_grant']['exact']=[p.relative_to(self.root).as_posix() for p in self.shards]
        self.manifest={'packets':[{'job':job}]}
        self.path=self.root/(str(Path(self.card['case_path']).with_suffix(''))+'-negative.mtg')
        identity='set.FEM.'+self.path.stem
        original=self.root/self.card['case_path']
        self.path.write_text(original.read_text().replace(self.card['case_id'],identity))
        repo=Path(__file__).resolve().parents[2]
        self.path.with_suffix('.check').write_bytes((repo/Path(self.card['case_path']).with_suffix('.check')).read_bytes())
        cases=[{'oracle_id':self.card['oracle_id'],'case_id':identity,
                'path':self.path.relative_to(self.root).as_posix(),'obligation':'Additional negative witness'}]
        paths=scope.check_additions(self.manifest,cases)
        self.manifest[scope.KEY]={'cases':cases,'paths':paths}

    def test_additive_link_preserves_status_and_all_other_fields(self):
        before=json.loads(self.shards[1].read_text());original=copy.deepcopy(self.manifest)
        result=metadata.link_witnesses(self.root,self.manifest)
        after=json.loads(self.shards[1].read_text())
        self.assertEqual(after,{**before,'set_cases':[self.manifest[scope.KEY]['cases'][0]['case_id']]})
        self.assertFalse(result[0]['test_acceptance']);self.assertEqual(self.manifest,original)
        metadata.link_witnesses(self.root,self.manifest)
        self.assertEqual(json.loads(self.shards[1].read_text()),after)

    def test_missing_pair_or_wrong_identity_fail_without_writes(self):
        before=self.shards[1].read_bytes()
        self.path.write_text(self.path.read_text().replace(self.manifest[scope.KEY]['cases'][0]['case_id'],'wrong.identity'))
        with self.assertRaisesRegex(ValueError,'fixture identity'):metadata.link_witnesses(self.root,self.manifest)
        self.assertEqual(before,self.shards[1].read_bytes())
        self.path.with_suffix('.check').unlink()
        with self.assertRaisesRegex(ValueError,'regular files'):metadata.link_witnesses(self.root,self.manifest)

    def test_missing_original_grant_rejected(self):
        self.manifest['packets'][0]['job']['path_grant']['exact']=[]
        with self.assertRaisesRegex(ValueError,'original grant'):metadata.link_witnesses(self.root,self.manifest)

    def test_symlink_cannot_redirect_shard_write(self):
        shard=self.shards[1];saved=self.root/'saved.json';shard.rename(saved);shard.symlink_to(saved)
        before=saved.read_bytes()
        with self.assertRaisesRegex(ValueError,'symlinks'):metadata.link_witnesses(self.root,self.manifest)
        self.assertEqual(saved.read_bytes(),before)

    def test_amended_normalization_binds_manifest_before_publication(self):
        import types
        from unittest.mock import patch
        import card_agent_optimistic_execution as execution
        epoch=types.SimpleNamespace(publication_command=lambda:('publication',),test_inventory_command=lambda *args:('inventory',))
        directory=self.root/'normalization';directory.mkdir()
        with patch.object(execution,'module',return_value=epoch):
            commands=execution.artifact_normalization_commands({'manifest':self.manifest},directory)
            self.assertIn('card_agent_optimistic_scope_metadata.py',commands[0][1])
            self.assertEqual(commands[0][-1],metadata.staging.digest(self.manifest))
            self.assertEqual(commands[1],('inventory',))
            (directory/'scope-normalization-manifest.json').write_text('{}')
            with self.assertRaisesRegex(ValueError,'manifest changed'):
                execution.artifact_normalization_commands({'manifest':self.manifest},directory)

    def test_altered_scope_paths_rejected(self):
        self.manifest[scope.KEY]['paths']=[]
        with self.assertRaisesRegex(ValueError,'sealed amendment'):metadata.link_witnesses(self.root,self.manifest)

    def test_conditional_preparation_links_witnesses_first_and_keeps_the_exact_target(self):
        from contextlib import redirect_stdout
        import io
        from unittest.mock import patch
        import card_agent_publication_prepare as preparation
        self.manifest['target'] = 'a' * 40
        manifest = self.root / 'manifest.json'
        manifest.write_text(json.dumps(self.manifest))
        report = self.root.parent / 'preparation.json'
        def prepare(root, target, output):
            self.assertEqual((root, target, output), (self.root, self.manifest['target'], report))
            linked = json.loads(self.shards[1].read_text())['set_cases']
            self.assertIn(self.manifest[scope.KEY]['cases'][0]['case_id'], linked)
            return {'validation_credit': False}
        with patch.object(metadata.Path, 'cwd', return_value=self.root), \
                patch.object(preparation, 'prepare', side_effect=prepare) as run, \
                patch.object(metadata, 'bounded_run', side_effect=AssertionError('full publication ran')), \
                redirect_stdout(io.StringIO()):
            metadata.main(['--manifest', str(manifest), '--manifest-digest', metadata.staging.digest(self.manifest),
                           '--base', self.manifest['target'], '--report', str(report)])
        self.assertEqual(run.call_count, 1)

    def test_wrong_preparation_target_fails_before_linking_any_witness(self):
        from unittest.mock import patch
        self.manifest['target'] = 'a' * 40
        manifest = self.root / 'manifest.json'
        manifest.write_text(json.dumps(self.manifest))
        with patch.object(metadata, 'link_witnesses', side_effect=AssertionError('witness was changed')):
            with self.assertRaisesRegex(ValueError, 'base differs'):
                metadata.main(['--manifest', str(manifest), '--manifest-digest', metadata.staging.digest(self.manifest),
                               '--base', 'b' * 40, '--report', str(self.root.parent / 'preparation.json')])

if __name__=='__main__':unittest.main()
