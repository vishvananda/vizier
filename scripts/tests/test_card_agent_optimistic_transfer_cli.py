import contextlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec=importlib.util.spec_from_file_location('transfer_cli',Path(__file__).parents[1]/'card-agent-optimistic-transfer.py')
cli=importlib.util.module_from_spec(spec)
spec.loader.exec_module(cli)


class TransferCliTests(unittest.TestCase):
    def test_migration_plan_is_read_only_and_retains_attempt(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'disposition.json'
            path.write_text('{"authority":"retained"}')
            with patch.object(cli.migration,'plan',return_value={'status':'approval-required'}) as plan, \
                    patch.object(cli.transfer,'apply') as apply, contextlib.redirect_stdout(io.StringIO()) as output:
                cli.main(['migration-plan','--legacy','/legacy','--database','/staging',
                          '--owner','owner','--attempt','original','--disposition',str(path)])
            plan.assert_called_once_with(Path('/legacy'),Path('/staging'),'owner','original',{'authority':'retained'})
            apply.assert_not_called()
            self.assertEqual(json.loads(output.getvalue()),{'status':'approval-required'})

    def test_migration_prepare_never_applies(self):
        with tempfile.TemporaryDirectory() as directory:
            plan=Path(directory)/'plan.json'; approval=Path(directory)/'approval.json'
            plan.write_text('{"plan_digest":"exact"}'); approval.write_text('{"reason":"checked"}')
            with patch.object(cli.migration,'prepare',return_value={'manifest_digest':'bound'}) as prepare, \
                    patch.object(cli.transfer,'apply') as apply, contextlib.redirect_stdout(io.StringIO()):
                cli.main(['migration-prepare','--plan',str(plan),'--approval',str(approval)])
            prepare.assert_called_once_with({'plan_digest':'exact'},{'reason':'checked'})
            apply.assert_not_called()

    def test_apply_preserves_the_exact_manifest(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'manifest.json'; path.write_text('{"migration":{"plan":"exact"}}')
            with patch.object(cli.transfer,'apply',return_value={'status':'admitted'}) as apply, \
                    contextlib.redirect_stdout(io.StringIO()):
                cli.main(['apply','--database','/staging','--manifest',str(path)])
            apply.assert_called_once_with(Path('/staging'),{'migration':{'plan':'exact'}})
