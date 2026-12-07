"""Transport proves complete bytes and stopped execution, never model claims."""

import io
import json
from pathlib import Path
import tarfile
import unittest
from unittest.mock import patch

import card_agent_integrator_attestation as attestation
import card_agent_preflight_bundle as bundle
import card_agent_preflight_signing as signing
import card_agent_reports as reports
import test_card_agent_integrator_attestation as fixtures


class BundleTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.AttestationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.root = self.fixture.f.f.root.resolve()
        self.key, self.public = signing.generate()
        self.producer = 'integrator-' + 'a' * 32
        self.archive = self.root / 'preflight.tar'
        self.groups = [{'pgid': 100 + index, 'command': step['command'], 'stopped': True,
                        'evidence': 'fixture census: no live members'}
                       for index, step in enumerate(self.fixture.result['receipt']['normalization']
                                                   + self.fixture.result['receipt']['validation']['checks'])]
        # These tiny fixture repositories deliberately have no real tool suite.
        tools = attestation.tooling_binding()
        self.addCleanup(patch.stopall)
        patch.object(attestation, 'tooling_binding', return_value={**tools, 'clean_inputs': True}).start()

    def create(self, *, groups=None):
        f = self.fixture
        return bundle.create(f.path, f.request, f.root, f.report, self.producer, self.key,
                             self.groups if groups is None else groups, self.archive)

    def read(self, path=None, key=None, suffix='imported'):
        return bundle.read(path or self.archive, key or self.public, self.root / suffix)

    def rewrite(self, transform):
        changed = self.root / 'changed.tar'
        with tarfile.open(self.archive) as source, tarfile.open(changed, 'w') as target:
            for member in source:
                data = source.extractfile(member).read()
                replacement = transform(member, data)
                if replacement is not None:
                    member, data = replacement
                    member.size = len(data)
                    target.addfile(member, io.BytesIO(data) if member.isfile() else None)
        return changed

    def test_lossless_roundtrip_remaps_logs_commands_and_gate_proof(self):
        value = self.create()
        imported = self.read()
        self.assertEqual(value['attestation'], imported['envelope']['manifest']['attestation'])
        self.assertEqual(bundle.producer(self.archive), self.producer)
        validation = imported['result']['receipt']['validation']
        self.assertEqual(validation['gate'], reports.describe(Path(validation['gate']['path'])))
        self.assertEqual(validation['gate_proof']['path'], validation['gate']['path'])
        self.assertEqual(imported['result']['binding']['commit'], self.fixture.f.commit)
        for original, local in imported['paths'].items():
            self.assertEqual(Path(local).read_bytes(), Path(original).read_bytes())

    def test_no_signature_or_other_producer_key_cannot_create_credit(self):
        self.create()
        with self.assertRaisesRegex(ValueError, 'registered producer signature'):
            self.read(key=signing.generate()[1])
        self.assertFalse((self.root / 'imported').exists())
        def forge(member, data):
            if member.name == 'manifest.json':
                value = json.loads(data)
                value['manifest']['attestation']['commit'] = '0' * 40
                data = bundle.encoded(value)
            return member, data
        with self.assertRaisesRegex(ValueError, 'registered producer signature'):
            self.read(self.rewrite(forge))

    def test_changed_or_omitted_object_is_rejected(self):
        self.create()
        for omitted in (False, True):
            with self.subTest(omitted=omitted):
                first = True
                def corrupt(member, data):
                    nonlocal first
                    if member.name.startswith('objects/') and first:
                        first = False
                        if omitted:
                            return None
                        data = bytes([data[0] ^ 1]) + data[1:]
                    return member, data
                with self.assertRaisesRegex(ValueError, 'differs from its signed digest|omitted signed evidence'):
                    self.read(self.rewrite(corrupt), suffix='omitted' if omitted else 'changed')

    def test_archive_symlink_and_path_traversal_are_never_extracted(self):
        self.create()
        for link in (True, False):
            first = True
            def replace(member, data):
                nonlocal first
                if member.name.startswith('objects/') and first:
                    first = False
                    if link:
                        member.type, member.linkname = tarfile.SYMTYPE, '/outside'
                    else:
                        member.name = '../../outside'
                return member, data
            with self.subTest(link=link), self.assertRaisesRegex(ValueError, 'archive member'):
                self.read(self.rewrite(replace), suffix='link' if link else 'traversal')
        self.assertFalse((self.root.parent / 'outside').exists())

    def test_failed_or_unobserved_processes_cannot_be_exported(self):
        for groups in ([], self.groups[:-1], [{**group, 'stopped': False} for group in self.groups]):
            with self.subTest(groups=groups), self.assertRaisesRegex(ValueError, 'process evidence'):
                self.create(groups=groups)
        self.assertFalse(self.archive.exists())

    def test_changed_report_and_late_log_substitution_are_rejected(self):
        self.fixture.report = {**self.fixture.report, 'remaining_duplication': ['still here']}
        with self.assertRaisesRegex(ValueError, 'does not bind'):
            self.create()
        self.fixture.report = self.fixture.result['report']
        self.fixture.log.write_text('rewritten output')
        with self.assertRaisesRegex(ValueError, 'evidence changed'):
            self.create()


if __name__ == '__main__':
    unittest.main()
