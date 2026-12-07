"""Cheap catalog-presence preflight for assigned official-card witnesses.

This is a necessary condition, not a behavioral proof. Foundation cases and
supporting fixture definitions remain unrestricted; semantic review still
checks that the assertions actually exercise the assigned card's behavior.
"""

from __future__ import annotations

import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "compliance/runner"))
from mtg_compliance.syntax import Document, parse_document


def catalog_instances(document: Document) -> set[str]:
    """Inspect parsed instantiation sites, never prose or local definitions."""
    names = set()
    for block in document.statements:
        section = tuple(token.value for token in block.head)
        if section not in {("state",), ("actions",)}:
            continue
        statements = list(block.children or ())
        while statements:
            statement = statements.pop()
            head = statement.head
            if section == ("state",):
                if head and head[0].value == "zone":
                    statements.extend(statement.children or ())
                    continue
                if len(head) >= 4 and head[0].value == "card" and head[2].value == "as":
                    reference = head[1]
                else:
                    continue
            else:
                if len(head) > 1 and head[1].value == ":":
                    head = head[2:]
                if len(head) >= 3 and head[1].value == "cast":
                    reference = head[2]
                else:
                    continue
            if reference.kind == "string":
                names.add(reference.value)
    return names


def listed_instance(root: Path, card: dict) -> bool:
    """Whether the card's own case runs as a template instance its support record lists, placing the card by
    name in the template's subject place (design/compliance-templates.md), so no case file holds it."""
    import card_support

    oracle_id, code = card.get("oracle_id"), (card.get("source") or {}).get("set")
    if not isinstance(oracle_id, str) or not isinstance(code, str) or not code:
        return False
    try:
        shard = card_support.shard_path(oracle_id, root / "fixtures/card-support" / code / "cards")
        record = json.loads(shard.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    return (isinstance(record, dict) and record.get("name") == card["name"]
            and any(isinstance(value, dict) and value.get("case_id") == card["case_id"]
                    for value in record.get("instances") or ()))


def check_assigned_cases(root: Path, job: dict) -> None:
    root = root.resolve()
    documents = {}
    for card in job["cards"]:
        path = root / card["case_path"]
        if path.is_symlink() or not path.resolve().is_relative_to(root):
            raise ValueError("assigned card evidence must be a regular in-repository case")
        if not path.exists() and listed_instance(root, card):
            continue
        if path not in documents:
            try:
                source = path.read_text(encoding="utf-8")
            except FileNotFoundError as error:
                raise ValueError(f"missing assigned card case {card['case_path']}") from error
            documents[path] = parse_document(source, "input", str(path))
        document = documents[path]
        if document.header["id"] != card["case_id"]:
            raise ValueError(f"{card['case_path']}: does not declare assigned case {card['case_id']}")
        if card["name"] not in catalog_instances(document):
            raise ValueError(
                f"{card['case_id']}: instantiate the catalog card {card['name']!r} "
                "in state or cast it by name; a local @ definition, comment, or tag "
                "does not prove the official card. Keep generic fixtures in foundation cases."
            )
