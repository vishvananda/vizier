"""Fresh canonical preparation is temporary input, never verification credit."""

from contextlib import redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest
from unittest import mock

from test_card_agent_workflow import card_tools, implementation_job, provenance
import card_agent_canonical_sources as sources
from card_agent_process import OperationalFailure


OLD = "11111111-1111-4111-8111-111111111111"
NEW = "22222222-2222-4222-8222-222222222222"
OTHER = "33333333-3333-4333-8333-333333333333"


def row(oracle, name):
    return json.dumps({"oracle_id": oracle, "name": name}).encode() + b"\n"


class CanonicalSourceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.catalog = self.root / "fixtures/cards/sets/FEM/candidates.jsonl"
        self.catalog.parent.mkdir(parents=True)
        self.original = b"\r\n  " + row(OLD, "Existing Sentinel").rstrip(b"\n") + b"  \r\n\n"
        self.catalog.write_bytes(self.original)
        self.catalog.chmod(0o640)
        self.fresh = row(OLD, "Changed Unassigned") + row(NEW, "New Canonical Source")
        self.output = io.StringIO()
        self.redirect = redirect_stdout(self.output)
        self.redirect.__enter__()
        self.addCleanup(self.redirect.__exit__, None, None, None)

    def prepare(self, ids=None):
        return sources.prepared(self.root, "FEM", ids or [NEW], {}, mock.Mock())

    def assert_restored(self):
        self.assertEqual(self.catalog.read_bytes(), self.original)
        self.assertEqual(self.catalog.stat().st_mode & 0o777, 0o640)

    def test_newly_compilable_name_is_visible_only_inside_scope(self):
        os.utime(self.catalog, ns=(1_000_000_000, 1_000_000_000))
        with mock.patch.object(sources.os, "replace", wraps=os.replace) as replace, \
                mock.patch.object(sources, "refresh", return_value=self.fresh):
            with self.prepare():
                self.assertEqual(self.catalog.read_bytes(), self.original + row(NEW, "New Canonical Source"))
                self.assertNotIn(b"Changed Unassigned", self.catalog.read_bytes())
                self.assertEqual(replace.call_count, 1)
                self.assertGreater(self.catalog.stat().st_mtime_ns, 1_000_000_000)
            self.assertEqual(replace.call_count, 2)
        self.assert_restored()
        self.assertGreater(self.catalog.stat().st_mtime_ns, 1_000_000_000)
        self.assertIn("not behavior verification", self.output.getvalue())

    def test_an_earlier_refresh_prepares_only_the_catalog_it_read(self):
        """A packet union refreshes its sets at once, then prepares them in order from those results."""
        with mock.patch.object(sources, "refresh", return_value=self.fresh) as refresh:
            earlier = sources.refreshed(self.root, "FEM", {}, mock.Mock())
            with sources.prepared(self.root, "FEM", [NEW], {}, mock.Mock(), refreshed=earlier):
                self.assertEqual(self.catalog.read_bytes(), self.original + row(NEW, "New Canonical Source"))
        self.assertEqual(refresh.call_count, 1)
        self.assert_restored()
        with mock.patch.object(sources, "refresh") as refresh, \
                self.assertRaisesRegex(ValueError, "changed during source refresh"):
            with sources.prepared(self.root, "FEM", [NEW], {}, mock.Mock(),
                                  refreshed=(self.original + b"\n", self.fresh)):
                self.fail("a stale refresh must not prepare the catalog")
        refresh.assert_not_called()
        self.assert_restored()

    def test_identical_preparation_and_restoration_preserve_mtime_and_inode(self):
        self.original = row(NEW, "Already Canonical") + self.original
        self.catalog.write_bytes(self.original)
        fresh = row(NEW, "Already Canonical") + row(OLD, "Unassigned Change")
        for fail in (False, True):
            with self.subTest(fail=fail):
                os.utime(self.catalog, ns=(1_000_000_000, 1_000_000_000))
                original_stat = self.catalog.stat()
                with mock.patch.object(sources, "refresh", return_value=fresh), \
                        mock.patch.object(sources.os, "replace", wraps=os.replace) as replace:
                    try:
                        with self.prepare():
                            self.assert_restored()
                            self.assertEqual(self.catalog.stat().st_mtime_ns, original_stat.st_mtime_ns)
                            self.assertEqual(self.catalog.stat().st_ino, original_stat.st_ino)
                            if fail:
                                raise RuntimeError("behavior failed")
                    except RuntimeError as error:
                        self.assertTrue(fail)
                        self.assertEqual(str(error), "behavior failed")
                    replace.assert_not_called()
                self.assert_restored()
                self.assertEqual(self.catalog.stat().st_mtime_ns, original_stat.st_mtime_ns)
                self.assertEqual(self.catalog.stat().st_ino, original_stat.st_ino)

    def test_identical_preparation_still_rejects_and_restores_child_changes(self):
        self.original = row(NEW, "Already Canonical") + self.original
        self.catalog.write_bytes(self.original)
        for mutation in (lambda: self.catalog.write_bytes(b"unapproved source"),
                         lambda: self.catalog.chmod(0o600)):
            with self.subTest(mutation=mutation), \
                    mock.patch.object(sources, "refresh", return_value=self.original):
                with self.assertRaisesRegex(ValueError, "changed during scoped"), self.prepare():
                    mutation()
                self.assert_restored()

    def test_restoration_replaces_identical_symlink_without_touching_its_target(self):
        sentinel = self.root / "outside.jsonl"
        sentinel.write_bytes(self.original)
        sentinel.chmod(0o640)
        os.utime(sentinel, ns=(1_000_000_000, 1_000_000_000))
        with mock.patch.object(sources, "refresh", return_value=self.fresh):
            with self.assertRaisesRegex(ValueError, "symlink"), self.prepare():
                self.catalog.unlink()
                self.catalog.symlink_to(sentinel)
        self.assertFalse(self.catalog.is_symlink())
        self.assert_restored()
        self.assertEqual(sentinel.read_bytes(), self.original)
        self.assertEqual(sentinel.stat().st_mtime_ns, 1_000_000_000)

    def test_existing_assigned_row_changes_without_reformatting_other_rows(self):
        original = row(NEW, "Old Assigned") + self.original
        fresh = row(NEW, "Fresh Assigned").rstrip(b"\n")
        self.assertEqual(sources.assigned_catalog(original, fresh, {NEW}),
                         row(NEW, "Fresh Assigned") + self.original)

    def test_invalid_fresh_or_duplicate_identity_never_reaches_behavior(self):
        for fresh in (row(OLD, "Only Old"), self.fresh + row(NEW, "Duplicate"), b"invalid json"):
            with self.subTest(fresh=fresh), mock.patch.object(sources, "refresh", return_value=fresh):
                with self.assertRaises(ValueError), self.prepare():
                    self.fail("invalid catalog entered behavior phase")
                self.assert_restored()
        with self.assertRaisesRegex(ValueError, "distinct"), self.prepare([NEW, NEW]):
            self.fail("duplicate assignment entered behavior phase")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            sources.assigned_catalog(self.original + row(OLD, "Duplicate"), self.fresh, {NEW})

    def test_failure_timeout_and_interrupt_restore_before_propagating(self):
        for error in (subprocess.CalledProcessError(1, ["adapter"]),
                      OperationalFailure("timeout", ["adapter"], "deadline"), KeyboardInterrupt()):
            with self.subTest(error=type(error).__name__), mock.patch.object(sources, "refresh", return_value=self.fresh):
                with self.assertRaises(type(error)) as raised, self.prepare():
                    raise error
                self.assertIs(raised.exception, error)
                self.assert_restored()

    def test_failing_refresh_helper_also_restores_any_unexpected_catalog_write(self):
        failure = subprocess.CalledProcessError(1, ["compiler"])
        def failed(*arguments):
            self.catalog.write_bytes(b"unexpected compiler write")
            raise failure
        with mock.patch.object(sources, "refresh", side_effect=failed):
            with self.assertRaises(subprocess.CalledProcessError) as raised, self.prepare():
                self.fail("failed compiler entered behavior phase")
        self.assertIs(raised.exception, failure)
        self.assert_restored()

    def test_unexpected_successful_child_write_or_chmod_cannot_be_blessed(self):
        for mutation in (lambda: self.catalog.write_bytes(b"unapproved source"),
                         lambda: self.catalog.chmod(0o600)):
            with self.subTest(mutation=mutation), mock.patch.object(sources, "refresh", return_value=self.fresh):
                with self.assertRaisesRegex(ValueError, "changed during scoped"), self.prepare():
                    mutation()
                self.assert_restored()

    def test_nonregular_and_symlink_catalogs_are_rejected(self):
        self.catalog.unlink()
        sentinel = self.root / "outside.jsonl"
        sentinel.write_bytes(b"external sentinel")
        self.catalog.symlink_to(sentinel)
        with self.assertRaisesRegex(ValueError, "symlink"), self.prepare():
            self.fail("symlink accepted")
        self.assertEqual(sentinel.read_bytes(), b"external sentinel")
        self.catalog.unlink()
        self.catalog.mkdir()
        with self.assertRaisesRegex(ValueError, "existing catalog"), self.prepare():
            self.fail("directory accepted")

    def test_parent_substitution_cannot_write_outside_the_original_catalog(self):
        outside = self.root / "outside"
        outside.mkdir()
        sentinel = outside / "candidates.jsonl"
        sentinel.write_bytes(b"external sentinel")
        old_parent = self.catalog.parent.with_name("retained-parent")
        with mock.patch.object(sources, "refresh", return_value=self.fresh):
            with self.assertRaisesRegex(ValueError, "parent directory changed"), self.prepare():
                self.catalog.parent.rename(old_parent)
                self.catalog.parent.symlink_to(outside, target_is_directory=True)
        self.assertEqual(sentinel.read_bytes(), b"external sentinel")
        self.assertTrue((old_parent / "candidates.jsonl").is_file())

    def test_refresh_checks_pin_before_compiler_and_never_promotes(self):
        commands = []
        def checked(command, root, environment):
            commands.append(command)
            if command[1].endswith("card_set_refresh.py"):
                self.assertEqual(command[2:4], ("--root", str(self.root)))
                self.assertEqual(command[4], "--published-faces")
                self.assertTrue(command[5].endswith("oracle-faces.jsonl.gz"))
                self.assertTrue(command[6].endswith("oracle-grammar-source.jsonl.gz"))
                Path(command[-2]).write_bytes(self.fresh)
        with tempfile.TemporaryDirectory() as directory:
            result = sources.refresh(self.root, "FEM", Path(directory), {}, checked)
        self.assertEqual(result, self.fresh)
        self.assertIn("source-inventory", commands[0])
        self.assertEqual(len(commands), 2)
        self.assertFalse(any("promote" in str(command) or "evidence" in str(command) for command in commands))
        failed = mock.Mock(side_effect=[None, subprocess.CalledProcessError(1, commands[1])])
        with self.assertRaises(subprocess.CalledProcessError):
            sources.refresh(self.root, "FEM", self.root, {}, failed)
        self.assertEqual(failed.call_count, 2)

    def test_normal_check_restores_before_promotion_and_propagates_behavior_failure(self):
        job = implementation_job("compiler-cluster")
        job["set_code"] = "FEM"
        promotions = [(NEW, ["foundation.effects.example", "set.FEM.example"])]
        for fail in (False, True):
            stages = []
            def checked(command, root, environment=None):
                if "vizier-compliance-adapter" in command or "--adapter" in command:
                    self.assertIn(NEW.encode(), self.catalog.read_bytes())
                    stages.append("build" if command[0] == "cargo" else "behavior")
                    if fail and "--adapter" in command:
                        raise subprocess.CalledProcessError(1, command)
                if "scripts/card_promotion.py" in command:
                    self.assert_restored()
                    stages.append("promotion")
                if "scripts/check-card-agent-cardpack.sh" in command:
                    self.assert_restored()
                    stages.append("cardpack")
            with self.subTest(fail=fail), mock.patch.object(sources, "refresh", return_value=self.fresh), \
                    mock.patch.object(card_tools, "promotion_specs", return_value=promotions), \
                    mock.patch.object(card_tools, "case_is_indexed", return_value=True), \
                    mock.patch.object(card_tools, "check_assigned_cases"), \
                    mock.patch.object(card_tools, "check_environment", return_value={}), \
                    mock.patch.object(card_tools, "check_candidate_architecture"), \
                    mock.patch.object(card_tools, "check_exact_rust_tests"), \
                    mock.patch.object(card_tools, "checked", side_effect=checked):
                if fail:
                    with self.assertRaises(subprocess.CalledProcessError):
                        card_tools.check_implementation_job(self.root, job)
                else:
                    card_tools.check_implementation_job(self.root, job)
            self.assertEqual(stages, ["build", "behavior"] + ([] if fail else ["promotion", "cardpack"]))
            self.assert_restored()

    def test_shared_target_lock_prevents_another_assignment_swizzling_the_adapter(self):
        built = self.root / "target/adapter-input"
        first_ready, release_first, second_done = (threading.Event() for _ in range(3))
        errors = []
        def body(root, job, arguments):
            with sources.prepared(root, "FEM", [job["oracle"]], {}, mock.Mock()):
                built.write_bytes(self.catalog.read_bytes())
                if job["oracle"] == NEW:
                    first_ready.set()
                    if not release_first.wait(3):
                        raise AssertionError("first check was not released")
                    self.assertIn(NEW.encode(), built.read_bytes())
                    self.assertNotIn(OTHER.encode(), built.read_bytes())
                else:
                    second_done.set()
        def run(oracle):
            try:
                card_tools.check_job_with_lock(self.root, {"oracle": oracle}, [])
            except BaseException as error:
                errors.append(error)
        with mock.patch.object(sources, "refresh", return_value=self.fresh + row(OTHER, "Second Source")), \
                mock.patch.object(card_tools, "check_environment", return_value={}), \
                mock.patch.object(card_tools, "format_job"), \
                mock.patch.object(card_tools, "check_job_locked", side_effect=body):
            first, second = threading.Thread(target=run, args=(NEW,)), threading.Thread(target=run, args=(OTHER,))
            first.start()
            try:
                self.assertTrue(first_ready.wait(3))
                second.start()
                self.assertFalse(second_done.wait(0.1))
            finally:
                release_first.set()
                first.join(3)
                if second.ident is not None:
                    second.join(3)
            self.assertFalse(first.is_alive() or second.is_alive())
        self.assertEqual(errors, [])
        self.assertTrue(second_done.is_set())
        self.assert_restored()

    def test_provenance_pins_new_helper_and_keeps_prior_history_valid(self):
        def git(*args):
            return subprocess.check_output(("git", *args), cwd=self.root, text=True).strip()
        git("init", "-q")
        git("config", "user.name", "Canonical Source Test")
        git("config", "user.email", "canonical@example.invalid")
        scripts = self.root / "scripts"
        scripts.mkdir()
        for name in (provenance.PROMPTS["compiler-cluster"], provenance.GOALS["compiler-cluster"],
                     "card_agent_tools.py", "card_agent_context.py", "card_agent_contract.py",
                     "card_agent_dossier.py", "card_agent_snapshots.py"):
            (scripts / name).write_text("old helper\n")
        git("add", ".")
        git("commit", "-qm", "Prior workflow")
        prior = git("rev-parse", "HEAD")
        helper = scripts / "card_agent_canonical_sources.py"
        helper.write_text("new helper\n")
        git("add", ".")
        git("commit", "-qm", "New workflow")
        receipt = provenance.capture(self.root, "compiler-cluster")
        self.assertEqual(receipt["canonical_sources_sha256"], hashlib.sha256(helper.read_bytes()).hexdigest())
        provenance.validate(receipt, self.root, "compiler-cluster")
        old = provenance.capture_commit(self.root, "compiler-cluster", prior)
        self.assertNotIn("canonical_sources_sha256", old)
        provenance.validate(old, self.root, "compiler-cluster")
        with self.assertRaisesRegex(ValueError, "differs"):
            provenance.validate({**receipt, "canonical_sources_sha256": "0" * 64}, self.root, "compiler-cluster")


if __name__ == "__main__":
    unittest.main()
