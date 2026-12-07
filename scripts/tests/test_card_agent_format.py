import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

import card_agent_format as formatting
from test_card_agent_workflow import card_tools


@unittest.skipUnless(shutil.which("cargo") and shutil.which("rustfmt"), "Rust tools required")
class FormatTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        (self.root / "Cargo.toml").write_text(
            '[package]\nname="format-test"\nversion="0.1.0"\nedition="2024"\n')
        (self.root / "src").mkdir()
        (self.root / "src/lib.rs").write_text("pub mod child;\npub fn test( ){ }\n")
        self.child = self.root / "src/child.rs"
        self.child.write_text("pub fn child( ){ }\n")
        self.job = {"job_kind": "parsed-consumer", "allowed_paths": ["src/lib.rs"],
                    "path_grant": {"max_changed_files": 1}}

    def test_stdin_format_does_not_recurse_into_ungranted_modules(self):
        self.assertEqual(formatting.format_changed(self.root, self.job, ["src/lib.rs"]), 1)
        self.assertEqual((self.root / "src/lib.rs").read_text(), "pub mod child;\npub fn test() {}\n")
        self.assertEqual(self.child.read_text(), "pub fn child( ){ }\n")

    def test_edition_matches_cargo_and_formatting_is_idempotent(self):
        path = self.root / "src/child.rs"
        self.job["allowed_paths"] = ["src/child.rs"]
        path.write_text("use std::{fmt, cmp};\npub fn child( ){ }\n")
        formatting.format_changed(self.root, self.job, ["src/child.rs"])
        expected = subprocess.run(("rustfmt", "--edition", "2024", "--emit", "stdout"),
            input=path.read_bytes(), capture_output=True, check=True).stdout
        self.assertEqual(path.read_bytes(), expected)
        self.assertTrue(expected.startswith(b"use std::{cmp, fmt};"))

    def test_outside_grant_symlink_and_readonly_are_rejected_before_format(self):
        with mock.patch.object(formatting.subprocess, "run") as run:
            with self.assertRaisesRegex(ValueError, "outside"):
                formatting.format_changed(self.root, self.job, ["src/child.rs"])
            (self.root / "src/lib.rs").unlink()
            (self.root / "src/lib.rs").symlink_to(self.child)
            with self.assertRaises(ValueError):
                formatting.format_changed(self.root, self.job, ["src/lib.rs"])
            with self.assertRaisesRegex(ValueError, "read-only"):
                formatting.format_changed(self.root, {**self.job, "job_kind": "investigation"}, [])
            run.assert_not_called()

    def test_refusals_name_the_paths_and_the_count_they_reject(self):
        """An editor cannot revert what the refusal does not name.

        ice-cap-217f0534 ran `cargo fmt --all`, which formats the whole
        workspace, and every later gates run died at this preflight. The
        message named nothing, so the editor spent its last minutes grepping
        this module to learn which of eighty-five edits it meant.
        """
        with mock.patch.object(formatting.subprocess, "run") as run:
            with self.assertRaises(ValueError) as outside:
                formatting.format_changed(self.root, self.job, ["src/child.rs", "src/lib.rs"])
            self.assertIn("src/child.rs", str(outside.exception))
            self.assertNotIn("src/lib.rs", str(outside.exception))
            self.assertIn("cargo fmt --all", str(outside.exception))

            many = [f"src/extra{index}.rs" for index in range(12)]
            with self.assertRaises(ValueError) as bounded:
                formatting.format_changed(self.root, {**self.job, "allowed_paths": []}, many)
            self.assertIn("and 4 more", str(bounded.exception))
            self.assertEqual(str(bounded.exception).count("src/extra"), 8)

            with self.assertRaisesRegex(ValueError, r"limit: 2 of 1"):
                formatting.format_changed(
                    self.root, {**self.job, "allowed_paths": ["src/lib.rs", "src/child.rs"]},
                    ["src/lib.rs", "src/child.rs"])
            run.assert_not_called()

    def test_syntax_failure_writes_nothing(self):
        self.job["allowed_paths"].append("src/child.rs")
        self.job["path_grant"]["max_changed_files"] = 2
        self.child.write_text("this is not Rust {\n")
        with self.assertRaisesRegex(ValueError, "format preflight failed"):
            formatting.format_changed(self.root, self.job, ["src/lib.rs", "src/child.rs"])
        self.assertEqual((self.root / "src/lib.rs").read_text(), "pub mod child;\npub fn test( ){ }\n")


class FormatBoundaryTests(unittest.TestCase):
    def test_preflight_failure_precedes_check_and_validator_never_formats(self):
        with mock.patch.object(card_tools, "check_environment", return_value={}), \
                mock.patch.object(card_tools, "exclusive_check_lock"), \
                mock.patch.object(card_tools, "format_job", side_effect=ValueError("format failure")) as fmt, \
                mock.patch.object(card_tools, "check_job_locked") as check:
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "0"}):
                with self.assertRaisesRegex(ValueError, "format failure"):
                    card_tools.check_job_with_lock(Path("/unused"), {}, [])
                check.assert_not_called()
            fmt.reset_mock()
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}):
                card_tools.check_job_with_lock(Path("/unused"), {}, [])
                fmt.assert_not_called()
                check.assert_called_once()
