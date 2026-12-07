"""Generation reuse never crosses inputs and restores exactly what a run writes."""

from __future__ import annotations

import gzip
import importlib.util
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_generation_cache as generation
import card_set_refresh

spec = importlib.util.spec_from_file_location("prepare_compliance_corpus", SCRIPTS / "prepare-compliance-corpus.py")
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)


def write(path: Path, data: str | bytes, mode: int = 0o644) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data if isinstance(data, bytes) else data.encode())
    path.chmod(mode)
    return path


class Workspace:
    """A repository with one package, a built tool and its Cargo dep-info."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self.bin = root / "bin"
        write(root / "Cargo.toml", "[workspace]\n")
        write(root / "Cargo.lock", "lock\n")
        write(root / "crates/tool/Cargo.toml", "[package]\n")
        self.source = write(root / "crates/tool/src/main.rs", "fn main() {}\n")
        self.embedded = write(root / "fixtures/cards/embedded.jsonl", "{}\n")
        write(self.bin / "rustc", f"#!{sys.executable}\nprint('rustc 1.0 (fixture)')\n", 0o755)
        self.tool = write(root / "target/debug/cardpack", f"#!{sys.executable}\n" + '''
import json, pathlib, sys
log = pathlib.Path(__file__).resolve().parents[2] / "tool-calls.jsonl"
with log.open("a") as stream:
    stream.write(json.dumps(sys.argv[1:]) + "\\n")
assert sys.argv[1:4] == ["refresh-sets", "--oracle-grammar", "--published-faces"]
assert pathlib.Path(sys.argv[4]).is_file()
assert sys.argv[5] == "-"
oracle = sys.stdin.read()
paths = sys.argv[6:]
for index in range(0, len(paths), 3):
    inventory, candidates, audit = map(pathlib.Path, paths[index:index + 3])
    candidates.write_text(inventory.read_text() + oracle)
    audit.write_text(json.dumps({"inventory": inventory.read_text()}))
''', 0o755)
        self.dep_info()

    def dep_info(self, *extra: Path) -> None:
        files = [self.source, self.embedded, *extra]
        write(self.tool.with_suffix(".d"),
              f"{self.tool}: " + " ".join(str(path) for path in files) + "\n")

    def environment(self) -> dict[str, str]:
        return {**os.environ, "PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}",
                "CARGO_HOME": str(self.root / "cargo-home")}

    def fingerprint(self) -> str | None:
        with mock.patch.dict(os.environ, self.environment()):
            return generation.tool_fingerprint(self.root, [self.tool], ("cardpack",), os.environ)


class CacheStoreTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.cache = generation.Cache(Path(temporary.name) / "cache")
        self.key = {"namespace": "test", "input": "a"}

    def test_round_trip_and_every_key_field_separates_entries(self) -> None:
        self.assertIsNone(self.cache.get("test", self.key))
        self.cache.put("test", self.key, {"out": b"bytes"})
        self.assertEqual(self.cache.get("test", self.key), {"out": b"bytes"})
        self.assertIsNone(self.cache.get("test", {**self.key, "input": "b"}))
        self.assertIsNone(self.cache.get("other", self.key))

    def test_damaged_blobs_and_entries_are_misses(self) -> None:
        self.cache.put("test", self.key, {"out": b"bytes"})
        blob = next((self.cache.root / "blobs").glob("*/*"))
        blob.write_bytes(b"other")
        self.assertIsNone(self.cache.get("test", self.key))
        self.cache.put("test", self.key, {"out": b"bytes"})
        self.assertEqual(self.cache.get("test", self.key), {"out": b"bytes"})
        entry = next((self.cache.root / "entries").glob("*/*.json"))
        record = json.loads(entry.read_text())
        record["key"]["input"] = "forged"
        entry.write_text(json.dumps(record))
        self.assertIsNone(self.cache.get("test", self.key))
        blob.unlink()
        entry.write_text("{broken")
        self.assertIsNone(self.cache.get("test", self.key))

    def test_identical_outputs_share_one_blob_and_pruning_keeps_recent_entries(self) -> None:
        for number in range(4):
            self.cache.put("test", {"input": number}, {"out": b"same", "own": bytes([number])})
        self.assertEqual(len(list((self.cache.root / "blobs").glob("*/*"))), 5)
        small = generation.Cache(self.cache.root, maximum_bytes=1)
        old = next(iter(sorted((self.cache.root / "entries").glob("*/*.json"))))
        os.utime(old, (1, 1))
        for blob in (self.cache.root / "blobs").glob("*/*"):
            os.utime(blob, (1, 1))
        small.prune()
        self.assertFalse(old.exists())
        remaining = list((self.cache.root / "entries").glob("*/*.json"))
        self.assertTrue(remaining)
        for entry in remaining:
            key = json.loads(entry.read_text())["key"]
            self.assertIsNotNone(self.cache.get("test", key))

    def test_unwritable_cache_keeps_the_fresh_result(self) -> None:
        with mock.patch.object(generation.os, "replace", side_effect=PermissionError):
            self.cache.put("test", self.key, {"out": b"bytes"})
        self.assertIsNone(self.cache.get("test", self.key))

    def test_mode_is_explicit(self) -> None:
        self.assertEqual(generation.mode({}), "use")
        for value in generation.MODES:
            self.assertEqual(generation.mode({generation.MODE_VARIABLE: value}), value)
        with self.assertRaises(ValueError):
            generation.mode({generation.MODE_VARIABLE: "sometimes"})


class ToolFingerprintTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.workspace = Workspace(self.directory / "first")

    def test_compiled_sources_lock_toolchain_and_build_settings_change_it(self) -> None:
        workspace = self.workspace
        before = workspace.fingerprint()
        self.assertIsNotNone(before)
        changes = [
            lambda: workspace.source.write_text("fn main() { changed() }\n"),
            lambda: workspace.embedded.write_text("{\"changed\": true}\n"),
            lambda: (workspace.root / "Cargo.lock").write_text("other lock\n"),
            lambda: (workspace.root / "crates/tool/Cargo.toml").write_text("[package]\nfeatures\n"),
            lambda: write(workspace.root / ".cargo/config.toml", "[build]\n"),
            lambda: write(workspace.bin / "rustc", f"#!{sys.executable}\nprint('rustc 2.0')\n", 0o755),
            lambda: workspace.dep_info(write(workspace.root / "crates/tool/src/new.rs", "")),
        ]
        seen = {before}
        for change in changes:
            change()
            value = workspace.fingerprint()
            self.assertNotIn(value, seen)
            seen.add(value)
        with mock.patch.dict(os.environ, {"RUSTFLAGS": "-C opt-level=3"}):
            self.assertNotIn(generation.tool_fingerprint(
                workspace.root, [workspace.tool], ("cardpack",),
                {**workspace.environment(), "RUSTFLAGS": "-C opt-level=3"}), seen)

    def test_the_same_sources_at_another_path_share_it(self) -> None:
        copy = self.directory / "second"
        shutil.copytree(self.workspace.root, copy, symlinks=True)
        moved = Workspace.__new__(Workspace)
        moved.root, moved.bin, moved.tool = copy, copy / "bin", copy / "target/debug/cardpack"
        moved.source = copy / "crates/tool/src/main.rs"
        moved.embedded = copy / "fixtures/cards/embedded.jsonl"
        moved.dep_info()
        with mock.patch.dict(os.environ, {"CARGO_HOME": str(self.directory / "home")}):
            first = generation.tool_fingerprint(self.workspace.root, [self.workspace.tool], ("cardpack",),
                                                {**self.workspace.environment(), "CARGO_HOME": str(self.directory / "home")})
            second = generation.tool_fingerprint(copy, [moved.tool], ("cardpack",),
                                                 {**moved.environment(), "CARGO_HOME": str(self.directory / "home")})
        self.assertEqual(first, second)
        self.assertNotEqual(first, generation.tool_fingerprint(
            copy, [moved.tool], ("other command",),
            {**moved.environment(), "CARGO_HOME": str(self.directory / "home")}))

    def test_unknown_inputs_disable_reuse(self) -> None:
        workspace = self.workspace
        write(workspace.root / "crates/tool/build.rs", "fn main() {}\n")
        self.assertIsNone(workspace.fingerprint())
        (workspace.root / "crates/tool/build.rs").unlink()
        outside = write(self.directory / "outside.rs", "")
        workspace.dep_info(outside)
        self.assertIsNone(workspace.fingerprint())
        workspace.tool.with_suffix(".d").unlink()
        self.assertIsNone(workspace.fingerprint())


class SetRefreshTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.workspace = Workspace(Path(temporary.name) / "repo")
        root = self.workspace.root
        self.snapshot = write(root / "oracle.jsonl.gz", gzip.compress(b"oracle-1\n"))
        self.faces = write(root / "faces.jsonl.gz", b"first archive")
        self.pin_archives()
        self.inventories = [write(root / f"target/card-sets/{code}/source-inventory.json", code)
                            for code in ("ARN", "ATQ")]
        self.environment = mock.patch.dict(os.environ, {
            **self.workspace.environment(),
            generation.ROOT_VARIABLE: str(root / "cache"),
        })
        self.environment.start()
        self.addCleanup(self.environment.stop)
        self.build = mock.patch.object(card_set_refresh, "build_cardpack", return_value=self.workspace.tool)
        self.build.start()
        self.addCleanup(self.build.stop)

    def triples(self) -> list[tuple[Path, Path, Path]]:
        return [(inventory, inventory.with_name("candidates.jsonl"), inventory.with_name("audit.json"))
                for inventory in self.inventories]

    def pin_archives(self) -> None:
        pins = {"oracle_grammar_source": self.snapshot, "oracle_grammar_faces": self.faces}
        write(self.workspace.root / "research/snapshot-manifest.json", json.dumps({
            "entries": {
                name: {"sha256": generation.file_sha256(path), "bytes": path.stat().st_size}
                for name, path in pins.items()
            },
        }))

    def refresh(self) -> tuple[dict, dict[str, bytes], list]:
        log = self.workspace.root / "tool-calls.jsonl"
        log.unlink(missing_ok=True)
        counts = card_set_refresh.run(self.workspace.root, self.snapshot, self.triples(), faces=self.faces)
        outputs = {str(path.relative_to(self.workspace.root)): path.read_bytes()
                   for triple in self.triples() for path in triple[1:]}
        calls = [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []
        return counts, outputs, calls

    def refreshed_sets(self, calls: list) -> list[str]:
        return [Path(path).parent.name for call in calls for path in call[5::3]]

    def test_hits_restore_identical_bytes_without_running_the_compiler(self) -> None:
        counts, fresh, calls = self.refresh()
        self.assertEqual(counts, {"generated": 2, "restored": 0})
        self.assertEqual(self.refreshed_sets(calls), ["ARN", "ATQ"])
        for triple in self.triples():
            for path in triple[1:]:
                path.unlink()
        counts, restored, calls = self.refresh()
        self.assertEqual(counts, {"generated": 0, "restored": 2})
        self.assertEqual(calls, [])
        self.assertEqual(restored, fresh)

    def test_inventory_snapshot_and_compiler_changes_miss(self) -> None:
        self.refresh()
        self.inventories[1].write_text("ATQ changed")
        counts, outputs, calls = self.refresh()
        self.assertEqual(self.refreshed_sets(calls), ["ATQ"])
        self.assertIn(b"ATQ changed", outputs["target/card-sets/ATQ/candidates.jsonl"])
        self.snapshot.write_bytes(gzip.compress(b"oracle-2\n"))
        with self.assertRaisesRegex(ValueError, "does not match the raw source pinned"):
            self.refresh()
        self.pin_archives()
        _, outputs, calls = self.refresh()
        self.assertEqual(self.refreshed_sets(calls), ["ARN", "ATQ"])
        self.assertIn(b"oracle-2", outputs["target/card-sets/ARN/candidates.jsonl"])
        _, _, calls = self.refresh()
        self.assertEqual(calls, [])
        self.workspace.source.write_text("fn main() { compiler_changed() }\n")
        _, _, calls = self.refresh()
        self.assertEqual(self.refreshed_sets(calls), ["ARN", "ATQ"])

    def test_published_face_archive_is_a_distinct_refresh_input(self) -> None:
        counts, _, _ = self.refresh()
        self.assertEqual(counts, {"generated": 2, "restored": 0})
        counts, _, _ = self.refresh()
        self.assertEqual(counts, {"generated": 0, "restored": 2})
        self.faces.write_bytes(b"second archive")
        with self.assertRaisesRegex(ValueError, "does not match the face archive pinned"):
            self.refresh()
        self.pin_archives()
        counts, _, calls = self.refresh()
        self.assertEqual(counts, {"generated": 2, "restored": 0})
        self.assertEqual(self.refreshed_sets(calls), ["ARN", "ATQ"])

    def test_verify_mode_regenerates_and_rejects_a_differing_entry(self) -> None:
        _, fresh, _ = self.refresh()
        cache = generation.Cache(generation.default_root(self.workspace.root))
        entry = next((cache.root / "entries" / card_set_refresh.NAMESPACE).glob("*.json"))
        key = json.loads(entry.read_text())["key"]
        target = next(triple for triple in self.triples()
                      if generation.file_sha256(triple[0]) == key["inventory_sha256"])
        cache.put(card_set_refresh.NAMESPACE, key, {"candidates": b"wrong", "audit": b"wrong"})
        with mock.patch.dict(os.environ, {generation.MODE_VARIABLE: "verify"}):
            with self.assertRaisesRegex(generation.CacheMismatch, "differs from fresh"):
                self.refresh()
        self.assertEqual(target[1].read_bytes(), fresh[str(target[1].relative_to(self.workspace.root))])
        with mock.patch.dict(os.environ, {generation.MODE_VARIABLE: "off"}):
            counts, _, calls = self.refresh()
        self.assertEqual(counts, {"generated": 2, "restored": 0})
        self.assertEqual(self.refreshed_sets(calls), ["ARN", "ATQ"])


class CompliancePreparationKeyTests(unittest.TestCase):
    def test_every_generator_input_changes_the_key(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            files = [
                write(source / "compliance/cases/foundation/a.mtg", "case"),
                write(source / "fixtures/card-support/ARN/cards/aa/a.json", "{}"),
                write(source / "fixtures/card-support/ARN/collection.json", "{}"),
                write(source / "fixtures/cards/sets/ARN/candidates.jsonl", ""),
                write(source / "fixtures/cards/sets/ARN/audit.json", "{}"),
                write(source / "fixtures/cards/unlimited-candidates.jsonl", ""),
                write(source / "fixtures/cards/unlimited-audit.json", "{}"),
                write(source / prepare.RULES, "rules"),
            ]
            seen = {json.dumps(prepare.input_key(source, []), sort_keys=True)}
            for path in files:
                path.write_text(path.read_text() + " changed")
                value = json.dumps(prepare.input_key(source, []), sort_keys=True)
                self.assertNotIn(value, seen, path)
                seen.add(value)
            value = json.dumps(prepare.input_key(source, ["set.ARN.case"]), sort_keys=True)
            self.assertNotIn(value, seen)
            write(source / "fixtures/card-support/ATQ/collection.json", "{}")
            self.assertNotIn(json.dumps(prepare.input_key(source, []), sort_keys=True), seen)
            unrelated = json.dumps(prepare.input_key(source, []), sort_keys=True)
            write(source / "design/notes.md", "unrelated")
            write(source / "compliance/runner/__pycache__/corpus.cpython-314.pyc", b"bytecode")
            self.assertEqual(json.dumps(prepare.input_key(source, []), sort_keys=True), unrelated)

    def test_a_hit_writes_what_the_generator_wrote(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "source"
            write(source / "compliance/corpus.conf", "suites = []\n")
            write(source / "fixtures/card-support/ARN/collection.json", "{}")
            calls = []

            def generate(root, output, pending):
                calls.append(pending)
                outputs = {"compliance/coverage/sets.conf": "generated\n",
                           "design/early-expansions/ARN-tracker.md": "tracker\n"}
                for relative, text in outputs.items():
                    write(output / relative, text)
                return {"summary": "generated 2", "outputs": outputs, "stdout": "generated 2\n"}

            def run(output: str) -> dict[str, bytes]:
                argv = ["prepare", "--source-root", str(source), "--output-root", str(Path(directory) / output)]
                with mock.patch.object(sys, "argv", argv), mock.patch.object(prepare, "generate", generate), \
                        mock.patch.dict(os.environ, {generation.ROOT_VARIABLE: str(Path(directory) / "cache")}):
                    self.assertEqual(prepare.main(), 0)
                root = Path(directory) / output
                return {str(path.relative_to(root)): path.read_bytes()
                        for path in root.rglob("*") if path.is_file()}

            fresh = run("first")
            self.assertEqual(run("second"), fresh)
            self.assertEqual(len(calls), 1)
            write(source / "fixtures/card-support/ARN/collection.json", "{\"changed\": 1}")
            run("third")
            self.assertEqual(len(calls), 2)


if __name__ == "__main__":
    unittest.main()
