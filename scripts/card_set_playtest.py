#!/usr/bin/env python3
"""Check or publish many sets' playtest packs in one pass.

One Python call writes every set's playtest source, sharing one read of the
corpus's support records. One cardpack process reads the pinned face archive
and builds every uncached pack. Manifest and rules-text checks run in a bounded pool.
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_evidence
import card_generation_cache as generation
import supported_cards


ROOT = SCRIPT_DIR.parent
NAMESPACE = "set-playtest"
SET_CODE = re.compile(r"^[A-Z0-9]{3,5}$")
JOBS_VARIABLE = "VIZIER_PLAYTEST_JOBS"
DEFAULT_JOBS = 8
TOOLS = ("cardpack", "rules-text-report")


@dataclass(frozen=True)
class SetPack:
    set_code: str
    source: Path
    evidence: Path
    artifact: Path
    manifest: Path

    @classmethod
    def checked(cls, set_code: str, root: Path = ROOT) -> "SetPack":
        if set_code == "2ED":
            return cls(
                set_code,
                root / "fixtures/cards/unlimited-playtest.jsonl",
                root / "fixtures/cardpacks/unlimited-playtest.evidence",
                root / "fixtures/cardpacks/unlimited-playtest.vzc",
                root / "fixtures/cardpacks/unlimited-playtest.manifest.json",
            )
        return cls(
            set_code,
            root / f"fixtures/cards/sets/{set_code}/playtest.jsonl",
            root / f"fixtures/cardpacks/sets/{set_code}-playtest.evidence",
            root / f"fixtures/cardpacks/sets/{set_code}-playtest.vzc",
            root / f"fixtures/cardpacks/sets/{set_code}-playtest.manifest.json",
        )


class SetFailure(Exception):
    pass


def set_codes(values: list[str]) -> list[str]:
    codes = []
    for value in values:
        code = value.upper()
        if SET_CODE.fullmatch(code) is None:
            raise ValueError(f"invalid set code: {value}")
        if code in codes:
            raise ValueError(f"duplicate set code: {code}")
        codes.append(code)
    return codes


def job_count(value: int | None) -> int:
    if value is None:
        text = os.environ.get(JOBS_VARIABLE, "")
        value = int(text) if text else DEFAULT_JOBS
    if value < 1:
        raise ValueError(f"{JOBS_VARIABLE} must be a positive job count")
    return value


def write_sources(root: Path, codes: list[str], sources: list[Path]) -> None:
    command = [sys.executable, str(root / "scripts/manage-card-set.py")]
    for code in codes:
        command += ["--set-code", code]
    subprocess.run([*command, "playtest", *map(str, sources)], check=True)


def build_tools(root: Path) -> dict[str, Path]:
    """Build the pack tools once, as `cargo run` would, and return their paths."""
    command = [
        "cargo", "build", "--locked", "--manifest-path", str(root / "Cargo.toml"),
        "--quiet", "--message-format=json-render-diagnostics",
        "--package", "vizier-content-magic-compiler", "--features", "oracle-grammar",
    ]
    for tool in TOOLS:
        command += ["--bin", tool]
    output = subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True).stdout
    tools = {}
    for line in output.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact" and message.get("executable"):
            tools[message["target"]["name"]] = Path(message["executable"])
    missing = [tool for tool in TOOLS if tool not in tools]
    if missing:
        raise ValueError(f"cargo built no executable for {', '.join(missing)}")
    return tools


def run_tool(tool: Path, *arguments: object) -> None:
    result = subprocess.run(
        [str(tool), *map(str, arguments)], capture_output=True, text=True
    )
    if result.returncode != 0:
        detail = result.stderr.strip() or result.stdout.strip()
        raise SetFailure(f"{tool.name} {arguments[0]} failed: {detail}")


@dataclass
class PackCache:
    """Generated packs by exact source bytes and tool fingerprint.

    An entry holds the evidence, pack and manifest a complete generation wrote
    after rules-text-report accepted the pack; a failing set stores nothing.
    """

    cache: generation.Cache | None
    fingerprint: str | None
    verify: bool = False

    def key(self, source: Path) -> dict:
        return {"namespace": NAMESPACE, "tool": self.fingerprint,
                "source_sha256": generation.file_sha256(source)}

    def get(self, source: Path) -> dict[str, bytes] | None:
        if self.cache is None or self.fingerprint is None:
            return None
        return self.cache.get(NAMESPACE, self.key(source))

    def put(self, source: Path, cached: dict[str, bytes] | None, fresh: SetPack) -> None:
        if self.cache is None or self.fingerprint is None:
            return
        outputs = {"evidence": fresh.evidence.read_bytes(), "artifact": fresh.artifact.read_bytes(),
                   "manifest": fresh.manifest.read_bytes()}
        generation.verified(cached, outputs, f"{fresh.set_code} playtest pack")
        self.cache.put(NAMESPACE, self.key(source), outputs)


def pack_cache(root: Path, tools: dict[str, Path]) -> PackCache:
    selected = generation.mode()
    if selected == "off":
        return PackCache(None, None)
    fingerprint = generation.tool_fingerprint(
        root, [tools[name] for name in TOOLS],
        ("playtest-pack", *TOOLS, generation.file_sha256(tools["published-faces"])), os.environ)
    return PackCache(generation.Cache(generation.default_root(root)), fingerprint,
                     verify=selected == "verify")


def finish_pack(tools: dict[str, Path], fresh: SetPack, checked: SetPack, root: Path,
                packs: PackCache, cached: dict[str, bytes] | None, *, check: bool) -> None:
    if cached is not None and not packs.verify:
        fresh.evidence.write_bytes(cached["evidence"])
        fresh.artifact.write_bytes(cached["artifact"])
        fresh.manifest.write_bytes(cached["manifest"])
    if check:
        try:
            card_evidence.check(fresh.evidence, checked.evidence)
        except (OSError, ValueError) as error:
            raise SetFailure(f"{error}: {checked.evidence.relative_to(root)}") from error
    if cached is None or packs.verify:
        run_tool(tools["cardpack"], "manifest", fresh.artifact, fresh.manifest)
        run_tool(tools["rules-text-report"], "--require-complete", fresh.artifact, fresh.source)
        packs.put(fresh.source, cached, fresh)
    pairs = [(fresh.evidence, checked.evidence), (fresh.artifact, checked.artifact),
             (fresh.manifest, checked.manifest)]
    if checked.set_code == "2ED":
        pairs.insert(0, (fresh.source, checked.source))
    stale = [(generated, path) for generated, path in pairs
             if not path.is_file() or generated.read_bytes() != path.read_bytes()]
    if check:
        if stale:
            raise SetFailure("stale " + ", ".join(str(path.relative_to(root)) for _, path in stale))
        return
    # Unchanged bytes keep their mtime for Cargo builds that embed these packs.
    for generated, path in stale:
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(generated, path)


def run(codes: list[str], *, check: bool, jobs: int, root: Path = ROOT) -> list[str]:
    """Return pack failures in set order."""
    archive = Path(os.environ.get("VIZIER_ORACLE_FACES") or root / "research/snapshots/oracle-faces.jsonl.gz")
    if not archive.is_file():
        raise ValueError(
            f"Pinned Oracle Grammar face archive is missing at {archive}. "
            "Run scripts/sync_research.py restore oracle_grammar_faces or set VIZIER_ORACLE_FACES."
        )
    with tempfile.TemporaryDirectory(prefix="vizier-set-playtest.") as directory:
        work = Path(directory)
        faces = work / "faces.jsonl.gz"
        shutil.copyfile(archive, faces)
        fresh = [SetPack(code, work / code / "playtest.jsonl", work / code / "fresh.evidence",
                         work / code / "playtest.vzc", work / code / "manifest.json") for code in codes]
        sources = [pack.source for pack in fresh]
        try:
            write_sources(root, codes, sources)
            supported_cards.refresh_set_printings(sources, root / "fixtures/cards/oracle-grammar-refresh.jsonl")
            tools = build_tools(root)
        except subprocess.CalledProcessError as error:
            raise ValueError("preparing the set playtest inputs failed") from error
        tools["published-faces"] = faces
        packs = pack_cache(root, tools)
        cached = [packs.get(source) for source in sources]
        build = [path for entry, cache in zip(fresh, cached, strict=True)
                 if cache is None or packs.verify
                 for path in (entry.source, entry.evidence, entry.artifact)]
        if build:
            try:
                run_tool(tools["cardpack"], "build-packs", "--oracle-grammar",
                         "--published-faces", faces, "--jobs", jobs, *build)
            except SetFailure as error:
                raise ValueError(str(error)) from error

        def one(entry: SetPack, cached_pack: dict[str, bytes] | None) -> str | None:
            checked = SetPack.checked(entry.set_code, root)
            try:
                finish_pack(tools, entry, checked, root, packs, cached_pack, check=check)
            except (SetFailure, OSError) as error:
                return f"{entry.set_code} playtest pack: {error}"
            return None

        with ThreadPoolExecutor(max_workers=jobs) as pool:
            return [result for result in pool.map(one, fresh, cached) if result is not None]


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument(
        "--jobs", type=int, help=f"sets built at once (default ${JOBS_VARIABLE} or {DEFAULT_JOBS})"
    )
    parser.add_argument("set_code", nargs="+")
    parsed = parser.parse_args(arguments)
    try:
        codes = set_codes(parsed.set_code)
        jobs = job_count(parsed.jobs)
    except ValueError as error:
        parser.error(str(error))
    try:
        failures = run(codes, check=parsed.check, jobs=jobs)
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1
    for failure in failures:
        print(failure, file=sys.stderr)
    if failures:
        action = "check" if parsed.check else "update"
        print(f"{len(failures)} of {len(codes)} sets failed the playtest pack {action}",
              file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
