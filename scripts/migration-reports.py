#!/usr/bin/env python3
"""Write the migration lane's candidate reports, or check the recorded backlog (design/migration-lane.md).

  scripts/migration-reports.py report --output DIR [--no-compile] [--write-backlog]
  scripts/migration-reports.py check

`report` writes text-forms.json, definitions.json, template-units.json and backlog.json to DIR; with
`--write-backlog` it also replaces policy/migration-backlog.json. The default report requires an Oracle Grammar
base with zero legacy clause receipts. `--no-compile` allows inspecting receipts in an earlier base.
`check` recomputes the recorded backlog counts and fails when one grew.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import card_agent_migration_reports as reports  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


def run(root: Path, *, require_oracle_base: bool) -> dict:
    import card_class_cases
    uses = reports.clause_uses(root)
    if require_oracle_base and uses:
        raise ValueError(f"Oracle Grammar base contains {len(uses)} legacy clause receipts")
    forms = reports.text_forms(uses, [] if require_oracle_base else None)
    return {"text-forms": forms,
            "definitions": reports.definitions(root),
            "template-units": reports.template_units(root, lambda card: card_class_cases.coverage(card) is not None,
                                                     registered_shape)}


def registered_shape(unit: str, card: dict) -> str | None:
    """The shape with a registered template whose pattern reads `unit` printed on `card`, whatever kinds the
    shape serves."""
    import card_agent_proven_features as proven_features
    import card_class_cases as classes   # puts the compliance runner the shape modules read on the path
    shapes = classes.shapes
    templated = proven_features.shape_templates()
    text = shapes.normalized({**card, "oracle_text": unit})
    return next((shape.name for shape in shapes.SHAPES.values()
                 if shape.name in templated and shape.pattern.fullmatch(text)), None)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    report = commands.add_parser("report")
    report.add_argument("--output", type=Path, required=True)
    report.add_argument("--no-compile", action="store_true")
    report.add_argument("--write-backlog", action="store_true")
    commands.add_parser("check")
    arguments = parser.parse_args()
    if arguments.command == "check":
        grown = reports.growth(ROOT)
        for line in grown:
            print(f"migration backlog grew: {line} (record it in {reports.BACKLOG} with the change)", file=sys.stderr)
        return 1 if grown else 0
    output = arguments.output
    output.mkdir(parents=True, exist_ok=True)
    found = run(ROOT, require_oracle_base=not arguments.no_compile)
    # The migration planner admits from template-units.json, text-forms.json and definitions.json, each naming
    # its commit.
    base = subprocess.check_output(("git", "-C", str(ROOT), "rev-parse", "HEAD"), text=True).strip()
    found["template-units"]["base"] = found["text-forms"]["base"] = found["definitions"]["base"] = base
    for name, value in found.items():
        (output / f"{name}.json").write_text(json.dumps(value, indent=1, sort_keys=True) + "\n")
    summary = reports.backlog(found["text-forms"], found["definitions"], found["template-units"])
    (output / "backlog.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    if arguments.write_backlog:
        reports.write_backlog(ROOT, summary)
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
