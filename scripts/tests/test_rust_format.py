from __future__ import annotations

import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).resolve().parents[1] / "check-rust-format.py"
SPEC = importlib.util.spec_from_file_location("rust_format", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
formatter = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(formatter)


class RustFormatTests(unittest.TestCase):
    def test_selection_includes_build_examples_tests_and_local_dependencies(self) -> None:
        kinds = ["lib", "bin", "example", "test", "bench", "custom-build"]
        roots = [{"src_path": f"/repo/{kind}.rs", "edition": "2024", "kind": [kind]} for kind in kinds]
        metadata = {"packages": [
            {"id": "workspace", "source": None, "targets": roots},
            {"id": "path", "source": None, "targets": [{"src_path": "/local/lib.rs", "edition": "2021"}]},
            {"id": "registry", "source": "registry+https://example.test", "targets": [{"src_path": "/third-party/lib.rs", "edition": "2021"}]},
        ], "workspace_members": ["workspace"]}
        expected = [(row["src_path"], row["edition"]) for row in roots] + [("/local/lib.rs", "2021")]
        self.assertEqual(formatter.targets(metadata), sorted(expected))

    def test_deduplication_and_conflicting_editions(self) -> None:
        target = {"src_path": "/local/lib.rs", "edition": "2024"}
        metadata = {"packages": [{"source": None, "targets": [target, dict(target)]}]}
        self.assertEqual(formatter.targets(metadata), [("/local/lib.rs", "2024")])
        metadata["packages"][0]["targets"][1]["edition"] = "2021"
        with self.assertRaisesRegex(ValueError, "conflicting editions"):
            formatter.targets(metadata)
        with self.assertRaisesRegex(ValueError, "no local formatting targets"):
            formatter.targets({"packages": []})

    def test_invocation_preserves_edition_recursion_and_failure(self) -> None:
        with patch.object(formatter.subprocess, "run") as run:
            formatter.check([("/local/lib.rs", "2021")])
        self.assertEqual(run.call_args.args[0], ("rustfmt", "--edition", "2021", "--check", "/local/lib.rs"))
        self.assertNotIn("skip_children", str(run.call_args))

    def test_real_formatter_checks_nested_modules_and_does_not_modify_them(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "lib.rs").write_text("mod nested;\n")
            child = root / "nested.rs"
            source = "pub fn unformatted( ){let x=1;}\n"
            child.write_text(source)
            result = formatter.check([(str(root / "lib.rs"), "2024")], root=root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("nested.rs", result.stdout)
            self.assertEqual(child.read_text(), source)

    def test_batches_keep_complete_inventory_without_mixing_editions(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            selected = []
            for index in range(9):
                path = root / str(index) / "lib.rs"
                path.parent.mkdir()
                path.write_text("// size\n" * (index + 1))
                selected.append((str(path), "2024" if index < 7 else "2021"))
            groups = formatter.batches(selected, 4)
            self.assertEqual(sorted(item for group in groups for item in group), sorted(selected))
            self.assertLessEqual(len(groups), 6)
            self.assertTrue(all(len({edition for _, edition in group}) == 1 for group in groups))


if __name__ == "__main__":
    unittest.main()
