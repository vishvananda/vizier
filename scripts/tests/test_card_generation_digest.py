"""Keep the generation key's byte contract while bounding path work."""

import hashlib
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_generation_cache as generation


def reference_digest(root, relatives):
    """The original per-file path algorithm, independent of the new walk."""
    result = hashlib.sha256()
    for relative in sorted(set(relatives)):
        top = root / relative
        if not top.exists():
            result.update(f"absent\0{relative}\0".encode())
            continue
        files = [top] if top.is_file() else []
        if not top.is_file():
            for parent, directories, names in os.walk(top):
                directories[:] = [name for name in directories if name != "__pycache__"]
                files.extend(Path(parent) / name for name in names if not name.endswith(".pyc"))
        for path in sorted(files):
            name = path.relative_to(root)
            if path.is_symlink():
                result.update(f"link\0{name}\0{os.readlink(path)}\0".encode())
            else:
                data = path.read_bytes()
                result.update(f"file\0{name}\0{int(os.access(path, os.X_OK))}\0{len(data)}\0".encode())
                result.update(data)
    return result.hexdigest()


class TreeDigestTests(unittest.TestCase):
    def test_exact_keys_keep_order_modes_missing_paths_and_symlinks(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in ["a/b", "a.b", "é space", "script", "byte.pyc", "__pycache__/ignored"]:
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(name.encode())
            (root / "script").chmod(0o755)
            (root / "link").symlink_to("script")
            (root / "broken").symlink_to("absent")
            (root / "directory-link").symlink_to("a", target_is_directory=True)
            for paths in [["."], ["a", "a.b", "missing", "a"], ["link", "broken"],
                          ["directory-link"], ["a/../script"], ["byte.pyc"]]:
                with self.subTest(paths=paths):
                    self.assertEqual(generation.tree_digest(root, paths), reference_digest(root, paths))
                    relative_root = Path(os.path.relpath(root))
                    self.assertEqual(generation.tree_digest(relative_root, paths),
                                     reference_digest(relative_root, paths))
            before = generation.tree_digest(root, ["."])
            (root / "script").chmod(0o644)
            after_mode = generation.tree_digest(root, ["."])
            self.assertNotEqual(before, after_mode)
            (root / "script").write_bytes(b"changed")
            self.assertNotEqual(after_mode, generation.tree_digest(root, ["."]))

    def test_path_ancestry_work_scales_with_directories_not_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for index in range(120):
                path = root / str(index % 3) / str(index)
                path.parent.mkdir(exist_ok=True)
                path.write_bytes(b"fixture")
            relative_to = Path.relative_to
            with mock.patch.object(Path, "relative_to", autospec=True,
                                   side_effect=relative_to) as ancestry:
                actual = generation.tree_digest(root, ["."])
            self.assertLessEqual(ancestry.call_count, 4)
            self.assertEqual(actual, reference_digest(root, ["."]))


if __name__ == "__main__":
    unittest.main()
