"""Per-set compliance template instance manifests, derived from the cards' support records.

A card's support record lists its template instances (`instances`: case id, template and bindings, each an integer
or a typed value's spelling; design/compliance-templates.md). Preparation renders each set's instances as `compliance/instances/sets/<SET>.toml`
in the prepared corpus, as it renders the coverage ledgers, and the runner expands each from its template with the
card in the subject's place. The manifests are never committed: parallel packets each write their own cards'
records, and a shared per-set file would conflict at every merge.
"""

from __future__ import annotations

import json
from pathlib import Path

DIRECTORY = Path("compliance/instances/sets")


def entries(records: list[dict]) -> list[dict]:
    """The manifest entries of one set's own support records (not records inherited from other printings)."""
    found = []
    for record in records:
        for instance in record.get("instances", []):
            entry = {"id": instance["case_id"], "card": record["name"], "template": instance["template"]}
            if instance["bindings"]:
                entry["bindings"] = dict(instance["bindings"])
            found.append(entry)
    return sorted(found, key=lambda entry: entry["id"])


def render(set_code: str, values: list[dict]) -> str:
    """The manifest text: one `[[instance]]` table per entry, in case order."""
    lines = [
        f"# Template instances of set {set_code}: each runs its template with the card in the subject place",
        "# (design/compliance-templates.md). Derived from the support records by scripts/card_template_instances.py.",
    ]
    for entry in values:
        lines += ["", "[[instance]]", f"id = {json.dumps(entry['id'])}", f"card = {json.dumps(entry['card'])}",
                  f"template = {json.dumps(entry['template'])}"]
        if entry.get("bindings"):
            # A spelling is a TOML basic string; JSON's escapes are TOML's.
            pairs = ", ".join(f"{name} = {value if type(value) is int else json.dumps(value)}"
                              for name, value in entry["bindings"].items())
            lines.append(f"bindings = {{ {pairs} }}")
    return "\n".join(lines) + "\n"
