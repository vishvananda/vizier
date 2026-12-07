from __future__ import annotations

from pathlib import Path
import json
import subprocess
import tempfile
import unittest

from scripts import card_evidence


WORKERS = 4
CARDS_PER_WORKER = 25


class CardWorkerMergeTests(unittest.TestCase):
    def test_four_workers_merge_one_hundred_cards_before_one_publication(self) -> None:
        self.run_worker_merge(current=False)

    def test_current_proofs_survive_four_worker_merges_in_either_order(self) -> None:
        self.run_worker_merge(current=True)

    def run_worker_merge(self, *, current: bool) -> None:
        self.current = current
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.git(root, "init", "-q")
            self.git(root, "config", "user.name", "Vizier Test")
            self.git(root, "config", "user.email", "vizier@example.invalid")
            (root / "README").write_text("fixture\n", encoding="utf-8")
            evidence = root / self.evidence_path()
            evidence.parent.mkdir(parents=True, exist_ok=True)
            evidence.write_bytes(card_evidence.assemble_bytes(self.current_records([]))
                                 if current else (card_evidence.HEADER + "\n").encode())
            for index in range(WORKERS * CARDS_PER_WORKER):
                self.write_source_file(root, index)
            self.git(root, "add", ".")
            self.commit(root, "base")
            base = self.git(root, "rev-parse", "HEAD", capture=True)

            workers = []
            for worker in range(WORKERS):
                branch = f"worker-{worker + 1}"
                workers.append(branch)
                self.git(root, "switch", "-q", "-c", branch, base)
                for offset in range(CARDS_PER_WORKER):
                    index = worker * CARDS_PER_WORKER + offset
                    self.write_worker_files(root, index)
                self.git(root, "add", ".")
                self.commit(root, f"add worker {worker + 1} cards")
                changed = self.git(
                    root, "diff", "--name-only", base, branch, capture=True
                ).splitlines()
                self.assertEqual(len(changed), CARDS_PER_WORKER * 3 + 1)
                self.assertFalse(any(self.is_shared_publication(path) for path in changed))

            forward_tree = self.merge_workers(root, base, "integration-forward", workers)
            reverse_tree = self.merge_workers(
                root, base, "integration-reverse", reversed(workers)
            )
            self.assertEqual(forward_tree, reverse_tree)

            source = self.publish_once(root)
            self.assertEqual(len(source.splitlines()), WORKERS * CARDS_PER_WORKER)
            self.git(root, "add", "fixtures/cardpacks/capacity-onboarding.jsonl")
            self.commit(root, "publish cardpack once")
            publications = self.git(
                root,
                "log",
                "--format=%H",
                "--",
                "fixtures/cardpacks/capacity-onboarding.jsonl",
                capture=True,
            ).splitlines()
            self.assertEqual(len(publications), 1)

            for index in range(WORKERS * CARDS_PER_WORKER):
                oracle_id = self.oracle_id(index)
                self.assertTrue((root / self.source_path(oracle_id)).is_file())
                self.assertTrue((root / self.support_path(oracle_id)).is_file())
            evidence_records = card_evidence.parse_aggregate(root / self.evidence_path())
            self.assertEqual(set(evidence_records), {
                self.oracle_id(index) for index in range(WORKERS * CARDS_PER_WORKER)
            })

    def merge_workers(
        self, root: Path, base: str, branch: str, workers: object
    ) -> str:
        self.git(root, "switch", "-q", "-c", branch, base)
        for worker in workers:
            commit = self.git(root, "rev-parse", str(worker), capture=True)
            current = card_evidence.parse_aggregate(root / self.evidence_path())
            parent = self.evidence_at(root, commit + "^")
            incoming = self.evidence_at(root, commit)
            result = subprocess.run(
                ("git", "cherry-pick", "--no-commit", commit), cwd=root,
                text=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            )
            if result.returncode:
                conflicts = self.git(
                    root, "diff", "--name-only", "--diff-filter=U", capture=True
                ).splitlines()
                self.assertEqual(conflicts, [str(self.evidence_path())], result.stderr)
            number = int(str(worker).rsplit("-", 1)[1]) - 1
            selected = [
                self.oracle_id(number * CARDS_PER_WORKER + offset)
                for offset in range(CARDS_PER_WORKER)
            ]
            combined = card_evidence.merge_selected(current, parent, incoming, selected)
            (root / self.evidence_path()).write_bytes(card_evidence.assemble_bytes(combined))
            self.git(root, "add", str(self.evidence_path()))
            self.git(root, "commit", "-q", "-C", commit)
        unresolved = self.git(
            root, "diff", "--name-only", "--diff-filter=U", capture=True
        )
        self.assertEqual(unresolved, "")
        return self.git(root, "write-tree", capture=True)

    def publish_once(self, root: Path) -> str:
        records = []
        for path in sorted((root / "fixtures/card-sources/CAP/cards").glob("*/*.json")):
            records.append(json.loads(path.read_text(encoding="utf-8")))
        records.sort(key=lambda record: record["oracle_id"])
        source = "".join(
            json.dumps(record, separators=(",", ":"), sort_keys=True) + "\n"
            for record in records
        )
        output = root / "fixtures/cardpacks/capacity-onboarding.jsonl"
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(source, encoding="utf-8")
        return source

    def write_worker_files(self, root: Path, index: int) -> None:
        oracle_id = self.oracle_id(index)
        name = f"Capacity Bear {index:03}"
        values = {
            self.support_path(oracle_id): json.dumps(
                {"name": name, "oracle_id": oracle_id, "verified": True},
                indent=2,
                sort_keys=True,
            )
            + "\n",
            Path("compliance/cases/sets/CAP") / f"{oracle_id}.mtg": f"card {name}\n",
            Path("compliance/cases/sets/CAP") / f"{oracle_id}.check": "legal;\n",
        }
        for path, value in values.items():
            output = root / path
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_text(value, encoding="utf-8")
        evidence = root / self.evidence_path()
        records = card_evidence.parse_aggregate(evidence)
        records[oracle_id] = (self.current_records([oracle_id])[oracle_id] if self.current
                              else [f"{oracle_id}|-|-|import|{'0' * 64}"])
        evidence.write_bytes(card_evidence.assemble_bytes(records))

    def write_source_file(self, root: Path, index: int) -> None:
        oracle_id = self.oracle_id(index)
        output = root / self.source_path(oracle_id)
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps({
            "layout": "normal",
            "name": f"Capacity Bear {index:03}",
            "oracle_id": oracle_id,
            "oracle_text": "",
            "power": "2",
            "toughness": "2",
            "type_line": "Creature — Bear",
        }, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    @staticmethod
    def current_records(identities):
        return card_evidence.parse_text(json.dumps({
            "version": 1, "game": "magic", "base_ruleset_hash": "0" * 64,
            "cards": [{"oracle_id": identity, "structured_import_hash": "1" * 64,
                       "catalog_hash": "2" * 64, "semantic_catalog_hash": "3" * 64,
                       "ruleset_hash": "4" * 64} for identity in identities],
            "syntax": {"registrations": [], "uses": []},
        }), "worker fixture")

    @staticmethod
    def oracle_id(index: int) -> str:
        return f"ca000000-0000-4000-8000-{index:012x}"

    @staticmethod
    def source_path(oracle_id: str) -> Path:
        return (
            Path("fixtures/card-sources/CAP/cards")
            / oracle_id[:2]
            / f"{oracle_id}.json"
        )

    @staticmethod
    def support_path(oracle_id: str) -> Path:
        return (
            Path("fixtures/card-support/CAP/cards")
            / oracle_id[:2]
            / f"{oracle_id}.json"
        )

    @staticmethod
    def evidence_path() -> Path:
        return Path("fixtures/cardpacks/sets/CAP-playtest.evidence")

    @classmethod
    def evidence_at(cls, root: Path, commit: str) -> dict[str, list[str]]:
        contents = cls.git(root, "show", f"{commit}:{cls.evidence_path()}", capture=True)
        return card_evidence.parse_text(contents, commit)

    @staticmethod
    def is_shared_publication(path: str) -> bool:
        return path.endswith((".vzc", ".manifest.json", "version.json"))

    @staticmethod
    def git(root: Path, *arguments: str, capture: bool = False) -> str:
        result = subprocess.run(
            ("git", *arguments),
            cwd=root,
            check=True,
            text=True,
            stdout=subprocess.PIPE if capture else subprocess.DEVNULL,
            stderr=subprocess.PIPE,
        )
        return result.stdout.strip() if capture else ""

    @classmethod
    def commit(cls, root: Path, message: str) -> None:
        cls.git(
            root,
            "-c",
            "user.name=Vizier Test",
            "-c",
            "user.email=vizier@example.invalid",
            "commit",
            "-q",
            "-m",
            message,
        )


if __name__ == "__main__":
    unittest.main()
