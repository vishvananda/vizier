"""The vocabulary inspector reports changes without issuing acceptance."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_vocabulary_diagnostic as diagnostic


def export():
    return {'contract': diagnostic.CONTRACT, 'acceptance': False,
            'enum_encoding': 'rust-debug-labels-diagnostic-only',
            'cases': [{'case': f'case-{number}', 'card': 'old', 'cluster': 'old',
                       'ruleset_hash': '1' * 64, 'cardpack_hash': '2' * 64,
                       'ruleset_version': 0, 'capabilities': ['Read'],
                       'semantics': [{'namespace': 'CardName', 'external_id': 'Old',
                                      'content_hash': '3' * 64, 'schema_version': 1,
                                      'required_capabilities': []}],
                       'natives': [{'operation_id': 1, 'semantic_version': 1}]}
                      for number in range(24)]}


class VocabularyDiagnosticTests(unittest.TestCase):
    def test_reports_additions_and_retains_actual_hashes_without_acceptance(self):
        before, after = export(), export()
        added = {'namespace': 'CardName', 'external_id': 'New', 'schema_version': 1,
                 'content_hash': '4' * 64, 'required_capabilities': []}
        after['cases'][0]['semantics'].append(added)
        after['cases'][0]['ruleset_hash'] = '5' * 64
        report = diagnostic.compare(before, after)
        self.assertIs(report['acceptance'], False)
        self.assertEqual(report['cases'][0]['semantics']['added'], [added])
        self.assertEqual(report['cases'][0]['ruleset_hash']['after'], '5' * 64)
        self.assertEqual(before, export())

    def test_reports_removal_and_changed_native_instead_of_hiding_them(self):
        before, after = export(), export()
        after['cases'][0]['semantics'] = []
        after['cases'][0]['natives'][0]['semantic_version'] = 2
        report = diagnostic.compare(before, after)
        self.assertTrue(report['cases'][0]['semantics']['removed'])
        self.assertEqual(report['cases'][0]['natives']['changed'][0]['before']['semantic_version'], 1)
        self.assertIs(report['acceptance'], False)

    def test_duplicate_semantics_rejected(self):
        after = export()
        after['cases'][0]['semantics'] *= 2
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            diagnostic.compare(export(), after)

    def test_changed_case_or_approval_contract_rejected(self):
        for mutate in (lambda value: value.update(acceptance=True),
                       lambda value: value['cases'][0].update(case='different')):
            after = export()
            mutate(after)
            with self.assertRaises(ValueError):
                diagnostic.compare(export(), after)

    def test_inspect_retains_bound_exports_and_never_writes_source(self):
        with tempfile.TemporaryDirectory() as directory:
            root, output = Path(directory), Path(directory) / 'diagnostic'
            base, source = 'a' * 40, 'b' * 40
            def git(_root, *args):
                if args == ('status', '--porcelain'):
                    return ''
                if args == ('rev-parse', 'HEAD'):
                    return source
                return args[-1].split('^')[0]
            def probe(_root, commit, destination, label):
                result = export()
                (destination / (label + '-vocabulary.json')).write_text(json.dumps(result))
                return result
            with patch.object(diagnostic.characterization, 'git', side_effect=git), \
                 patch.object(diagnostic.characterization, 'blob', return_value=b'unchanged'), \
                 patch.object(diagnostic, '_probe', side_effect=probe):
                result = diagnostic.inspect(root, output, base_commit=base, source_commit=source)
                self.assertEqual(result['binding']['source_commit'], source)
                self.assertEqual(set(result['exports']), {'base', 'source'})
                self.assertEqual(result['kind'], 'diagnostic-only')
                with self.assertRaises(FileExistsError):
                    diagnostic.inspect(root, output, base_commit=base, source_commit=source)
            self.assertEqual([path.name for path in root.iterdir()], ['diagnostic'])

    def test_inspect_rejects_changed_characterization_hook(self):
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(diagnostic.characterization, 'git', side_effect=[
                    'a' * 40, 'b' * 40, 'b' * 40, '']), \
                 patch.object(diagnostic.characterization, 'blob', side_effect=[b'old', b'new']):
                with self.assertRaisesRegex(ValueError, 'hook changed'):
                    diagnostic.inspect(Path(directory), Path(directory) / 'out',
                                       base_commit='a' * 40, source_commit='b' * 40)


if __name__ == '__main__':
    unittest.main()
