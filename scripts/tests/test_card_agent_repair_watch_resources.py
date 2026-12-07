import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_repair_watch as watch
import card_agent_repair_watch_resources as resources
import card_agent_repair_watch_store as store


class SupervisorResourcesTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.db = store.connect(self.root/'repair.sqlite')
        self.addCleanup(self.db.close)
        self.config = {'ssh':'ralph', 'database':'/legacy.sqlite',
                       'fleet':{'worktree':'/workflow','executor_commit':'a'*40}}

    @staticmethod
    def transport(config, operation, value):
        if operation == 'reserve':
            return {'status':'reserved','reservation':{
                'token':value['token'],'owner':value['owner'],'authority':'authority',
                'resources':{'model':1,'astra':1},'background':False}}
        return {'status':'released','receipt':{
            k:value[k] for k in ('token','owner','quiescence')}}

    def acquire(self):
        with patch.object(resources,'invoke',side_effect=self.transport):
            return resources.acquire(self.db,self.config,self.root)

    def test_configuration_is_explicit_and_pinned(self):
        self.assertIsNone(resources.configuration({}))
        for value in ({'worktree':'relative','executor_commit':'a'*40},
                      {'worktree':'/workflow','executor_commit':'main'}):
            with self.assertRaises(ValueError): resources.configuration({'fleet':value})

    def test_transport_timeout_reuses_exact_reservation_intent(self):
        with patch.object(resources,'invoke',side_effect=subprocess.TimeoutExpired('ssh',30)):
            with self.assertRaises(subprocess.TimeoutExpired): self.acquire_unpatched()
        original = store.setting(self.db,resources.PENDING)
        self.assertIsNotNone(original)
        self.assertFalse(Path(original['directory']).exists())
        self.assertEqual(self.acquire(),original)

    def acquire_unpatched(self):
        return resources.acquire(self.db,self.config,self.root)

    def test_capacity_wait_does_not_create_turn_or_consume_retry(self):
        with self.db:
            store.observe(self.db,{'observed_at':1,'failures':[{'scope':'lane:B','reason':'broken'}],
                                  'progress':{'lane:B':[]}})
        with patch.object(resources,'invoke',return_value={'status':'held','reason':'occupied'}), \
                patch.object(resources.subprocess,'check_output',return_value='a'*40), \
                patch.object(watch.subprocess,'Popen') as spawn:
            watch.run_turn(self.db,self.config,self.root,0)
        spawn.assert_not_called()
        self.assertEqual(store.status(self.db)['turns'],[])
        self.assertEqual(store.status(self.db)['incidents'][0]['tries'],0)
        self.assertEqual(store.status(self.db)['fleet_wait'],'occupied')

    def test_unknown_group_retains_capacity_and_blocks_duplicate_turn(self):
        binding = self.acquire()
        with self.db: resources.started(self.db,binding)
        with patch.object(resources,'invoke') as transport:
            resources.finish(self.db,self.config,binding,{'pgid':42,'stopped':False,'evidence':'still live'})
            held = self.acquire_unpatched()
        transport.assert_not_called()
        self.assertEqual(held['status'],'held')
        self.assertEqual(store.status(self.db)['fleet_pending_release']['token'],binding['token'])

    def test_release_transport_retry_keeps_exact_observed_evidence(self):
        binding = self.acquire()
        with self.db: resources.started(self.db,binding)
        observation = {'pgid':42,'stopped':True,'evidence':'owned group absent'}
        with patch.object(resources,'invoke',side_effect=OSError('offline')):
            with self.assertRaises(OSError): resources.finish(self.db,self.config,binding,observation)
        retained = store.setting(self.db,resources.RELEASE)
        self.assertEqual(json.loads(retained['quiescence']['evidence']),observation)
        with self.db:
            store.set_setting(self.db,'fleet_wait','Retained release: offline')
        with patch.object(resources,'invoke',side_effect=self.transport) as transport:
            resources.retry_release(self.db,self.config)
        self.assertEqual(transport.call_args.args[2],retained)
        self.assertIsNone(store.setting(self.db,resources.RELEASE))
        self.assertIsNone(store.setting(self.db,'fleet_wait'))

    def test_crash_without_stop_evidence_cannot_release(self):
        binding = self.acquire()
        with self.db: resources.started(self.db,binding)
        with patch.object(resources,'invoke') as transport:
            resources.retry_release(self.db,self.config)
        transport.assert_not_called()
        self.assertIsNotNone(store.setting(self.db,resources.RELEASE))

    def test_wrong_remote_receipt_is_not_accepted(self):
        with patch.object(resources,'invoke',return_value={'status':'reserved','reservation':{}}):
            with self.assertRaisesRegex(ValueError,'differs'): self.acquire_unpatched()
        self.assertIsNotNone(store.setting(self.db,resources.PENDING))

    def test_operator_notices_are_visible_and_bounded(self):
        with self.db: store.set_setting(self.db,'operator_notices',list(range(30)))
        self.assertEqual(store.status(self.db)['operator_notices'],list(range(10,30)))

    def test_real_supervisor_process_releases_only_after_group_observation(self):
        script = self.root/'fake-codex'
        script.write_text('''#!/usr/bin/env python3
import json,sys
from pathlib import Path
sys.stdin.read()
print(json.dumps({'type':'thread.started','thread_id':'resource-test'}),flush=True)
print(json.dumps({'type':'turn.completed','usage':{'input_tokens':1,'output_tokens':1}}),flush=True)
Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text('finished')
''')
        script.chmod(0o700)
        config = {**self.config,'codex':str(script),'worktree':str(self.root),
                  'context':str(self.root/'context'),'poll_seconds':0.01}
        snapshot = {'observed_at':1,'failures':[{'scope':'lane:B','reason':'broken'}],
                    'progress':{'lane:B':[]}}
        with self.db: store.observe(self.db,snapshot)
        with (self.root/'lock').open('w') as lock, \
                patch.object(watch,'probe',return_value=snapshot), \
                patch.object(resources,'invoke',side_effect=self.transport) as transport:
            watch.run_turn(self.db,config,self.root,lock.fileno())
        self.assertEqual([call.args[1] for call in transport.call_args_list],['reserve','release'])
        proof = json.loads(transport.call_args.args[2]['quiescence']['evidence'])
        self.assertTrue(proof['stopped'])
        self.assertGreater(proof['pgid'],0)
        self.assertIsNone(store.setting(self.db,resources.RELEASE))
        self.assertEqual(store.status(self.db)['turns'][0]['status'],'finished')

    def test_dashboard_exposes_wait_without_private_transport_errors(self):
        import time
        import card_agent_dashboard_repair as dashboard
        with self.db:
            store.set_setting(self.db,'last_poll',time.time())
            store.set_setting(self.db,'fleet_wait','ssh failed at /private/secret-path')
        result = dashboard.read(self.root)
        self.assertEqual(result['status'],'waiting for shared capacity / cleanup')
        self.assertNotIn('secret-path',json.dumps(result))

    def test_config_reload_uses_new_pin_between_turns(self):
        path=self.root/'config.json'
        fresh={'ssh':'ralph','database':'/legacy.sqlite'}
        path.write_text(json.dumps(fresh))
        with patch.object(watch,'poll') as poll, patch.object(watch,'run_turn'):
            watch.serve({'old':'config'},self.root,once=True,config_path=path)
        self.assertEqual(poll.call_args.args[1],fresh)

    def test_invalid_reloaded_pin_blocks_poll_and_dispatch(self):
        path=self.root/'config.json'
        path.write_text(json.dumps({'fleet':{'worktree':'/workflow','executor_commit':'main'}}))
        with patch.object(watch,'poll') as poll, patch.object(watch,'run_turn') as run:
            watch.serve({},self.root,once=True,config_path=path)
        poll.assert_not_called()
        run.assert_not_called()
        self.assertIn('Config reload',store.status(self.db)['poll_error'])
