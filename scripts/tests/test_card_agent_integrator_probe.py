"""Actual Cargo probes keep base, candidate and ordinary caches independent."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_probe as probes
import card_agent_validation_slot as slots


class ProbeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name).resolve()
        self.root = self.directory / 'source'
        self.root.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.name', 'Test')
        self.git('config', 'user.email', 'test@example.invalid')
        files = {
            '.gitignore': '/target\n',
            'Cargo.toml': '[workspace]\nmembers=["crates/base", "crates/vizier-compliance"]\nresolver="3"\n',
            'Cargo.lock': 'version=4\n\n[[package]]\nname="base"\nversion="0.1.0"\n\n'
                '[[package]]\nname="vizier-compliance"\nversion="0.1.0"\ndependencies=["base"]\n',
            'crates/base/Cargo.toml': '[package]\nname="base"\nversion="0.1.0"\nedition="2024"\n',
            'crates/base/src/lib.rs': 'pub fn value() -> u8 { 1 }\n',
            'crates/vizier-compliance/Cargo.toml': '[package]\nname="vizier-compliance"\nversion="0.1.0"\nedition="2024"\n'
                '[dependencies]\nbase={path="../base"}\n',
            'crates/vizier-compliance/src/lib.rs': '#[cfg(test)] mod characterization_tests;\n',
            probes.legacy.CHARACTERIZATION: '#[test] fn ordinary() { assert!(base::value() > 0); }\n',
            'README.md': 'original\n',
        }
        for name, value in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(value)
        self.base = self.commit('Accepted base')
        (self.root / 'crates/base/src/lib.rs').write_text('pub fn value() -> u8 { 2 }\n')
        self.source = self.commit('Candidate behavior')
        self.template = self.directory / 'probe.rs'
        self.template.write_text('#[test] fn card_agent_publication_probe() {\n'
            'let destination=std::env::var_os("VIZIER_CARD_CHARACTERIZATION_PROBE_OUTPUT").unwrap();\n'
            'std::fs::write(destination, format!("{{\\"value\\":{}}}", base::value())).unwrap();\n}\n')
        template = patch.object(probes.legacy, 'TEMPLATE', self.template)
        template.start(); self.addCleanup(template.stop)
        environment = patch.dict(os.environ, {'VIZIER_CARD_BUILD_JOBS': '2', 'CARGO_TERM_COLOR': 'never',
                                              'CARGO_TARGET_DIR': str(self.root / 'target')})
        environment.start(); self.addCleanup(environment.stop)
        # Keep real Cargo metadata and configured tool bytes. The installed
        # multi-gigabyte Rust sysroot is covered by the input binding tests.
        import rust_configured_tools
        self.toolchain = self.directory / 'toolchain-input'
        self.toolchain.mkdir()
        (self.toolchain / 'library').write_text('unchanged compiler input\n')
        toolchain = patch.object(probes.rust_build_inputs, 'toolchain', side_effect=lambda root, environment, identify, command=():
            {'fixture': probes.rust_build_inputs.tree(self.toolchain, identify),
             'configured': rust_configured_tools.capture(root, environment, identify, probes.rust_build_inputs.program, command)[0]})
        toolchain.start(); self.addCleanup(toolchain.stop)
        self.sequence = 0

    def git(self, *arguments):
        return probes.legacy.git(self.root, *arguments)

    def commit(self, message):
        self.git('add', '.')
        self.git('commit', '-qm', message)
        return self.git('rev-parse', 'HEAD')

    def probe(self, label, commit=None):
        self.sequence += 1
        output = self.directory / f'attempt-{self.sequence}'
        output.mkdir()
        value = probes.probe(self.root, commit or (self.base if label in ('base', 'target') else self.source), output, label)
        info = json.loads((output / f'{label}-build/build-slot.json').read_text())
        return value, info, output

    def ordinary_build(self):
        command = ['cargo', 'test', '--locked', '-j', '2', '--workspace', '--no-run', '--message-format=json']
        result = subprocess.run(command, cwd=self.root, text=True, capture_output=True, check=True)
        return [row for line in result.stdout.splitlines() if (row := json.loads(line)).get('reason') == 'compiler-artifact']

    def test_diagnostic_identity_changes_only_the_hook_and_preserves_original_index(self):
        (self.root / 'README.md').write_text('staged user edit\n')
        self.git('add', 'README.md')
        index = self.git('write-tree')
        first = probes.diagnostic_commit(self.root, self.base, self.directory)
        second = probes.diagnostic_commit(self.root, self.base, self.directory)
        self.assertEqual(first, second)
        self.assertEqual(self.git('write-tree'), index)
        self.assertEqual(self.git('rev-parse', 'HEAD'), self.source)
        self.assertEqual(self.git('rev-parse', first + '^'), self.base)
        self.assertEqual(self.git('diff', '--name-only', self.base, first), probes.legacy.CHARACTERIZATION)
        expected = probes.legacy.blob(self.root, self.base, probes.legacy.CHARACTERIZATION) + b'\n' + self.template.read_bytes()
        self.assertEqual(probes.legacy.blob(self.root, first, probes.legacy.CHARACTERIZATION), expected)
        self.template.write_text(self.template.read_text() + '// new instrumentation\n')
        self.assertNotEqual(probes.diagnostic_commit(self.root, self.base, self.directory), first)

    def test_repeated_base_and_candidate_builds_preserve_normal_cargo_fingerprints(self):
        self.assertTrue(any(not row['fresh'] for row in self.ordinary_build()))
        normal_before = {str(path): path.read_bytes() for path in (self.root / 'target/debug/.fingerprint').rglob('*') if path.is_file()}
        base, base_info, _ = self.probe('base')
        source, source_info, _ = self.probe('source')
        with patch.dict(os.environ, {'TMPDIR': str(self.directory / 'another-attempt'),
                                    'PWD': '/another-checkout', 'VITE_VIZIER_BUILD_ID': 'next-batch',
                                    'SHLVL': '17', 'SSH_AUTH_SOCK': '/another-agent/socket',
                                    'XDG_SESSION_ID': 'another-session'}):
            again, repeated, output = self.probe('base')
        self.assertEqual((base, source, again), ({'value': 1}, {'value': 2}, {'value': 1}))
        self.assertEqual(base_info['root'], repeated['root'])
        diagnostic = json.loads((output / 'base-build/diagnostic-source.json').read_text())
        self.assertEqual(diagnostic['source_commit'], self.base)
        self.assertEqual(diagnostic['diagnostic_commit'], slots.git(Path(repeated['root']), 'rev-parse', 'HEAD'))
        self.assertNotEqual(base_info['root'], source_info['root'])
        self.assertEqual(repeated['freshness']['invalidated_fingerprint_directories'], 0)
        self.assertNotIn('Compiling ', (output / 'base-probe.log').read_text())
        self.assertTrue(all(info['released'] for info in (base_info, source_info, repeated)))
        self.assertEqual(normal_before, {str(path): path.read_bytes() for path in (self.root / 'target/debug/.fingerprint').rglob('*') if path.is_file()})
        self.assertTrue(all(row['fresh'] for row in self.ordinary_build()))
        self.assertEqual(self.git('status', '--porcelain'), '')

    def test_busy_role_falls_back_to_correct_diagnostic_with_separate_target(self):
        _, lock = slots.acquire(self.root, 'characterization-base')
        try:
            value, info, output = self.probe('base')
        finally:
            os.close(lock)
        self.assertEqual(value, {'value': 1})
        self.assertEqual(info['status'], 'miss')
        self.assertTrue((self.root / 'target/characterization/base/debug').is_dir())
        self.assertFalse((self.root / 'target/debug').exists())
        self.assertFalse([path for path in (output / 'base-build').glob('diagnostic-*') if path.is_dir()])

    def test_failed_probe_reuses_its_build_slot_after_source_repair(self):
        self.template.write_text(self.template.read_text().replace('let destination=', 'assert_eq!(base::value(), 2); let destination='))
        with self.assertRaises(subprocess.CalledProcessError):
            self.probe('base')
        slot = slots.pool(self.root) / 'characterization-base'
        self.assertEqual(json.loads((slot / 'lease.json').read_text())['phase'], 'released')
        value, info, _ = self.probe('base', self.source)
        self.assertEqual(value, {'value': 2})
        self.assertEqual(Path(info['slot']), slot)
        self.assertTrue(info['released'])

    def test_old_mtime_external_tool_change_invalidates_diagnostic_fingerprints(self):
        self.probe('base')
        library = self.toolchain / 'library'
        library.write_text('changed compiler input\n')
        os.utime(library, (1, 1))
        value, info, output = self.probe('base')
        self.assertEqual(value, {'value': 1})
        self.assertGreater(info['freshness']['invalidated_fingerprint_directories'], 0)
        self.assertIn('Compiling ', (output / 'base-probe.log').read_text())

    def test_external_input_change_during_probe_rejects_the_result(self):
        actual = probes.bounded_run
        def change_input(command, **kwargs):
            value = actual(command, **kwargs)
            if command[0] == 'cargo':
                (self.toolchain / 'library').write_text('changed during compilation\n')
            return value
        with patch.object(probes, 'bounded_run', side_effect=change_input):
            with self.assertRaisesRegex(ValueError, 'toolchain.fixture.entries.library'):
                self.probe('base')

    def test_output_path_is_stable_and_fully_bound_to_compiler_configuration(self):
        _, first, _ = self.probe('base')
        slot = Path(first['slot'])
        before = json.loads((slot / 'freshness.json').read_text())['configuration']['external_inputs']
        _, second, _ = self.probe('base')
        after = json.loads((slot / 'freshness.json').read_text())['configuration']['external_inputs']
        self.assertEqual(before, after)
        self.assertEqual(first['root'], second['root'])
        root = Path(first['root'])
        environment = {**probes.verification_environment(), 'CARGO_TARGET_DIR': str(root / 'target'),
                       probes.OUTPUT_VARIABLE: str(root / 'target/integrator-characterization-probe.json')}
        probes.native_environment(root, environment)
        identify = probes.manifests.file_identity
        expected = probes.rust_build_inputs.toolchain(root, environment, identify)
        self.assertEqual(before['toolchain'], expected)
        environment.pop(probes.OUTPUT_VARIABLE)
        self.assertNotEqual(before['toolchain'], probes.rust_build_inputs.toolchain(root, environment, identify))
        self.assertFalse((Path(first['root']) / 'target/integrator-characterization-probe.json').exists())

    def test_success_without_fresh_output_cannot_reuse_an_old_probe_result(self):
        _, info, _ = self.probe('base')
        sink = Path(info['root']) / 'target/integrator-characterization-probe.json'
        sink.write_text('{"value": 123}\n')
        actual = probes.bounded_run
        def omit_output(command, **kwargs):
            if command[0] == 'cargo':
                return subprocess.CompletedProcess(command, 0)
            return actual(command, **kwargs)
        with patch.object(probes, 'bounded_run', side_effect=omit_output):
            with self.assertRaisesRegex(ValueError, 'did not create its current probe output'):
                self.probe('base')
        self.assertFalse(sink.exists())

    def test_unexpected_probe_source_write_retains_slot_and_next_call_falls_back(self):
        actual = probes.bounded_run
        def write_source(command, **kwargs):
            value = actual(command, **kwargs)
            if command[0] == 'cargo':
                (Path(kwargs['cwd']) / 'README.md').write_text('unexpected diagnostic write\n')
            return value
        with patch.object(probes, 'bounded_run', side_effect=write_source):
            with self.assertRaisesRegex(ValueError, 'changed the fixed checkout source'):
                self.probe('base')
        slot = slots.pool(self.root) / 'characterization-base'
        self.assertEqual(json.loads((slot / 'lease.json').read_text())['phase'], 'retained')
        value, info, _ = self.probe('base')
        self.assertEqual(value, {'value': 1})
        self.assertEqual(info['status'], 'miss')
        self.assertEqual((slot / 'worktree/README.md').read_text(), 'unexpected diagnostic write\n')

    def test_all_roles_share_the_same_quota_and_never_prune_another_locked_slot(self):
        environment = probes.verification_environment()
        evidence = self.directory / 'normal-slot'
        evidence.mkdir()
        with slots.checkout(self.root, self.source, evidence, environment) as (normal, _):
            artifact = normal / 'target/release/retained'
            artifact.parent.mkdir(parents=True)
            artifact.write_bytes(b'x' * 8192)
            self.assertGreater(slots.allocated(slots.pool(self.root)), 0)
            with patch.object(slots, 'MAX_POOL_BYTES', 1):
                value, info, _ = self.probe('base')
            self.assertEqual(value, {'value': 1})
            self.assertTrue(info['evicted_after_use'])
            self.assertTrue(artifact.exists())
            self.assertFalse((Path(info['root']) / 'target').exists())
        self.assertEqual(slots.describe(self.root)['maximum_pool_slots'], 4)


if __name__ == '__main__':
    unittest.main()
