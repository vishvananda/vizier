from __future__ import annotations

import contextlib
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from scripts import card_set


class OracleVerificationTests(unittest.TestCase):
    def test_batch_checks_every_pin_and_reads_snapshot_once(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            snapshot = Path(directory) / "oracle.gz"
            snapshot.write_bytes(b"pinned bytes")
            digest = hashlib.sha256(snapshot.read_bytes()).hexdigest()
            contexts = [card_set.set_context(code) for code in ("2ED", "ARN", "ATQ")]
            with (
                mock.patch.object(card_set.card_support, "load_collection",
                                  return_value={"oracle_sha256": digest}) as load,
                mock.patch.object(card_set, "load_support", side_effect=AssertionError),
                mock.patch.object(card_set, "verify_snapshot", wraps=card_set.verify_snapshot) as verify,
            ):
                card_set.verify_oracle_snapshots(contexts, snapshot)
            self.assertEqual(load.call_args_list,
                             [mock.call(value.collection, value.set_code) for value in contexts])
            verify.assert_called_once_with(snapshot, digest)
            snapshot.write_bytes(b"changed bytes")
            with mock.patch.object(card_set.card_support, "load_collection",
                                   return_value={"oracle_sha256": digest}):
                with self.assertRaisesRegex(ValueError, "pinned SHA-256"):
                    card_set.verify_oracle_snapshots(contexts, snapshot)

    def test_incompatible_pins_and_invalid_selection_fail_before_snapshot_read(self) -> None:
        contexts = [card_set.set_context(code) for code in ("ARN", "ATQ")]
        with (
            mock.patch.object(card_set.card_support, "load_collection", side_effect=[
                {"oracle_sha256": "a" * 64}, {"oracle_sha256": "b" * 64}
            ]),
            mock.patch.object(card_set, "verify_snapshot") as verify,
        ):
            with self.assertRaisesRegex(ValueError, "do not share one pinned"):
                card_set.verify_oracle_snapshots(contexts, Path("unused"))
            verify.assert_not_called()
        for selection in ([], [contexts[0], contexts[0]]):
            with self.assertRaisesRegex(ValueError, "distinct, nonempty"):
                card_set.verify_oracle_snapshots(selection, Path("unused"))

    def test_cli_accepts_batch_verification_but_rejects_duplicate_sets(self) -> None:
        with mock.patch.object(card_set, "verify_oracle_snapshots") as verify:
            self.assertEqual(card_set.main([
                "--set-code", "arn", "--set-code", "ATQ", "verify-oracle", "oracle.gz"
            ]), 0)
        self.assertEqual([context.set_code for context in verify.call_args.args[0]], ["ARN", "ATQ"])
        self.assertEqual(verify.call_args.args[1], Path("oracle.gz"))
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            card_set.main(["--set-code", "ARN", "--set-code", "arn", "verify-oracle"])


def set_codes(call: list[str]) -> list[str]:
    return [call[index + 1] for index, value in enumerate(call) if value == "--set-code"]


class CardSetRefreshShellTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        scripts = self.root / "scripts"
        scripts.mkdir()
        self.script = scripts / "update-card-set.sh"
        shutil.copy2(card_set.ROOT / "scripts/update-card-set.sh", self.script)
        for name in ("card_set_refresh.py", "card_generation_cache.py"):
            shutil.copy2(card_set.ROOT / "scripts" / name, scripts / name)
        self.codes = ("2ED", "ARN", "ATQ")
        self.audit = {
            "card_count": 1, "status_counts": {"parsed": 1},
            "semantic_clusters": [], "compiler_hash": "a" * 64,
        }
        for code in self.codes:
            candidates, audit = self.checked_paths(code)
            candidates.parent.mkdir(parents=True, exist_ok=True)
            candidates.write_text(code + "\n")
            audit.write_text(json.dumps(self.audit))
        policy = self.root / "policy/card-scale-architecture.json"
        policy.parent.mkdir()
        policy.write_text(json.dumps({"middle_tier": {"variant_usage": {}}}))
        snapshots = self.root / "research/snapshots"
        snapshots.mkdir(parents=True)
        self.snapshot = snapshots / "oracle-grammar-source.jsonl.gz"
        self.snapshot.write_bytes(gzip.compress(b"complete oracle stream\n"))
        self.faces = snapshots / "oracle-faces.jsonl.gz"
        self.faces.write_bytes(b"matched face archive")
        pins = {"oracle_grammar_source": self.snapshot, "oracle_grammar_faces": self.faces}
        (snapshots.parent / "snapshot-manifest.json").write_text(json.dumps({"entries": {
            name: {"sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                   "bytes": path.stat().st_size} for name, path in pins.items()
        }}))
        (snapshots / "default-cards.jsonl.gz").write_bytes(b"membership fixture")
        self.bin = self.root / "bin"
        self.bin.mkdir()
        manager = f"#!{sys.executable}\n" + '''
import json, os, pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
args = sys.argv[1:]
with (root / 'calls.jsonl').open('a') as output:
    output.write(json.dumps([pathlib.Path(__file__).name, *args]) + '\\n')
if 'source-inventory' in args:
    codes = [args[i + 1] for i, value in enumerate(args) if value == '--set-code']
    outputs = args[args.index('source-inventory') + 1:]
    assert len(outputs) == len(codes), (codes, outputs)
    for code, output in zip(codes, outputs):
        pathlib.Path(output).write_text(json.dumps({'set_code': code}))
'''
        for name in ("manage-card-set.py", "card_support.py"):
            (scripts / name).write_text(manager)
        cargo = self.bin / "cargo"
        cargo.write_text(f"#!{sys.executable}\n" + '''
import json, os, pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
args = sys.argv[1:]
with (root / 'calls.jsonl').open('a') as output:
    output.write(json.dumps(['cargo', *args]) + '\\n')
if args[0] == 'build':
    assert '--message-format=json-render-diagnostics' in args, args
    print(json.dumps({'reason': 'compiler-artifact', 'target': {'name': 'cardpack'},
                      'executable': str(root / 'bin' / 'cardpack')}))
    sys.exit(0)
sys.exit('expected a build')
''')
        cargo.chmod(0o755)
        cardpack = self.bin / "cardpack"
        cardpack.write_text(f"#!{sys.executable}\n" + '''
import json, os, pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
command = sys.argv[1:]
with (root / 'calls.jsonl').open('a') as output:
    output.write(json.dumps(['cardpack', *command]) + '\\n')
assert command[:3] == ['refresh-sets', '--oracle-grammar', '--published-faces'], command
assert pathlib.Path(command[3]).read_bytes() == b'matched face archive'
assert command[4] == '-', command
assert sys.stdin.buffer.read() == b'complete oracle stream\\n'
if os.environ.get('FAIL_REFRESH'):
    sys.exit(1)
paths = command[5:]
assert len(paths) % 3 == 0
for index in range(0, len(paths), 3):
    inventory, candidates, audit = map(pathlib.Path, paths[index:index + 3])
    code = json.loads(inventory.read_text())['set_code']
    candidates.write_text(code + '\\n')
    report = {'card_count': 1, 'status_counts': {'parsed': 1},
              'semantic_clusters': [], 'compiler_hash': 'a' * 64}
    if code == os.environ.get('STALE_SET'):
        report['card_count'] = 999
    audit.write_text(json.dumps(report))
''')
        cardpack.chmod(0o755)

    def checked_paths(self, code: str) -> tuple[Path, Path]:
        directory = self.root / "fixtures/cards"
        if code == "2ED":
            return directory / "unlimited-candidates.jsonl", directory / "unlimited-audit.json"
        return directory / "sets" / code / "candidates.jsonl", directory / "sets" / code / "audit.json"

    def run_refresh(self, *, check: bool = True, **variables: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["bash", str(self.script), *(["--check"] if check else []), *self.codes],
            env={**os.environ, "PATH": str(self.bin) + os.pathsep + os.environ["PATH"],
                 "VIZIER_ORACLE_GRAMMAR_SOURCE": str(self.snapshot),
                 "VIZIER_ORACLE_FACES": str(self.faces),
                 "VIZIER_DEFAULT_CARD_SNAPSHOT": str(self.snapshot.with_name("default-cards.jsonl.gz")),
                 **variables},
            capture_output=True, text=True, timeout=15,
        )

    def calls(self) -> list[list[str]]:
        return [json.loads(line) for line in (self.root / "calls.jsonl").read_text().splitlines()]

    def test_checks_all_sets_with_one_matched_input_refresh(self) -> None:
        result = self.run_refresh()
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertFalse(any("verify-oracle" in call for call in calls))
        refresh = [call for call in calls if call[0] == "cardpack"]
        self.assertEqual(len(refresh), 1)
        paths = refresh[0][refresh[0].index("-") + 1:]
        self.assertEqual([Path(path).parent.name for path in paths[::3]], list(self.codes))
        inventories = [call for call in calls if "source-inventory" in call]
        self.assertEqual([set_codes(call) for call in inventories], [list(self.codes)])
        syncs = [call for call in calls if "sync-audit" in call]
        self.assertEqual([set_codes(call) for call in syncs], [list(self.codes)])
        self.assertEqual(syncs[0][-1], "--check")

    def test_update_publishes_all_generated_outputs(self) -> None:
        for code in self.codes:
            self.checked_paths(code)[0].write_text("stale")
        result = self.run_refresh(check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        for code in self.codes:
            self.assertEqual(self.checked_paths(code)[0].read_text(), code + "\n")

    def test_later_set_output_is_still_compared(self) -> None:
        result = self.run_refresh(STALE_SET="ATQ")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(json.loads(self.checked_paths("ATQ")[1].read_text()), self.audit)
        self.assertFalse(any("sync-audit" in call for call in self.calls()))

    def test_pin_or_refresh_failure_prevents_publication(self) -> None:
        result = self.run_refresh(check=False, FAIL_REFRESH="1")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(any("sync-audit" in call for call in self.calls()))
        (self.root / "calls.jsonl").write_text("")
        self.snapshot.write_bytes(gzip.compress(b"wrong release"))
        result = self.run_refresh(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not match the raw source pinned", result.stderr)
        self.assertFalse(any(call[0] in ("cargo", "cardpack") or "sync-audit" in call for call in self.calls()))

    def test_both_release_assets_are_required_to_regenerate_or_check(self) -> None:
        for missing in (self.snapshot, self.faces):
            with self.subTest(missing=missing):
                original = missing.read_bytes()
                missing.unlink()
                for check in (True, False):
                    result = self.run_refresh(check=check)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn("restore oracle_grammar_faces oracle_grammar_source", result.stderr)
                missing.write_bytes(original)
        self.assertFalse((self.root / "calls.jsonl").exists())


class CardSetPlaytestShellTests(unittest.TestCase):
    """update-card-set-playtest.sh with fake source, Cargo and pack tools."""

    codes = ("2ED", "ARN", "ATQ")

    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        scripts = self.root / "scripts"
        scripts.mkdir()
        for name in ("update-card-set-playtest.sh", "card_set_playtest.py", "card_generation_cache.py",
                     "supported_cards.py"):
            shutil.copy2(card_set.ROOT / "scripts" / name, scripts / name)
        self.archive = self.root / "research/snapshots/oracle-faces.jsonl.gz"
        self.archive.parent.mkdir(parents=True)
        self.archive.write_bytes(b"pinned archive")
        refresh = self.root / "fixtures/cards/oracle-grammar-refresh.jsonl"
        refresh.parent.mkdir(parents=True)
        refresh.touch()
        (scripts / "manage-card-set.py").write_text(f"#!{sys.executable}\n" + """
import json, pathlib, sys, uuid
root = pathlib.Path(__file__).resolve().parent.parent
args = sys.argv[1:]
with (root / 'calls.jsonl').open('a') as output:
    output.write(json.dumps(['manage-card-set.py', *args]) + '\\n')
codes = [args[i + 1] for i, value in enumerate(args) if value == '--set-code']
sources = args[args.index('playtest') + 1:]
assert len(sources) == len(codes), (codes, sources)
for code, source in zip(codes, sources):
    row = {'oracle_id': str(uuid.uuid5(uuid.NAMESPACE_URL, code)), 'name': code}
    pathlib.Path(source).parent.mkdir(parents=True, exist_ok=True)
    pathlib.Path(source).write_text(json.dumps(row) + '\\n')
""")
        self.bin = self.root / "bin"
        self.bin.mkdir()
        tools = self.root / "tools"
        tools.mkdir()
        (self.bin / "cargo").write_text(f"#!{sys.executable}\n" + f"""
import json, pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
args = sys.argv[1:]
with (root / 'calls.jsonl').open('a') as output:
    output.write(json.dumps(['cargo', *args]) + '\\n')
assert args[0] == 'build' and '--message-format=json-render-diagnostics' in args, args
bins = [args[i + 1] for i, value in enumerate(args) if value == '--bin']
print(json.dumps({{'reason': 'build-script-executed'}}))
for name in bins:
    print(json.dumps({{'reason': 'compiler-artifact', 'target': {{'name': name}},
                      'executable': str(root / 'tools' / name)}}))
""")
        (tools / "cardpack").write_text(f"#!{sys.executable}\n" + """
import hashlib, json, pathlib, sys
command, *paths = sys.argv[1:]
if command == 'build-packs':
    assert paths[:2] == ['--oracle-grammar', '--published-faces'], paths
    assert pathlib.Path(paths[2]).read_bytes() == b'pinned archive'
    assert paths[3] == '--jobs' and int(paths[4]) > 0, paths
    triples = list(zip(*[iter(map(pathlib.Path, paths[5:]))] * 3, strict=True))
    root = pathlib.Path(__file__).resolve().parent.parent
    with (root / 'calls.jsonl').open('a') as output:
        output.write(json.dumps(['cardpack', 'build-packs', *[source.parent.name for source, _, _ in triples]]) + '\\n')
    for source, evidence, artifact in triples:
        rows = [json.loads(line) for line in source.read_text().splitlines()]
        lines = ['vizier-evidence-v0'] + [
            f"{row['oracle_id']}|-|-|import|{hashlib.sha256(row['name'].encode()).hexdigest()}"
            for row in rows
        ]
        evidence.write_text('\\n'.join(lines) + '\\n')
        artifact.write_bytes(b'pack\\n' + source.read_bytes() + evidence.read_bytes())
elif command == 'manifest':
    artifact, manifest = map(pathlib.Path, paths)
    digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
    manifest.write_text(json.dumps({'sha256': digest}) + '\\n')
else:
    sys.exit(f'unexpected cardpack command {command}')
""")
        (tools / "rules-text-report").write_text(f"#!{sys.executable}\n" + """
import os, pathlib, sys
assert sys.argv[1] == '--require-complete', sys.argv
incomplete = os.environ.get('INCOMPLETE_SET')
if incomplete and incomplete in pathlib.Path(sys.argv[3]).read_text():
    sys.exit('rules text incomplete')
print('complete')
""")
        for path in [self.bin / "cargo", *tools.iterdir(), *scripts.iterdir()]:
            path.chmod(0o755)

    def run_playtest(self, *arguments: str, **variables: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["bash", str(self.root / "scripts/update-card-set-playtest.sh"), *arguments],
            env={**os.environ, "PATH": str(self.bin) + os.pathsep + os.environ["PATH"],
                 "PYTHONPATH": str(card_set.ROOT / "scripts"), **variables},
            capture_output=True, text=True, timeout=30,
        )

    def calls(self) -> list[list[str]]:
        path = self.root / "calls.jsonl"
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text().splitlines()]

    def published(self) -> dict[str, bytes]:
        return {
            str(path.relative_to(self.root)): path.read_bytes()
            for path in sorted((self.root / "fixtures").rglob("*"))
            if path.is_file() and path.name != "oracle-grammar-refresh.jsonl"
        }

    def publish(self) -> None:
        result = self.run_playtest(*self.codes)
        self.assertEqual(result.returncode, 0, result.stderr)
        (self.root / "calls.jsonl").unlink()

    def test_publish_writes_every_set_from_one_source_call_and_build(self) -> None:
        result = self.run_playtest(*self.codes, VIZIER_PLAYTEST_JOBS="2")
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertEqual([set_codes(call) for call in calls if call[0] == "manage-card-set.py"],
                         [list(self.codes)])
        self.assertEqual(len([call for call in calls if call[0] == "cargo"]), 1)
        self.assertEqual([call for call in calls if call[:2] == ["cardpack", "build-packs"]],
                         [["cardpack", "build-packs", *self.codes]])
        published = self.published()
        self.assertIn("fixtures/cards/unlimited-playtest.jsonl", published)
        self.assertFalse(any(path.startswith("fixtures/cards/sets") for path in published))
        for stem in ("unlimited", "sets/ARN", "sets/ATQ"):
            for suffix in (".evidence", ".vzc", ".manifest.json"):
                self.assertIn(f"fixtures/cardpacks/{stem}-playtest{suffix}", published)
        self.assertIn(b"ATQ", published["fixtures/cardpacks/sets/ATQ-playtest.vzc"])

    def test_batched_check_passes_without_writing(self) -> None:
        self.publish()
        before = self.published()
        result = self.run_playtest("--check", *self.codes)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.published(), before)
        calls = self.calls()
        self.assertEqual([set_codes(call) for call in calls if call[0] == "manage-card-set.py"],
                         [list(self.codes)])
        self.assertEqual(len([call for call in calls if call[0] == "cargo"]), 1)

    def test_stale_pack_fails_and_names_only_its_set_and_file(self) -> None:
        self.publish()
        stale = self.root / "fixtures/cardpacks/sets/ATQ-playtest.vzc"
        stale.write_bytes(stale.read_bytes() + b"old\n")
        result = self.run_playtest("--check", *self.codes)
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"ATQ playtest pack: stale {stale.relative_to(self.root)}\n", result.stderr)
        self.assertNotIn("ARN", result.stderr)
        self.assertIn("1 of 3 sets failed", result.stderr)

    def test_stale_evidence_or_2ed_source_and_incomplete_rules_text_fail(self) -> None:
        self.publish()
        evidence = self.root / "fixtures/cardpacks/sets/ARN-playtest.evidence"
        evidence.write_text("vizier-evidence-v0\n")
        source = self.root / "fixtures/cards/unlimited-playtest.jsonl"
        source.write_text(source.read_text() + "\n")
        result = self.run_playtest("--check", *self.codes, INCOMPLETE_SET="ATQ")
        self.assertEqual(result.returncode, 1)
        self.assertIn("ARN playtest pack: generated evidence does not reproduce aggregate "
                      "evidence: fixtures/cardpacks/sets/ARN-playtest.evidence", result.stderr)
        self.assertIn("2ED playtest pack: stale fixtures/cards/unlimited-playtest.jsonl\n",
                      result.stderr)
        self.assertIn("ATQ playtest pack: rules-text-report --require-complete failed", result.stderr)
        self.assertIn("3 of 3 sets failed", result.stderr)

    def test_single_set_check_and_publish_keep_working(self) -> None:
        result = self.run_playtest("arn")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sorted(self.published()), [
            "fixtures/cardpacks/sets/ARN-playtest.evidence",
            "fixtures/cardpacks/sets/ARN-playtest.manifest.json",
            "fixtures/cardpacks/sets/ARN-playtest.vzc",
        ])
        result = self.run_playtest("--check", "ARN")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([set_codes(call) for call in self.calls() if call[0] == "manage-card-set.py"],
                         [["ARN"], ["ARN"]])
        result = self.run_playtest("--check", "ATQ")
        self.assertEqual(result.returncode, 1)
        self.assertIn("ATQ playtest pack", result.stderr)

    def enable_pack_cache(self) -> dict[str, str]:
        """Give the fake tools Cargo dep-info so their packs are cacheable."""
        source = self.root / "crates/vizier-content-magic-compiler/src/lib.rs"
        source.parent.mkdir(parents=True)
        source.write_text("// compiler\n")
        (source.parents[1] / "Cargo.toml").write_text("[package]\n")
        for name in ("cardpack", "rules-text-report"):
            tool = self.root / "tools" / name
            tool.with_suffix(".d").write_text(f"{tool}: {source}\n")
        (self.bin / "rustc").write_text(f"#!{sys.executable}\nprint('rustc fixture')\n")
        (self.bin / "rustc").chmod(0o755)
        return {"VIZIER_GENERATION_CACHE_DIR": str(self.root / "cache")}

    def test_unchanged_sources_reuse_packs_but_checks_still_compare(self) -> None:
        cache = self.enable_pack_cache()
        result = self.run_playtest(*self.codes, **cache)
        self.assertEqual(result.returncode, 0, result.stderr)
        published = self.published()
        broken = {**cache, "INCOMPLETE_SET": "ARN"}
        # Every pack comes from the cache: an incomplete-rules tool never runs.
        result = self.run_playtest("--check", *self.codes, **broken)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.published(), published)
        stale = self.root / "fixtures/cardpacks/sets/ATQ-playtest.vzc"
        stale.write_bytes(stale.read_bytes() + b"old\n")
        result = self.run_playtest("--check", *self.codes, **broken)
        self.assertEqual(result.returncode, 1)
        self.assertIn("ATQ playtest pack: stale", result.stderr)
        stale.write_bytes(published[str(stale.relative_to(self.root))])
        compiler = self.root / "crates/vizier-content-magic-compiler/src/lib.rs"
        compiler.write_text("// changed compiler\n")
        result = self.run_playtest("--check", *self.codes, **broken)
        self.assertEqual(result.returncode, 1)
        self.assertIn("ARN playtest pack: rules-text-report --require-complete failed", result.stderr)
        result = self.run_playtest("--check", *self.codes, **cache, VIZIER_GENERATION_CACHE="verify")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_invalid_selection_is_a_usage_error(self) -> None:
        for arguments, variables in (
            (("--check",), {}),
            (("--check", "ARN", "arn"), {}),
            (("--check", "ARNXYZ"), {}),
            (("--check", "ARN"), {"VIZIER_PLAYTEST_JOBS": "0"}),
        ):
            with self.subTest(arguments=arguments, variables=variables):
                result = self.run_playtest(*arguments, **variables)
                self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(self.calls(), [])

    def test_sync_cards_still_updates_one_set(self) -> None:
        (self.root / "scripts/card_evidence.py").write_text(
            "import json, pathlib, sys\n"
            "if __name__ == '__main__':\n"
            "    root = pathlib.Path(__file__).resolve().parent.parent\n"
            "    with (root / 'calls.jsonl').open('a') as output:\n"
            "        output.write(json.dumps(['card_evidence.py', *sys.argv[1:4]]"
            " + sys.argv[5:]) + '\\n')\n"
        )
        (self.bin / "cargo").write_text(f"#!{sys.executable}\n" + """
import json, pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
args = sys.argv[1:]
with (root / 'calls.jsonl').open('a') as output:
    output.write(json.dumps(['cargo', *args[args.index('--') + 1:][:1]]) + '\\n')
pathlib.Path(args[-1]).write_text('vizier-evidence-v0\\n')
""")
        result = self.run_playtest("--sync-cards", "arn", "a", "b")
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertEqual([call[0] for call in calls],
                         ["manage-card-set.py", "cargo", "card_evidence.py"])
        self.assertEqual(set_codes(calls[0]), ["ARN"])
        self.assertEqual(calls[1], ["cargo", "evidence"])
        self.assertEqual(
            calls[2], ["card_evidence.py", "--set-code", "ARN", "update-selected", "a", "b"]
        )


if __name__ == "__main__":
    unittest.main()
