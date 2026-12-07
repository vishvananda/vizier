"""Cargo configuration ownership, tool bytes, and actual compiler selection."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import rust_build_inputs as inputs
import rust_cargo_configuration as cargo_config
import rust_configured_tools as configured
import rust_test_manifest as manifests


class ConfiguredToolsTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.parent = Path(temporary.name).resolve()
        self.root = self.parent / 'source'
        (self.root / 'src').mkdir(parents=True)
        (self.root / 'Cargo.toml').write_text('[package]\nname="fixture"\nversion="0.1.0"\nedition="2024"\n')
        (self.root / 'src/lib.rs').write_text('pub fn value() {}\n')
        self.home = self.parent / 'cargo-home'
        self.home.mkdir()
        self.environment = {key: value for key, value in os.environ.items()
                            if not key.startswith(('RUSTC', 'RUSTDOC', 'CARGO_BUILD_RUST'))}
        self.environment['CARGO_HOME'] = str(self.home)

    def config(self, text, path=None):
        path = path or self.root / '.cargo/config.toml'
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def tool(self, name, text=None):
        path = self.parent / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text or '#!/bin/sh\nprintf "chosen-' + name + '\\n" >&2\nexit 23\n')
        path.chmod(0o755)
        return path

    def capture(self, environment=None, command=()):
        return configured.capture(self.root, environment or self.environment,
                                  manifests.file_identity, inputs.program, command)

    def test_relative_config_tool_bytes_change_with_old_mtime_and_unchanged_config(self):
        linker = self.tool('bin/linker')
        config = self.config('[target.host]\nlinker="./bin/linker"\n', self.parent / '.cargo/config.toml')
        before, _, _ = self.capture()
        self.assertEqual(before['programs']['target.host.linker']['path'], str(linker.parent.parent / './bin/linker'))
        linker.write_text('#!/bin/sh\nexit 24\n')
        os.utime(linker, (1, 1))
        after, _, _ = self.capture()
        self.assertEqual(before['files'], after['files'])
        self.assertNotEqual(before['programs'], after['programs'])
        self.assertIn(str(config), after['files'])

    def test_include_order_origin_and_optional_absence_match_actual_cargo(self):
        first = self.tool('first')
        second = self.tool('second')
        shared = self.parent / 'shared'
        shared.mkdir()
        (shared / 'first.toml').write_text('[build]\nrustc="./first"\n')
        (shared / 'second.toml').write_text('[build]\nrustc="./second"\n')
        self.config('include=["../../shared/first.toml", "../../shared/second.toml", '
                    '{path="optional.toml", optional=true}]\n')
        before, compiler, _ = self.capture()
        self.assertEqual(Path(compiler).resolve(), second)
        process = subprocess.run(['cargo', 'check', '--offline'], cwd=self.root,
            env=self.environment, capture_output=True, text=True)
        self.assertEqual(process.returncode, 101)
        self.assertIn('chosen-second', process.stderr)
        optional = self.config('[build]\nrustc="../first"\n', self.root / '.cargo/optional.toml')
        after, compiler, _ = self.capture()
        self.assertEqual(Path(compiler).resolve(), first)
        self.assertNotEqual(before['files'][str(optional)], after['files'][str(optional)])

    def test_legacy_filename_wins_and_ignored_modern_syntax_does_not_block(self):
        tool = self.tool('chosen')
        self.config('[build]\nrustc="../chosen"\n', self.root / '.cargo/config')
        ignored = self.config('this is not valid TOML or a secret to print\n')
        value, compiler, _ = self.capture()
        self.assertEqual(Path(compiler).resolve(), tool)
        self.assertIn(str(ignored), value['files'])

    def test_hierarchy_and_command_line_file_use_defining_directory(self):
        home_tool = self.tool('home-tool')
        local_tool = self.tool('source/local-tool')
        cli_tool = self.tool('cli-tool')
        self.config('[build]\nrustc="./home-tool"\n', self.home / 'config.toml')
        self.assertEqual(Path(self.capture()[1]), home_tool)
        self.config('[build]\nrustc="./local-tool"\n')
        self.assertEqual(Path(self.capture()[1]), local_tool)
        extra = self.config('[build]\nrustc="./cli-tool"\n', self.parent / 'extra/config.toml')
        self.assertEqual(Path(self.capture(command=['cargo', '--config', str(extra), 'test'])[1]), cli_tool)

    def test_cargo_home_which_is_an_ancestor_keeps_ancestor_precedence(self):
        chosen = self.tool('outer/inner/parent-compiler')
        self.config('[build]\nrustc="./parent-compiler"\n', self.parent / 'outer/inner/.cargo/config.toml')
        self.config('[build]\nrustc="missing-outer-compiler"\n', self.parent / 'outer/.cargo/config.toml')
        nested = self.parent / 'outer/inner/nested'
        nested.mkdir()
        environment = {**self.environment, 'CARGO_HOME': str(self.parent / 'outer/inner/.cargo')}
        value = cargo_config.Configuration(nested, environment, manifests.file_identity)
        self.assertEqual(Path(cargo_config.executable(value.compiler(environment))), chosen)

    def test_direct_rustc_environment_wins_over_cli_as_actual_cargo_does(self):
        selected = self.tool('direct')
        prefixed = self.tool('prefixed')
        cli = self.tool('cli')
        self.config('[build]\nrustc="missing-unused-compiler"\n')
        command = ['cargo', '--config', 'build.rustc=' + json.dumps(str(cli)), 'check', '--offline']
        for environment, expected in [({**self.environment, 'CARGO_BUILD_RUSTC': str(prefixed)}, cli),
                ({**self.environment, 'CARGO_BUILD_RUSTC': str(prefixed), 'RUSTC': str(selected)}, selected)]:
            _, compiler, _ = self.capture(environment, command)
            self.assertEqual(Path(compiler), expected)
            process = subprocess.run(command, cwd=self.root, env=environment, capture_output=True, text=True)
            self.assertEqual(process.returncode, 101)
            self.assertIn('chosen-' + expected.name, process.stderr)

    def test_child_env_paths_force_and_native_target_tools_bind_bytes(self):
        compiler = self.tool('source/compiler')
        cc = self.tool('source/native/cc')
        self.config('[build]\nrustc="./compiler"\n[env]\n'
            'RUSTC={value="ignored-selector",force=true}\n'
            'CC_custom_target={value="native/cc",relative=true,force=true}\n'
            'PRESERVED="fallback"\n')
        environment = {**self.environment, 'PRESERVED': 'existing-secret-value'}
        before, selected, child = self.capture(environment)
        self.assertEqual(Path(selected), compiler)
        self.assertEqual(child['RUSTC'], 'ignored-selector')
        self.assertEqual(child['PRESERVED'], 'existing-secret-value')
        self.assertEqual(Path(child['CC_custom_target']), cc)
        self.assertNotIn('existing-secret-value', json.dumps(before))
        cc.write_text('#!/bin/sh\nexit 24\n')
        os.utime(cc, (1, 1))
        after, _, _ = self.capture(environment)
        self.assertNotEqual(before['programs']['environment.CC_custom_target'],
                            after['programs']['environment.CC_custom_target'])

    def test_runner_array_merge_retains_the_first_program_origin(self):
        tool = self.tool('parent-runner')
        self.config('[target.host]\nrunner=["./parent-runner", "first"]\n', self.parent / '.cargo/config.toml')
        self.config('[target.host]\nrunner=["second"]\n')
        value, _, _ = self.capture()
        entry = value['programs']['target.host.runner']
        self.assertEqual(Path(entry['path']), tool)
        self.assertEqual(entry['arguments_sha256'], configured.digest(['first', 'second']))

    def test_runner_script_arguments_and_environment_commands_bind_actual_files(self):
        interpreter = self.tool('interpreter')
        script = self.parent / 'script.py'
        script.write_text('first script')
        self.config('[target.host]\nrunner=' + json.dumps([str(interpreter), str(script)]) + '\n')
        environment = {**self.environment, 'CARGO_TARGET_HOST_RUNNER': f'{interpreter} {script}'}
        before, _, _ = self.capture(environment)
        script.write_text('changed script')
        os.utime(script, (1, 1))
        after, _, _ = self.capture(environment)
        for key in ('target.host.runner', 'environment.CARGO_TARGET_HOST_RUNNER'):
            self.assertEqual(before['programs'][key]['arguments_sha256'], after['programs'][key]['arguments_sha256'])
            self.assertNotEqual(before['programs'][key]['argument_files'], after['programs'][key]['argument_files'])

    def test_inactive_target_shape_is_recorded_without_creating_an_extra_gate(self):
        self.config('[target.unused]\nrunner=[]\nlinker=42\n')
        value, _, _ = self.capture()
        self.assertEqual(value['programs']['target.unused.runner']['kind'], 'not-a-runner-command')
        self.assertEqual(value['programs']['target.unused.linker']['kind'], 'not-a-program-path')
        process = subprocess.run(['cargo', 'metadata', '--format-version=1', '--no-deps', '--offline'],
            cwd=self.root, env=self.environment, capture_output=True, text=True)
        self.assertEqual(process.returncode, 0, process.stderr)

    def test_long_runner_option_is_not_mistaken_for_an_invalid_file_path(self):
        interpreter = self.tool('interpreter')
        self.config('[target.unused]\nrunner=' + json.dumps([str(interpreter), 'x' * 32001]) + '\n')
        value, _, _ = self.capture()
        self.assertEqual(value['programs']['target.unused.runner']['argument_files'], {})

    def test_sysroot_comes_from_selected_compiler_and_binds_library_bytes(self):
        sysroot = self.parent / 'sysroot'
        (sysroot / 'bin').mkdir(parents=True)
        (sysroot / 'lib').mkdir()
        library = sysroot / 'lib/runtime'
        library.write_text('first')
        compiler = self.tool('source/compiler', '#!/bin/sh\nprintf "%s\\n" ' + str(sysroot) + '\n')
        self.config('[build]\nrustc="./compiler"\n')
        before = inputs.toolchain(self.root, self.environment, manifests.file_identity)
        self.assertEqual(before['sysroot'], str(sysroot))
        self.assertEqual(Path(before['configured']['programs']['selected-rustc']['path']), compiler)
        library.write_text('second')
        os.utime(library, (1, 1))
        after = inputs.toolchain(self.root, self.environment, manifests.file_identity)
        self.assertNotEqual(before['libraries'], after['libraries'])

    def test_include_cycles_and_required_missing_files_fail_before_build(self):
        self.config('include=["missing.toml"]\n')
        with self.assertRaisesRegex(ValueError, 'Required Cargo configuration include is missing'):
            self.capture()
        self.config('include=["config.toml"]\n')
        with self.assertRaisesRegex(ValueError, 'include cycle'):
            self.capture()

    def test_bad_config_and_special_files_fail_without_leaking_values_or_hanging(self):
        self.config('[build]\nrustc="private-value\n')
        with self.assertRaisesRegex(ValueError, 'Cannot parse Cargo configuration') as caught:
            self.capture()
        self.assertNotIn('private-value', str(caught.exception))
        (self.root / '.cargo/config.toml').unlink()
        os.mkfifo(self.root / '.cargo/config.toml')
        with self.assertRaisesRegex(ValueError, 'regular file'):
            self.capture()

    def test_parsed_bytes_must_match_the_identity_even_after_an_aba_replacement(self):
        path = self.config('[build]\njobs=1\n')
        original = path.read_bytes()
        calls = 0
        def replacing_identity(candidate):
            nonlocal calls
            calls += 1
            if calls > 1:
                path.write_bytes(original)
            result = manifests.file_identity(candidate)
            if calls == 1:
                path.write_text('[build]\njobs=2\n')
            return result
        with self.assertRaisesRegex(ValueError, 'changed during inspection'):
            cargo_config.read_file(path, replacing_identity)

    def test_config_alias_retarget_changes_identity_even_with_same_contents(self):
        a = self.config('[build]\njobs=2\n', self.parent / 'a.toml')
        b = self.config('[build]\njobs=2\n', self.parent / 'b.toml')
        link = self.root / '.cargo/config.toml'
        link.parent.mkdir()
        link.symlink_to(a)
        before, _, _ = self.capture()
        link.unlink()
        link.symlink_to(b)
        after, _, _ = self.capture()
        self.assertNotEqual(before['files'], after['files'])

    def test_inline_and_file_overrides_bind_included_content(self):
        include = self.config('[build]\njobs=2\n', self.parent / 'included.toml')
        command = ['cargo', '--config=include=["../included.toml"]', 'test', '--', '--config=ignored']
        before, _, _ = self.capture(command=command)
        include.write_text('[build]\njobs=3\n')
        os.utime(include, (1, 1))
        after, _, _ = self.capture(command=command)
        self.assertNotEqual(before['files'], after['files'])
        self.assertEqual(cargo_config.overrides(command), ['include=["../included.toml"]'])


if __name__ == '__main__':
    unittest.main()
