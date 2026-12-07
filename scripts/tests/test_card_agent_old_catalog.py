import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_old_catalog as old


class OldCatalogTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.base, self.source = self.root / 'base', self.root / 'source'
        report = {'kind': 'offline-old-catalog-only', 'acceptance': False,
                  'cases': [{'case': str(i)} for i in range(24)]}
        for directory in (self.base, self.source):
            directory.mkdir()
            (directory / 'old-catalog-results.json').write_text(json.dumps(report))
            for i in range(24):
                for suffix in ('state', 'replay'):
                    (directory / f'case-{i:02}-{suffix}.bin').write_bytes(b'exact full payload')
        (self.base / 'case-00-catalog.bin').write_bytes(b'original catalog')
        self.receipt = old.artifacts(self.base)

    def test_complete_payload_match_has_no_acceptance_side_effect(self):
        old.compare(self.base, self.source, self.receipt)
        self.assertFalse(json.loads((self.source / 'old-catalog-results.json').read_text())['acceptance'])

    def test_changed_event_or_state_payload_rejected(self):
        for suffix in ('state', 'replay'):
            path = self.source / f'case-23-{suffix}.bin'
            path.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'complete payload changed'):
                old.compare(self.base, self.source, self.receipt)
            path.write_bytes(b'exact full payload')

    def test_old_catalog_tampering_rejected(self):
        (self.base / 'case-00-catalog.bin').write_bytes(b'replacement')
        with self.assertRaisesRegex(ValueError, 'evidence changed'):
            old.compare(self.base, self.source, self.receipt)

    def test_changed_baseline_blocks_execution(self):
        with patch.object(old.legacy, 'git', side_effect=['a' * 40, 'b' * 40]), \
             patch.object(old.legacy, 'blob', side_effect=[b'old', b'changed']):
            with self.assertRaisesRegex(ValueError, 'hook or retained baseline changed'):
                old.run(self.root, self.root / 'output', base_commit='a' * 40, source_commit='b' * 40)
        self.assertFalse((self.root / 'output').exists())
