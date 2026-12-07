import copy
import unittest
from unittest.mock import patch

import card_agent_optimistic_systemd as systemd


class SystemdIdentityTests(unittest.TestCase):
    def setUp(self):
        self.unit='vizier-optimistic-editor-'+'a'*32+'.service'
        self.argv=['/usr/bin/python3','/retained/worker.py','--database','/retained/db','worker','a'*32]
        self.entry=[self.argv[0],self.argv,False,0,0,0,0,0,0,0]
        self.intent={'token':'a'*32,'unit':self.unit,'argv':self.argv}
        self.owned={'unit':self.unit,'invocation_id':'b'*32,'control_group':'/user.slice/'+self.unit,
                    'executable':{'path':self.argv[0],'argv':self.argv},'exec_start':'{ pid=123; start_time=before; }'}
        self.properties={'Id':self.unit,'LoadState':'loaded','MainPID':'0','ControlPID':'0',
            'InvocationID':'b'*32,'ControlGroup':self.owned['control_group'],'ExecStart':'{ pid=123; stop_time=after; status=9; }',
            'KillMode':'control-group','Delegate':'no','Type':'exec','Restart':'no','ActiveState':'failed','SubState':'failed'}

    def parse(self,entry,unit=None):
        with patch.object(systemd,'bus',side_effect=[{'type':'o','data':['/org/freedesktop/systemd1/unit/name']},
                                                   {'type':'a(sasbttttuii)','data':[entry]}]):
            return systemd.stable_exec_start(unit or self.unit)

    def test_generated_implementation_and_review_units_are_accepted(self):
        for role in ('implement', 'review'):
            unit='vizier-optimistic-'+role+'-'+'a'*32+'.service'
            self.assertEqual(self.parse(self.entry,unit),
                             {'path':self.argv[0],'argv':self.argv})
        with self.assertRaisesRegex(ValueError,'worker unit'):
            self.parse(self.entry,'vizier-optimistic-integrator-'+'a'*32+'.service')

    def test_recovery_requires_the_unit_for_the_recorded_role(self):
        intent={**self.intent,'role':'review',
                'unit':'vizier-optimistic-review-'+'a'*32+'.service'}
        owned={**self.owned,'unit':intent['unit']}
        properties={**self.properties,'Id':intent['unit']}
        with patch.object(systemd,'properties',return_value=properties), \
             patch.object(systemd,'stable_exec_start',return_value=owned['executable']):
            self.assertEqual(systemd.recovery_identity(intent,owned)['Id'],intent['unit'])
        intent['unit']='vizier-optimistic-implement-'+'a'*32+'.service'
        with self.assertRaisesRegex(ValueError,'identity changed'):
            systemd.recovery_identity(intent,owned)

    def test_structured_runtime_fields_can_change_without_identity_change(self):
        expected=self.parse(self.entry)
        terminal=copy.deepcopy(self.entry)
        terminal[3:]=[100,110,120,130,1234,2,9]
        self.assertEqual(self.parse(terminal),expected)

    def test_changed_argv_is_not_hidden_by_identical_raw_audit(self):
        with patch.object(systemd,'properties',return_value=self.properties), \
             patch.object(systemd,'stable_exec_start',return_value={'path':self.argv[0],'argv':['different']}):
            with self.assertRaisesRegex(ValueError,'argv'):
                systemd.recovery_identity(self.intent,self.owned)

    def test_terminal_raw_changes_and_cleared_controlgroup_are_allowed(self):
        self.properties['ControlGroup']=''
        with patch.object(systemd,'properties',return_value=self.properties), \
             patch.object(systemd,'stable_exec_start',return_value=self.owned['executable']):
            value=systemd.recovery_identity(self.intent,self.owned)
        self.assertNotIn('ExecStart',value)
        self.assertEqual(value['ControlGroup'],'')

    def test_missing_unit_restarted_invocation_and_live_state_rejected(self):
        for key,value in [('LoadState','not-found'),('InvocationID','c'*32),('ActiveState','active'),
                          ('MainPID','123'),('Restart','always'),('Delegate','yes'),('ControlGroup','/other')]:
            with patch.object(systemd,'properties',return_value={**self.properties,key:value}):
                with self.assertRaisesRegex(ValueError,'terminal'):
                    systemd.recovery_identity(self.intent,self.owned)

    def test_malformed_structured_command_fails_closed(self):
        for entry in ([],['/bin/sh'],[self.argv[0],self.argv,True,0,0,0,0,0,0,0]):
            with self.assertRaisesRegex(ValueError,'malformed'):
                self.parse(entry)
