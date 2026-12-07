import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import card_agent_vocabulary_composition as c


class CompositionTests(unittest.TestCase):
    def test_changed_receipt_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / 'receipt.json'
            path.write_text('{"success":true}')
            with self.assertRaisesRegex(ValueError, 'anchor'):
                c.read(path, '0' * 64)

    def test_symlink_rejected_even_with_matching_hash(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / 'receipt.json'; path.write_text('{}')
            link = Path(d) / 'link'; link.symlink_to(path)
            with self.assertRaisesRegex(ValueError, 'regular'):
                c.read(link, c.legacy.digest(path.read_bytes()))

    def test_successor_cannot_reuse_prior_source(self):
        context = dict(base_commit='a' * 40, source_commit='b' * 40,
                       proposal_commit='c' * 40, receipt_anchors={})
        def git(repo, command, *args):
            if command == 'rev-parse': return args[0][:40]
            return 'a' * 40
        with patch.object(c.legacy, 'git', side_effect=git):
            with self.assertRaisesRegex(ValueError, 'exact proposal'):
                c.lineage('.', context)

    def test_missing_leg_rejected_before_reading_evidence(self):
        with patch.object(c, 'lineage', return_value={}):
            with self.assertRaisesRegex(ValueError, 'execution leg'):
                c.compose('.', {}, {'receipt_anchors': {}})

    def test_unreviewed_exporter_rejected(self):
        with patch.object(c.legacy, 'blob', return_value=b'trusted code'):
            with self.assertRaisesRegex(ValueError, 'provenance'):
                c.exporter('.', {'helper_sha256': '0' * 64}, 'graph')

    def test_exact_original_and_typed_trace_provenance(self):
        original, helper, template = c.EXPORTERS['trace']

        def blob(_repo, revision, name):
            if name == 'scripts/' + helper:
                return b'original trace helper' if revision == original else b'typed trace helper'
            self.assertEqual(name, 'scripts/' + template)
            return b'shared trace template'

        with patch.object(c.legacy, 'blob', side_effect=blob):
            for source in (b'original trace helper', b'typed trace helper'):
                binding = {'helper_sha256': c.legacy.digest(source),
                           'template_sha256': c.legacy.digest(b'shared trace template')}
                c.exporter('.', binding, 'trace')
                binding['helper_sha256'] = '0' * 64
                with self.assertRaisesRegex(ValueError, 'provenance'):
                    c.exporter('.', binding, 'trace')

    def test_unreferenced_records_cannot_be_ignored(self):
        with self.assertRaisesRegex(ValueError, 'incomplete old catalog'):
            c.require_complete_pair({'all_old_records_compared': True,
                                     'unreferenced_old_records': {'programs': [0]}})

    def test_exact_receipt_read(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / 'receipt.json'; path.write_text('{}')
            self.assertEqual(c.read(path, c.legacy.digest(path.read_bytes())), {})

if __name__ == '__main__': unittest.main()
