from pathlib import Path
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]


class PublicationOrderTests(unittest.TestCase):
    def test_publication_batches_sources_before_per_set_outputs(self) -> None:
        script = Path(__file__).resolve().parents[1] / "update-publication-artifacts.sh"
        # Source just the real function declarations. The fixture supplies
        # command recorders, not the repository's generators or Cargo.
        declarations = script.read_text().split("\nwhile [[ $# != 0 ]]; do", 1)[0]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "scripts"
            scripts.mkdir()
            for code in ("2ED", "ARN", "ATQ"):
                collection = root / "fixtures/card-support" / code / "collection.json"
                collection.parent.mkdir(parents=True)
                collection.write_text("{}")
            recorder = (
                f"#!{sys.executable}\n"
                "import json, pathlib, sys\n"
                "script = pathlib.Path(__file__)\n"
                "with (script.parent.parent / 'commands.jsonl').open('a') as output:\n"
                "    output.write(json.dumps([script.name, *sys.argv[1:]]) + '\\n')\n"
            )
            for name in (
                "update-card-set.sh", "prepare-compliance-corpus.py", "supported_cards.py",
                "update-card-set-playtest.sh", "update-supported-playtest.sh",
            ):
                path = scripts / name
                path.write_text(recorder)
                path.chmod(0o755)
            fixture = scripts / "publication-fixture.sh"
            fixture.write_text(declarations + "\nupdate_card_sets\n")
            subprocess.run(("bash", str(fixture)), check=True, timeout=60)
            commands = [json.loads(line) for line in (root / "commands.jsonl").read_text().splitlines()]
            # The supported membership is written before the set packs, whose sources select by it.
            self.assertEqual(commands, [
                ["update-card-set.sh", "ARN", "ATQ"],
                ["prepare-compliance-corpus.py"],
                ["update-supported-playtest.sh"],
                ["update-card-set-playtest.sh", "ARN", "ATQ"],
            ])

    def publication(self, arguments=()):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "scripts"
            scripts.mkdir()
            shutil.copyfile(SCRIPTS / "update-publication-artifacts.sh", scripts / "publish.sh")
            for name in (
                "update-vertical-slice.sh", "update-unlimited-increment.sh",
                "update-card-set.sh", "update-card-set-playtest.sh",
                "update-supported-playtest.sh", "prepare-compliance-corpus.py",
            ):
                self.stub(scripts / name)
            tools = root / "tools"
            tools.mkdir()
            for name in ("python3", "cargo", "git"):
                self.stub(tools / name)
            for code in ("2ED", "ARN", "ATQ"):
                collection = root / "fixtures" / "card-support" / code / "collection.json"
                collection.parent.mkdir(parents=True)
                collection.write_text("{}\n", encoding="utf-8")
            log = root / "commands"
            environment = dict(os.environ, PATH=f"{tools}{os.pathsep}{os.environ['PATH']}", PUBLICATION_TEST_LOG=str(log))
            subprocess.run(["bash", str(scripts / "publish.sh"), *arguments], env=environment,
                           check=True, capture_output=True, timeout=10)
            commands = [line.replace(str(root), '<repo>') for line in log.read_text(encoding="utf-8").splitlines()]
            return commands

    def test_full_publication_writes_the_aggregate_before_set_packs_and_then_the_transcripts(self) -> None:
        commands = self.publication()
        unlimited = self.index(commands, "update-unlimited-increment.sh")
        aggregate = self.index(commands, "update-supported-playtest.sh")
        sets = self.index(commands, "update-card-set-playtest.sh ARN ATQ")
        protocol = self.index(commands, "sync-protocol-transcript.py")
        client = self.index(commands, "generate_client_transcript")
        self.assertLess(unlimited, aggregate)
        self.assertLess(aggregate, sets)
        self.assertLess(sets, protocol)
        self.assertLess(protocol, client)

    def test_removed_product_modes_are_usage_errors(self) -> None:
        # Product preparation left with the hosted service; an old caller fails rather than skipping work.
        with tempfile.TemporaryDirectory() as directory:
            environment = dict(
                os.environ,
                VIZIER_ORACLE_GRAMMAR_SOURCE=str(Path(directory) / "missing-source"),
                VIZIER_ORACLE_FACES=str(Path(directory) / "missing-faces"),
            )
            for script, arguments in (("update-publication-artifacts.sh", ["--native"]),
                                      ("update-unlimited-increment.sh", ["--defer-deck-support"])):
                with self.subTest(script=script):
                    result = subprocess.run(["bash", str(SCRIPTS / script), *arguments], env=environment,
                                            capture_output=True, text=True, timeout=10)
                    self.assertEqual(result.returncode, 2)
                    self.assertIn("usage:", result.stderr)

    @staticmethod
    def stub(path: Path) -> None:
        path.write_text('#!/bin/bash\nprintf "%s %s\\n" "$0" "$*" >> "$PUBLICATION_TEST_LOG"\n', encoding="utf-8")
        path.chmod(0o755)

    @staticmethod
    def index(commands: list[str], text: str) -> int:
        matches = [index for index, command in enumerate(commands) if text in command]
        if len(matches) != 1:
            raise AssertionError(f"expected one command containing {text}: {commands}")
        return matches[0]


if __name__ == "__main__":
    unittest.main()
