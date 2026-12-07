"""Keep trusted gate evidence outside reusable build targets."""

from __future__ import annotations

import json
from pathlib import Path
import tempfile

import card_agent_store as store


def gate_command(output: Path, *, fast: bool = False, scope: str = 'full', base: str | None = None,
                 reuse: dict | None = None) -> tuple[str, ...]:
    """`reuse` names gate stages a narrow pass stands in for, `{'stages': {name: commit}, 'evidence': record}`;
    the gate verifies each against the record (`verify.reused_stages`)."""
    if scope not in ('full', 'card') or (scope == 'card' and (fast or not base)):
        raise ValueError('card gate requires an exact target base and cannot use --fast')
    if reuse and not (isinstance(reuse.get('stages'), dict) and reuse['stages'] and reuse.get('evidence')):
        raise ValueError('gate reuse names stages with their narrow commits and the narrow reuse record')
    root = output / "gate-reports"
    root.mkdir(parents=True, exist_ok=True)
    attempt = Path(tempfile.mkdtemp(prefix="gate-", dir=root)).resolve()
    reused = tuple(argument for name, commit in sorted((reuse or {}).get('stages', {}).items())
                   for argument in ('--reuse-stage', f'{name}={commit}'))
    return ("scripts/verify.sh", *(("--fast",) if fast else ()),
            *(('--scope', 'card', '--base', base) if scope == 'card' else ()),
            *reused, *(('--reuse-evidence', str(reuse['evidence'])) if reused else ()),
            "--report", str(attempt / "report.json"))


def describe(path: Path, *, required: bool = True) -> dict | None:
    if not path.exists():
        if required:
            raise ValueError(f"missing retained evidence: {path}")
        return None
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"retained evidence must be a regular file: {path}")
    return {
        "path": str(path.resolve()),
        "sha256": store.sha256(path),
        "media_type": {
            ".json": "application/json", ".bundle": "application/x-git-bundle",
        }.get(path.suffix, "text/plain"),
    }


def gate_report(command: tuple[str, ...], *, required: bool) -> dict | None:
    if command[0] != "scripts/verify.sh":
        return None
    if "--report" not in command:
        raise ValueError("card gate requires a retained --report path")
    path = Path(command[command.index("--report") + 1])
    artifact = describe(path, required=required)
    if required:
        value = json.loads(path.read_text(encoding="utf-8"))
        lane = "fast-correctness" if "--fast" in command else "production-integration"
        if '--scope' in command and command[command.index('--scope') + 1] == 'card':
            lane = 'card-integration'
        if (
            not isinstance(value, dict)
            or value.get("schema_version") != 1
            or value.get("verification_lane") != lane
            or value.get("failures") != []
        ):
            raise ValueError(f"successful card gate did not retain a passing {lane} report: {path}")
    return artifact


def register(connection, artifacts: list[dict]) -> list[str]:
    digests = []
    for artifact in artifacts:
        path = Path(artifact["path"])
        if describe(path) != artifact:
            raise ValueError(f"retained evidence changed before registration: {path}")
        digests.append(store.register_artifact(connection, path, artifact["media_type"]))
    return digests
