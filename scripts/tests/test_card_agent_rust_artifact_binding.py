"""Exercise local compile/run generation binding and in-invocation recovery."""

from contextlib import redirect_stdout
import fcntl
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from test_run_rust_tests import runner
import rust_test_manifest as manifests
import rust_build_inputs
import rust_configured_tools


class BindingTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve() / 'source'
        self.root.mkdir()
        files = {
            '.gitignore': '/target\n/fixtures/ignored\n',
            'Cargo.toml': '[package]\nname="fixture"\nversion="0.1.0"\nedition="2024"\n',
            'Cargo.lock': 'version=4\n\n[[package]]\nname="fixture"\nversion="0.1.0"\n',
            'src/lib.rs': '#[test] fn current_value() { assert_eq!(1, 1); }\n#[test] fn analysis() {}\n',
            'policy/required-analysis-tests.json': json.dumps({'schema':1, 'tests':[
                {'name':'fixture::analysis','reason':'fixture lane inventory'}]}),
            'fixtures/value': 'one\n',
        }
        for name, data in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(data)
        for args in (('init','-q'), ('config','user.email','test@example.com'),
                     ('config','user.name','Test'), ('add','.'), ('commit','-qm','Fixture')):
            subprocess.run(('git', *args), cwd=self.root, check=True)
        self.manifest = self.root / 'target/binaries.json'
        self.patch = patch.multiple(runner, ROOT=self.root, MANIFEST=self.root / 'Cargo.toml')
        self.patch.start()
        self.addCleanup(self.patch.stop)
        self.environment = patch.dict(os.environ, {'CARGO_TARGET_DIR':str(self.root / 'target'),
            'CARGO_BUILD_JOBS':'2', 'CARGO_INCREMENTAL':'0', 'VIZIER_RUST_TEST_JOBS':'2'})
        self.environment.start()
        self.addCleanup(self.environment.stop)
        self.toolchain = self.root.parent / 'toolchain'
        self.toolchain.mkdir()
        (self.toolchain / 'library').write_text('fixture toolchain input\n')
        tools = patch.object(rust_build_inputs, 'toolchain', side_effect=lambda root, environment, identify, command=():
                             {'fixture':rust_build_inputs.tree(self.toolchain, identify)})
        tools.start()
        self.addCleanup(tools.stop)

    def capture(self):
        return manifests.capture(self.root, runner.cargo_command())

    def binary(self):
        path = self.root / 'target/fixture-0123456789abcdef'
        path.parent.mkdir(exist_ok=True)
        path.write_text('#!/bin/sh\nexit 0\n')
        path.chmod(0o755)
        return runner.TestBinary(path, 'fixture', ('lib',), self.root / 'src/lib.rs')

    def invoke(self, *args):
        output = io.StringIO()
        with redirect_stdout(output), patch.object(runner, 'install_termination_handler'):
            code = runner.main(list(args))
        return code, output.getvalue()

    def test_byte_or_mode_changes_are_stale_even_when_mtime_is_preserved(self):
        binary = self.binary()
        build = self.capture()
        copies = runner.write_binary_manifest(self.manifest, [binary], build=build)
        self.assertNotEqual(copies[0].path.stat().st_ino, binary.path.stat().st_ino)
        binary.path.write_text('#!/bin/sh\nexit 1\n')
        self.assertEqual(runner.read_binary_manifest(self.manifest, build=build), copies)
        saved = copies[0].path
        original = saved.stat()
        saved.chmod(0o755)
        saved.write_text('#!/bin/sh\nexit 1\n')
        os.utime(saved, ns=(original.st_atime_ns, original.st_mtime_ns))
        with self.assertRaisesRegex(manifests.StaleManifest, 'bytes or executable mode'):
            runner.read_binary_manifest(self.manifest, build=build)
        saved.chmod(0o644)
        with self.assertRaisesRegex(manifests.StaleManifest, 'not executable'):
            runner.read_binary_manifest(self.manifest, build=build)

    def test_old_source_mtime_ignored_inputs_absence_and_environment_change_the_key(self):
        original = self.capture()
        path = self.root / 'fixtures/value'
        path.write_text('two\n')
        os.utime(path, (1, 1))
        changed = self.capture()
        self.assertNotEqual(original, changed)
        ignored = self.root / 'fixtures/ignored'
        ignored.write_text('new ignored input')
        self.assertNotEqual(changed, self.capture())
        self.assertEqual(changed['workspace']['.cargo/config.toml'], {'kind':'absent'})
        config = self.root / '.cargo/config.toml'
        config.parent.mkdir()
        config.write_text('[build]\nincremental = false\n')
        self.assertNotEqual(changed['configuration'], self.capture()['configuration'])
        before = self.capture()
        with patch.dict(os.environ, {'VIZIER_FLOW_DECISIONS':'17', 'SECRET_FIXTURE':'private-value'}):
            after = self.capture()
        self.assertNotEqual(before, after)
        self.assertNotIn('private-value', json.dumps(after))

    def test_timing_destination_changes_do_not_invalidate_a_compile_generation(self):
        with patch.dict(os.environ, {'VIZIER_TIMING_FILE':'first'}):
            first = self.capture()
        with patch.dict(os.environ, {'VIZIER_TIMING_FILE':'second'}):
            self.assertEqual(first, self.capture())

    def test_attempt_metadata_preserves_cargo_reuse_and_native_environment_is_bound(self):
        (self.root / 'src/lib.rs').write_text('''#[test] fn current_value() {
            assert!(option_env!("VITE_VIZIER_BUILD_ID").is_none());
            assert!(std::env::var("VITE_VIZIER_BUILD_ID").is_err());
            assert!(option_env!("SSH_AUTH_SOCK").is_none());
            assert!(std::env::var("SSH_AUTH_SOCK").is_err());
            assert!(option_env!("XDG_SESSION_ID").is_none());
            assert!(std::env::var("XDG_SESSION_ID").is_err());
            assert!(option_env!("CLOUDFLARE_API_TOKEN").is_none());
            assert!(std::env::var("CLOUDFLARE_API_TOKEN").is_err());
            assert!(option_env!("VIZIER_GAME_COHORT_REGISTRY").is_none());
            assert!(std::env::var("VIZIER_GAME_COHORT_REGISTRY").is_err());
            assert!(option_env!("VIZIER_REFERENCE_BUDGETS").is_none());
            assert!(std::env::var("VIZIER_REFERENCE_BUDGETS").is_err());
            assert_eq!(std::env::var("PWD").unwrap(), std::env::current_dir().unwrap().to_str().unwrap());
            assert_eq!(std::env::temp_dir(), std::env::current_dir().unwrap().join("target/.native-tmp"));
            assert_eq!(option_env!("FIXTURE_NATIVE_INPUT"), Some("one"), "semantic environment changed");
        }\n#[test] fn analysis() {}\n''')
        def metadata(value):
            return {'TMPDIR': str(self.root.parent / value), 'TMP': value, 'TEMP': value,
                    'PWD': value, 'OLDPWD': value, 'SHLVL': value, '_': value,
                    'SSH_CLIENT': value, 'SSH_CONNECTION': value, 'SSH_TTY': value,
                    'SSH_AUTH_SOCK': value, 'XDG_SESSION_ID': value,
                    'VITE_VIZIER_BUILD_ID': value, 'FIXTURE_NATIVE_INPUT': 'one',
                    'CLOUDFLARE_API_TOKEN': value, 'VIZIER_GAME_COHORT_REGISTRY': value,
                    'VIZIER_REFERENCE_BUDGETS': value}
        with patch.dict(os.environ, metadata('first')):
            os.environ.pop('CARGO_TARGET_DIR', None)
            code, output = self.invoke('--compile-only', str(self.manifest))
            self.assertEqual(code, 0, output)
        first = json.loads(self.manifest.read_text())
        binary = Path(first['binaries'][0]['build_path'])
        stamp = binary.stat().st_mtime_ns
        with patch.dict(os.environ, metadata('second')):
            code, output = self.invoke('--compile-only', str(self.manifest))
            self.assertEqual(code, 0, output)
            self.assertEqual(json.loads(self.manifest.read_text())['build'], first['build'])
            self.assertEqual(binary.stat().st_mtime_ns, stamp)
            with patch.object(runner, 'compile_tests', side_effect=AssertionError('unnecessary rebuild')):
                code, output = self.invoke('--run-only', str(self.manifest))
            self.assertEqual(code, 0, output)
            for name in ('CLOUDFLARE_API_TOKEN', 'VIZIER_GAME_COHORT_REGISTRY',
                         'VIZIER_REFERENCE_BUDGETS'):
                self.assertEqual(os.environ[name], 'second')
            with patch.dict(os.environ, {'FIXTURE_NATIVE_INPUT': 'two'}):
                code, output = self.invoke('--run-only', str(self.manifest))
            self.assertEqual(code, 1, output)
            self.assertIn('semantic environment changed', output)
            self.assertIn('FIXTURE_NATIVE_INPUT', output)

    def test_native_environment_restores_the_caller_and_refuses_temporary_aliases(self):
        before, temporary = dict(os.environ), tempfile.tempdir
        with self.assertRaisesRegex(RuntimeError, 'stop'):
            with manifests.native_environment(self.root):
                self.assertEqual(os.environ['CARGO_TARGET_DIR'], str(self.root / 'target'))
                for name in ('CLOUDFLARE_API_TOKEN', 'VIZIER_GAME_COHORT_REGISTRY',
                             'VIZIER_REFERENCE_BUDGETS'):
                    self.assertNotIn(name, os.environ)
                raise RuntimeError('stop')
        self.assertEqual(dict(os.environ), before)
        self.assertEqual(tempfile.tempdir, temporary)
        destination = self.root / 'target/.native-tmp'
        destination.rmdir()
        outside = self.root.parent / 'outside'
        outside.mkdir()
        destination.symlink_to(outside, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, 'inside the owned target'):
            with manifests.native_environment(self.root):
                self.fail('unowned temporary directory accepted')
        self.assertEqual(list(outside.iterdir()), [])

    def test_special_files_cannot_hang_input_hashing(self):
        pipe = self.root / 'fixtures/named-pipe'
        os.mkfifo(pipe)
        with self.assertRaisesRegex(manifests.StaleManifest, 'regular file'):
            manifests.file_identity(pipe)

    def test_changed_environment_invalidates_every_owned_profile(self):
        before = self.capture()
        target = self.root / 'target/custom/.fingerprint/pkg'
        target.mkdir(parents=True)
        (target / 'fingerprint').write_text('old')
        with patch.dict(os.environ, {'RUSTFLAGS':'-C debuginfo=0'}):
            after = self.capture()
            result = manifests.prepare_build(self.root, before, after)
        self.assertEqual(result['invalidated_fingerprint_directories'], 1)
        self.assertFalse(target.exists())

    def test_external_tool_content_changes_the_key_without_workspace_or_version_changes(self):
        before = self.capture()
        (self.toolchain / 'library').write_text('replaced toolchain input\n')
        os.utime(self.toolchain / 'library', (1, 1))
        after = self.capture()
        self.assertEqual(before['workspace_sha256'], after['workspace_sha256'])
        self.assertEqual(before['configuration'], after['configuration'])
        self.assertNotEqual(before['external'], after['external'])
        with self.assertRaisesRegex(manifests.StaleManifest, r'toolchain.fixture.entries.library'):
            manifests.unchanged(before, after)

    def test_configured_wrapper_replacement_rebuilds_with_unchanged_path_and_old_mtime(self):
        wrapper = self.root.parent / 'compiler-wrapper'
        wrapper.write_text('#!/bin/sh\nexec "$@"\n')
        wrapper.chmod(0o755)
        config = self.root / '.cargo/config.toml'
        config.parent.mkdir()
        config.write_text('[build]\nrustc-wrapper="../compiler-wrapper"\n')
        (self.root / 'src/lib.rs').write_text('#[test] fn current_value() { '
            'assert!(!cfg!(wrapper_changed), "configured wrapper changed"); }\n#[test] fn analysis() {}\n')
        def configured(root, environment, identify, command=()):
            return {'fixture': rust_build_inputs.tree(self.toolchain, identify),
                    'configured': rust_configured_tools.capture(root, environment, identify,
                                                               rust_build_inputs.program, command)[0]}
        with patch.object(rust_build_inputs, 'toolchain', side_effect=configured):
            self.assertEqual(self.invoke('--compile-only', str(self.manifest))[0], 0)
            before = self.capture()
            wrapper.write_text('#!/bin/sh\nexec "$@" --cfg wrapper_changed\n')
            os.utime(wrapper, (1, 1))
            after = self.capture()
            self.assertEqual(before['workspace'], after['workspace'])
            self.assertEqual(before['configuration'], after['configuration'])
            self.assertNotEqual(before['external'], after['external'])
            code, output = self.invoke('--run-only', str(self.manifest))
        self.assertEqual(code, 1)
        self.assertIn('configured wrapper changed', output)
        self.assertIn('Rust executable cache miss', output)

    def test_dependency_directory_aliases_bind_content_and_terminate_cycles(self):
        linked = self.root.parent / 'linked'
        linked.mkdir()
        (linked / 'value').write_text('first')
        (self.toolchain / 'linked').symlink_to(linked, target_is_directory=True)
        (linked / 'cycle').symlink_to(self.toolchain, target_is_directory=True)
        before = rust_build_inputs.tree(self.toolchain, manifests.file_identity)
        reference = before['entries']['linked']['content']['entries']['cycle']['content']
        self.assertEqual(reference['kind'], 'directory-reference')
        (linked / 'value').write_text('later')
        os.utime(linked / 'value', (1, 1))
        after = rust_build_inputs.tree(self.toolchain, manifests.file_identity)
        self.assertNotEqual(before, after)
        (linked / 'empty').mkdir()
        self.assertNotEqual(after, rust_build_inputs.tree(self.toolchain, manifests.file_identity))

    def test_relative_tool_paths_resolve_from_the_build_checkout(self):
        executable = self.root / 'tools/compiler'
        executable.parent.mkdir()
        executable.write_text('#!/bin/sh\nexit 0\n')
        executable.chmod(0o755)
        for command in ('tools/compiler', 'compiler'):
            value = rust_build_inputs.program(command, self.root, {'PATH':'tools'}, manifests.file_identity)
            self.assertEqual(value['resolved'], str(executable))
            self.assertEqual(value['content'], manifests.file_identity(executable))
        missing = rust_build_inputs.program('missing', self.root, {'PATH':'tools'}, manifests.file_identity)
        self.assertEqual(missing['kind'], 'absent')

    def test_dependency_resolution_failure_preserves_the_actionable_cargo_diagnostic(self):
        with (self.root / 'Cargo.toml').open('a') as stream:
            stream.write('[dependencies]\nmissing={path="../missing-dependency"}\n')
        with self.assertRaisesRegex(ValueError, 'missing-dependency') as raised:
            self.capture()
        self.assertIn('Rust dependency resolution failed', str(raised.exception))

    def test_external_dependency_replacement_rebuilds_even_with_an_old_timestamp(self):
        dependency = self.root.parent / 'dependency'
        dependency.mkdir()
        (dependency / 'Cargo.toml').write_text('[package]\nname="dependency"\nversion="0.1.0"\nedition="2024"\n[lib]\npath="lib.rs"\n')
        source = dependency / 'lib.rs'
        source.write_text('pub fn value() -> u8 { 1 }\n')
        with (self.root / 'Cargo.toml').open('a') as stream:
            stream.write('[dependencies]\ndependency={path="../dependency"}\n')
        (self.root / 'src/lib.rs').write_text('#[test] fn current_value() { assert_eq!(dependency::value(), 1, "external dependency changed"); }\n#[test] fn analysis() {}\n')
        subprocess.run(('cargo', 'generate-lockfile', '--offline'), cwd=self.root, check=True,
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        before = self.capture()
        source.write_text('pub fn value() -> u8 { 2 }\n')
        os.utime(source, (1, 1))
        self.assertEqual(before['workspace_sha256'], self.capture()['workspace_sha256'])
        code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 1, output)
        self.assertIn('external dependency changed', output)
        self.assertEqual(source.stat().st_mtime_ns, 1_000_000_000)

    def test_modified_generated_input_is_reproduced_before_reusing_a_test_generation(self):
        (self.root / 'build.rs').write_text('fn main() {\n'
            'let path=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("value.rs");\n'
            'std::fs::write(path, "pub fn value() -> u8 { 1 }\\n").unwrap();\n'
            'println!("cargo:rerun-if-changed=build.rs");\n}\n')
        (self.root / 'src/lib.rs').write_text('include!(concat!(env!("OUT_DIR"), "/value.rs"));\n'
            '#[test] fn current_value() { assert_eq!(value(), 1); }\n#[test] fn analysis() {}\n')
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        value = json.loads(self.manifest.read_text())
        generated = next(Path(path) / 'value.rs' for path in value['generated']
                         if (Path(path) / 'value.rs').is_file())
        generated.write_text('pub fn value() -> u8 { 2 }\n')
        os.utime(generated, (1, 1))
        code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 0, output)
        self.assertIn('generated build inputs changed', output)
        self.assertEqual(generated.read_text(), 'pub fn value() -> u8 { 1 }\n')

    def test_generated_inventory_supports_a_custom_private_cargo_target(self):
        with (self.root / '.gitignore').open('a') as stream:
            stream.write('/build-cache\n')
        (self.root / 'build.rs').write_text('fn main() {}\n')
        with patch.dict(os.environ, {'CARGO_TARGET_DIR':'build-cache'}):
            code, output = self.invoke('--compile-only', str(self.manifest))
            self.assertEqual(code, 0, output)
            generated = json.loads(self.manifest.read_text())['generated']
            self.assertTrue(any(Path(path).is_relative_to(self.root / 'build-cache') for path in generated))
            self.assertTrue(manifests.generated_outputs_match(self.manifest))
            with patch.object(runner, 'compile_tests', side_effect=AssertionError('redundant compilation')):
                code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
            self.assertEqual(code, 0, output)

    def test_duplicate_or_symlinked_executables_are_not_accepted(self):
        binary = self.binary()
        build = self.capture()
        runner.write_binary_manifest(self.manifest, [binary], build=build)
        value = json.loads(self.manifest.read_text())
        value['binaries'] *= 2
        self.manifest.write_text(json.dumps(value))
        with self.assertRaisesRegex(manifests.StaleManifest, 'duplicate'):
            runner.read_binary_manifest(self.manifest, build=build)
        copies = runner.write_binary_manifest(self.manifest, [binary], build=build)
        saved = copies[0].path
        destination = saved.with_name('outside')
        saved.rename(destination)
        saved.symlink_to(destination)
        with self.assertRaisesRegex(manifests.StaleManifest, 'symlink'):
            runner.read_binary_manifest(self.manifest, build=build)

    def test_old_manifest_and_old_timestamp_source_rebuild_and_execute_current_code(self):
        self.manifest.parent.mkdir()
        self.manifest.write_text(json.dumps({'schema_version':1, 'binaries':[]}))
        code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 0, output)
        self.assertIn('rebuilding in this invocation', output)
        self.assertIn('test fixture::current_value ... ok', output)
        first = json.loads(self.manifest.read_text())
        source = self.root / 'src/lib.rs'
        source.write_text('#[test] fn current_value() { panic!("new code executed"); }\n#[test] fn analysis() {}\n')
        os.utime(source, (1, 1))
        code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 1, output)
        self.assertIn('new code executed', output)
        self.assertNotEqual(first['binaries'][0]['identity'], json.loads(self.manifest.read_text())['binaries'][0]['identity'])

    def test_repeated_compilation_reuses_the_same_private_executable_object(self):
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        first = json.loads(self.manifest.read_text())['binaries'][0]['path']
        with patch('rust_test_object_store.clone_or_copy', side_effect=AssertionError('duplicate executable copy')):
            code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        self.assertEqual(json.loads(self.manifest.read_text())['binaries'][0]['path'], first)

    def test_busy_object_lock_uses_a_private_copy_without_waiting(self):
        binary = self.binary()
        expected = manifests.executable_identity(binary.path)
        objects = self.root / 'target/verify/rust-executables/objects'
        objects.mkdir(parents=True)
        with (objects / (expected['sha256'] + '.lock')).open('w') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            copies = runner.write_binary_manifest(self.manifest, [binary], build=self.capture())
        self.assertIn('generation-', str(copies[0].path))
        self.assertEqual(manifests.executable_identity(copies[0].path), expected)

    def test_unusable_object_index_falls_back_without_changing_existing_data(self):
        binary = self.binary()
        objects = self.root / 'target/verify/rust-executables/objects'
        objects.parent.mkdir(parents=True)
        objects.write_text('existing data')
        copies = runner.write_binary_manifest(self.manifest, [binary], build=self.capture())
        self.assertIn('generation-', str(copies[0].path))
        self.assertEqual(objects.read_text(), 'existing data')
        self.assertEqual(manifests.executable_identity(copies[0].path), manifests.executable_identity(binary.path))

    def test_aliased_object_index_does_not_block_subsequent_cargo_freshness(self):
        objects = self.root / 'target/verify/rust-executables/objects'
        objects.parent.mkdir(parents=True)
        outside = self.root.parent / 'outside-objects'
        outside.mkdir()
        objects.symlink_to(outside, target_is_directory=True)
        for _ in range(2):
            code, output = self.invoke('--compile-only', str(self.manifest))
            self.assertEqual(code, 0, output)
            self.assertIn('generation-', json.loads(self.manifest.read_text())['binaries'][0]['path'])
        self.assertEqual(list(outside.iterdir()), [])

    def test_valid_generation_runs_without_cargo_but_changed_binary_is_rebuilt(self):
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        with patch.object(runner, 'compile_tests', side_effect=AssertionError('redundant compilation')):
            code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 0, output)
        value = json.loads(self.manifest.read_text())
        binary = Path(value['binaries'][0]['path'])
        binary.chmod(0o755)
        binary.write_text('#!/bin/sh\nexit 19\n')
        # A concurrent input-key change must not mask executable corruption.
        (self.root / 'README.md').write_text('unrelated source change\n')
        code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 0, output)
        self.assertIn('test fixture::current_value ... ok', output)
        self.assertEqual(binary.read_text(), '#!/bin/sh\nexit 19\n')

    def test_fresh_source_already_built_by_an_earlier_stage_is_not_invalidated_again(self):
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        source = self.root / 'src/lib.rs'
        source.write_text('#[test] fn current_value() { assert_eq!(2, 2); }\n#[test] fn analysis() {}\n')
        current = runner.compile_tests()
        source_stamp = source.stat().st_mtime_ns
        binary_stamp = current[0].path.stat().st_mtime_ns
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        self.assertEqual(source.stat().st_mtime_ns, source_stamp)
        self.assertEqual(current[0].path.stat().st_mtime_ns, binary_stamp)

    def test_a_damaged_mutable_build_cannot_replace_the_sealed_generation(self):
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        row = json.loads(self.manifest.read_text())['binaries'][0]
        original = Path(row['build_path'])
        original.write_text('#!/bin/sh\nexit 19\n')
        with patch.object(runner, 'compile_tests', side_effect=AssertionError('sealed generation already exists')):
            code, output = self.invoke('--run-only', str(self.manifest), '--lane', 'primary')
        self.assertEqual(code, 0, output)
        code, output = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 0, output)
        self.assertEqual(manifests.executable_identity(original), row['identity'])

    def test_mutation_during_compilation_or_execution_cannot_return_success(self):
        binary = self.binary()
        def mutate(*args, **kwargs):
            (self.root / 'fixtures/value').write_text('during operation\n')
            return [binary]
        with patch.object(runner, 'compile_tests', side_effect=mutate):
            code, _ = self.invoke('--compile-only', str(self.manifest))
        self.assertEqual(code, 1)
        self.assertFalse(self.manifest.exists())
        runner.write_binary_manifest(self.manifest, [binary], build=self.capture())
        def changed_binary(binaries, *args, **kwargs):
            binaries[0].path.chmod(0o755)
            binaries[0].path.write_text('#!/bin/sh\nexit 9\n')
            return 0
        with patch.object(runner, 'run_tests', side_effect=changed_binary):
            code, _ = self.invoke('--run-only', str(self.manifest))
        self.assertEqual(code, 1)


if __name__ == '__main__':
    unittest.main()
