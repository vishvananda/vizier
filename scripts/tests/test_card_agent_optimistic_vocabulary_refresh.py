import copy
import json
from pathlib import Path
import tempfile
import subprocess
import unittest
from unittest.mock import patch

import card_agent_optimistic_vocabulary_refresh as refresh
import card_agent_reports as reports


class RefreshTests(unittest.TestCase):
    def setUp(self):
        directory=tempfile.TemporaryDirectory(); self.addCleanup(directory.cleanup)
        self.root=Path(directory.name)
        self.baseline={'schema':1,'hash_domains':{},'cases':[
            {'cluster':'test','card':f'Card {i}','case':f'compliance/cases/test-{i}.mtg',
             'command_trace_hash':'a'*64,'event_chain_hash':'c'*64}
            for i in range(24)]}
        self.index={'contract':'card-vocabulary-offline-trace-v1','cases':copy.deepcopy(self.baseline['cases'])}
        for row in self.index['cases']:
            row.update(state_hash='d'*64,event_chain_hash='e'*64)
        self.path=self.root/'trace-index.json'
        self.authority={'plan':{'evidence':{'source':{'source':str(self.root),'base_commit':'base','source_commit':'source'}}}}
        self.save()
        self.blob=patch.object(refresh.legacy,'blob',return_value=json.dumps(self.baseline).encode())
        self.blob.start();self.addCleanup(self.blob.stop)

    def save(self):
        self.path.write_text(json.dumps(self.index))
        self.authority['plan']['evidence']['trace_index']=reports.describe(self.path)

    def test_only_proven_event_hashes_change(self):
        encoded,record=refresh.expected(self.authority)
        result=json.loads(encoded)
        self.assertEqual(record['case_count'],24)
        for before,after in zip(self.baseline['cases'],result['cases']):
            self.assertEqual(after,{**before,'event_chain_hash':'e'*64})
        self.assertEqual(result['hash_domains'],self.baseline['hash_domains'])

    def test_changed_commands_and_missing_cases_rejected(self):
        self.index['cases'][0]['command_trace_hash']='f'*64; self.save()
        with self.assertRaisesRegex(ValueError,'identity or commands'):refresh.expected(self.authority)
        self.index['cases'].pop(); self.save()
        with self.assertRaisesRegex(ValueError,'complete source'):refresh.expected(self.authority)

    def test_changed_source_baseline_rejected(self):
        with patch.object(refresh.legacy,'blob',side_effect=[b'original',b'changed']):
            with self.assertRaisesRegex(ValueError,'original characterization'):refresh.expected(self.authority)

    def test_trace_tampering_rejected(self):
        self.path.write_text('{}')
        with self.assertRaises(ValueError):refresh.expected(self.authority)

    def test_normalization_and_final_tree_are_bound_to_host_authority(self):
        self.blob.stop()
        repo=self.root/'repo'; repo.mkdir()
        def git(*args):
            return subprocess.check_output(['git','-C',str(repo),*args],text=True,stderr=subprocess.DEVNULL).strip()
        git('init'); git('config','user.email','test@example.com');git('config','user.name','Test')
        baseline=repo/refresh.legacy.BASELINE;baseline.parent.mkdir(parents=True)
        baseline.write_text(json.dumps(self.baseline))
        git('add','.');git('commit','-m','Base')
        base=git('rev-parse','HEAD')
        source=self.authority['plan']['evidence']['source']
        source.update(source=str(repo),base_commit=base,source_commit=base,proposal_commit=base,
                      normalization=[{'command':['publication'],'commit':base},{'command':['inventory'],'commit':base}])
        receipt={'commit':base,'manifest':{'target':base}}
        output=self.root/'output';output.mkdir()
        with patch.object(refresh.admission,'resolve',return_value=self.authority):
            refresh.normalize('db','batch',receipt,repo,output,self.authority)
            refresh.verify('db','batch',receipt,repo)
            self.assertEqual(git('diff','--name-only',base,receipt['commit']),refresh.legacy.BASELINE)
            (repo/'unrelated').write_text('extra change')
            git('add','.');git('commit','-m','Unrelated')
            receipt['commit']=git('rev-parse','HEAD')
            with self.assertRaisesRegex(ValueError,'final vocabulary tree'):
                refresh.verify('db','batch',receipt,repo)
        with patch.object(refresh.admission,'resolve',return_value=None):
            with self.assertRaisesRegex(ValueError,'host-resolved authority'):
                refresh.verify('db','batch',receipt,repo)

    def test_the_preparations_artifact_stages_are_the_executors_for_its_proposal(self):
        """A preparation on the fallback path ran three artifact stages, its bench board refresh second; a fixed
        count of two refused it (2026-10-19). Any other third stage is still refused."""
        self.blob.stop()
        repo=self.root/'repo'; repo.mkdir()
        def git(*args):
            return subprocess.check_output(['git','-C',str(repo),*args],text=True,stderr=subprocess.DEVNULL).strip()
        git('init'); git('config','user.email','test@example.com');git('config','user.name','Test')
        baseline=repo/refresh.legacy.BASELINE;baseline.parent.mkdir(parents=True)
        baseline.write_text(json.dumps(self.baseline))
        (repo/'scripts').mkdir();(repo/'scripts/bench_board_keys.py').write_text('')
        (repo/'fixtures/bench').mkdir(parents=True);(repo/'fixtures/bench/board-keys.txt').write_text('')
        git('add','.');git('commit','-m','Base')
        base=git('rev-parse','HEAD')
        source=self.authority['plan']['evidence']['source']
        publication={'command':['scripts/update-publication-artifacts.sh'],'commit':base}
        bench={'command':['python3','scripts/bench_board_keys.py','--base',base],'commit':base}
        inventory={'command':['python3','scripts/card_agent_test_inventory.py','inventory.json'],'commit':base}
        cases={'fallback':([publication,bench,inventory],None),
               'without its refresh':([publication,inventory],'2 stages where this tree takes 3'),
               'another third stage':([publication,{**bench,'command':['python3','scripts/other.py']},inventory],
                                      'bench board refresh must be exactly')}
        for name,(normalization,refusal) in cases.items():
            with self.subTest(name):
                git('reset','-q','--hard',base)
                source.update(source=str(repo),base_commit=base,source_commit=base,proposal_commit=base,
                              normalization=normalization)
                receipt={'commit':base,'manifest':{'target':base,'packets':[]}}
                output=self.root/('output-'+name.replace(' ','-'));output.mkdir()
                encoded,record=refresh.expected(self.authority)
                if refusal is None:
                    refresh.apply_refresh(receipt,repo,output,self.authority,encoded,record)
                    self.assertEqual(receipt['normalization'][:3],normalization)
                    refresh.verify_refresh(receipt,repo,self.authority,encoded,record)
                else:
                    with self.assertRaisesRegex(ValueError,'exact prepared proposal: .*'+refusal):
                        refresh.apply_refresh(receipt,repo,output,self.authority,encoded,record)


if __name__=='__main__':unittest.main()
