"""Convert hand-written set cases of wholly templated cards to generated class cases
(design/migration-lane.md, `template` packets, stage 2).

Since template step 2 (design/compliance-templates.md) a converted card's template cases run as instances its
support record lists, and only the cases no template runs yet are written as files. `outputs` is that exact
conversion for one printing, which a `template` migration packet carries and its executor and check reproduce
(card_agent_migration_conversion).

A verified card whose whole text a class template covers can be proved by the generator's cases instead of the
cases written for it by hand. `plan` lists, per set, every such card with the cases its support record cites, the
cases the generator would write, and the rules each side covers. A card converts only when the generated cases
cover every rule its hand cases covered, no other card's record cites those hand cases and no Rust source embeds
them. `apply` writes the
generated cases through the generator's own admission (`card_class_cases.write`), removes the hand cases it
replaced, and returns the promotions `scripts/check-card-increment.sh --promote` proves and records.
"""

from __future__ import annotations

from collections import defaultdict
import json
from pathlib import Path
import re

import card_class_cases as classes

COVERS = re.compile(r"covers\s*=\s*\[([^\]]*)\]")
EMBED = re.compile(r'include_(?:str|bytes)!\(\s*"([^"]+)"\s*\)')
# A string literal naming a set case by path: `sets/XLN/ixalli-s-diviner`, alone or after `compliance/cases/`.
NAMED = re.compile(r'"((?:[^"\n]*/)?compliance/cases/)?sets/([A-Z0-9]+)/([a-z0-9][a-z0-9-]*)(?:\.mtg|\.check)?"')


def covers(text: str) -> set[str]:
    found = COVERS.search(text)
    return set(re.findall(r'"([^"]+)"', found.group(1))) if found else set()


def case_path(root: Path, case_id: str) -> Path:
    """`set.<SET>.<stem>` -> compliance/cases/sets/<SET>/<stem>.mtg."""
    _, set_code, stem = case_id.split(".", 2)
    return root / "compliance/cases/sets" / set_code / f"{stem}.mtg"


def records(root: Path, set_code: str) -> list[dict]:
    return [json.loads(path.read_text(encoding="utf-8"))
            for path in sorted((root / "fixtures/card-support" / set_code / "cards").glob("*/*.json"))]


def candidates(root: Path, set_code: str) -> dict[str, dict]:
    rows = {}
    path = root / "fixtures/cards/sets" / set_code / "candidates.jsonl"
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip():
                row = json.loads(line)
                rows[row["oracle_id"]] = row
    return rows


def citations(root: Path) -> dict[str, set[tuple[str, str]]]:
    """case id -> every (set, Oracle ID) whose support record cites it, across all sets: a reprint's record
    may cite another set's case."""
    found = defaultdict(set)
    for directory in sorted((root / "fixtures/card-support").iterdir()):
        if directory.is_dir():
            for record in records(root, directory.name):
                for case_id in record.get("set_cases") or []:
                    found[case_id].add((directory.name, record["oracle_id"]))
    return found


def embedded(root: Path) -> set[str]:
    """Set case ids whose .mtg or .check file a Rust source embeds with include_str! or include_bytes!, or names by
    path in a string literal it reads at run time.

    Deleting one breaks the build: on 2026-10-24 template packet 86add2ac7430 deleted
    compliance/cases/sets/GRN/vernadi-shieldmate.mtg, which crates/vizier-compliance/src/hybrid_keyword_packet_tests.rs
    embeds, and every batch carrying it failed clippy and fell back to the model. Deleting a named one fails a test:
    on 2026-10-29 template packet ecdc1bf1351b deleted compliance/cases/sets/XLN/ixalli-s-diviner.mtg, which
    player_view_compliance_tests.rs reads as "sets/XLN/ixalli-s-diviner", and cases-only batch 69528dc58c failed
    narrow's workspace tests and sent all three of its template conversions to the model lane."""
    sets_root = (root / "compliance/cases/sets").resolve()
    found = set()
    for source in sorted((root / "crates").rglob("*.rs")):
        text = source.read_text(encoding="utf-8", errors="replace")
        found |= {f"set.{code}.{stem}" for _, code, stem in NAMED.findall(text)}
        if "include_" not in text:
            continue
        for target in EMBED.findall(text):
            path = (source.parent / target).resolve()
            if path.parent.parent == sets_root and path.suffix in {".mtg", ".check"}:
                found.add(f"set.{path.parent.name}.{path.stem}")
    return found


def outputs(root: Path, set_code: str, card: dict, hand: list[str], index: dict | None = None) -> dict:
    """The exact conversion of one printing: the case files still written, the instances its record lists, the
    hand case files it deletes, its promotion, and whether every template case runs as an instance."""
    import hashlib

    index = classes.foundation_cases(root) if index is None else index
    generated = classes.cases(root, set_code, card, index) or {}
    instances = classes.instances(root, set_code, card, generated, index)
    directory = f"compliance/cases/sets/{set_code}"
    files = {}
    for case_id, (stem, mtg, check) in sorted(generated.items()):
        if case_id not in instances:
            files[f"{directory}/{stem}.mtg"] = hashlib.sha256(mtg.encode("utf-8")).hexdigest()
            files[f"{directory}/{stem}.check"] = hashlib.sha256(check.encode("utf-8")).hexdigest()
    deleted = []
    for case_id in hand:
        path = case_path(root, case_id).relative_to(root).as_posix()
        for relative in (path, path[:-4] + ".check"):
            if relative not in files:
                deleted.append(relative)
    found = classes.coverage(card, root / "policy/proven-features.json")
    own = f"set.{set_code}.{classes.slugify(card['name'])}"
    return {"case_ids": sorted(generated), "foundation_cases": sorted(classes.proof_ids(found)),
            "files": files, "instances": {case_id: {"template": value["template"],
                                                    "bindings": dict(sorted(value["bindings"].items()))}
                                          for case_id, value in sorted(instances.items())},
            "deleted": sorted(deleted),
            "instance_only": bool(instances) and set(generated) - set(instances) <= {own}}


def plan_set(root: Path, set_code: str, cited: dict[str, set[tuple[str, str]]],
             embeds: set[str] | None = None) -> list[dict]:
    """Each verified, wholly templated card of the set that keeps hand-written cases, with its decision.
    A hand case another record cites, or one filed under another set, is shared and keeps its card as is; so does
    one a Rust source embeds."""
    embeds = embedded(root) if embeds is None else embeds
    cards = candidates(root, set_code)
    support = records(root, set_code)
    planned = []
    for record in support:
        card = cards.get(record["oracle_id"])
        if record.get("verification_status") != "verified" or card is None:
            continue
        hand = []
        for case_id in record.get("set_cases") or []:
            path = case_path(root, case_id)
            if path.exists() and classes.GENERATED_TAG not in path.read_text(encoding="utf-8"):
                hand.append(case_id)
        if not hand or classes.coverage(card, root / "policy/proven-features.json") is None:
            continue
        generated = classes.cases(root, set_code, card) or {}
        hand_rules = set().union(*(covers(case_path(root, case_id).read_text(encoding="utf-8")) for case_id in hand))
        generated_rules = set().union(*(covers(mtg) for _, mtg, _ in generated.values()))
        own = (set_code, record["oracle_id"])
        shared = sorted(case_id for case_id in hand
                        if cited[case_id] - {own} or not case_id.startswith(f"set.{set_code}."))
        missing = sorted(hand_rules - generated_rules)
        pinned = sorted(case_id for case_id in hand if case_id in embeds)
        planned.append({
            "set": set_code, "oracle_id": record["oracle_id"], "name": record["name"],
            "hand_cases": sorted(hand), "generated_cases": sorted(generated),
            "hand_rules": sorted(hand_rules), "generated_rules": sorted(generated_rules),
            "missing_rules": missing, "shared_cases": shared, "embedded_cases": pinned,
            "decision": "keep: embedded case" if pinned else
                        "convert" if not missing and not shared else
                        "keep: shared case" if shared else "keep: generated cases miss rules"})
    return planned


def reprints(cards: list[dict], cited: dict[str, set[tuple[str, str]]]) -> None:
    """Convert a card's reprints together: a hand case its sets' records share converts when every record citing
    it is one of this card's planned sets and none of them loses a rule."""
    groups = defaultdict(list)
    for card in cards:
        groups[card["oracle_id"]].append(card)
    for group in groups.values():
        planned = {(card["set"], card["oracle_id"]) for card in group}
        shared = {case_id for card in group for case_id in card["shared_cases"]}
        if (shared and all(cited[case_id] <= planned for case_id in shared)
                and not any(card["missing_rules"] or card["embedded_cases"] for card in group)):
            for card in group:
                card["decision"] = "convert"


def plan(root: Path, set_codes: list[str]) -> dict:
    cited = citations(root)
    embeds = embedded(root)
    cards = [card for set_code in set_codes for card in plan_set(root, set_code, cited, embeds)]
    reprints(cards, cited)
    index = classes.foundation_cases(root)
    rows = {}
    for card in cards:
        if card["decision"] == "convert":
            row = rows.setdefault(card["set"], candidates(root, card["set"]))[card["oracle_id"]]
            try:
                card["outputs"] = outputs(root, card["set"], row, card["hand_cases"], index)
            except ValueError as error:   # a template the binder cannot bind for this card
                card["decision"], card["refused"] = "keep: binder refused", str(error)[:300]
    decisions = defaultdict(int)
    for card in cards:
        decisions[card["decision"]] += 1
    return {"schema": 1, "sets": set_codes, "decisions": dict(sorted(decisions.items())), "cards": cards}


def apply(root: Path, planned: dict) -> tuple[dict[str, list[str]], list[str]]:
    """Write the generated cases of every `convert` card and remove its hand cases.

    Like `card_class_cases.py write`, it admits every card against the committed source before writing any file,
    then writes set by set. Returns ({set: promotions}, names admission refused, which keep their hand cases)."""
    import release_binding
    by_set = defaultdict(list)
    for card in planned["cards"]:
        if card["decision"] == "convert":
            by_set[card["set"]].append(card)
    rows = {set_code: candidates(root, set_code) for set_code in by_set}
    source = release_binding.source(root)
    unique = {card["oracle_id"]: rows[set_code][card["oracle_id"]] for set_code, cards in by_set.items()
              for card in cards}
    typed = classes.admission(root, list(unique.values()))
    if release_binding.source(root) != source:
        raise ValueError("conversion source changed while admitting cards")
    refused = sorted({card["name"] for cards in by_set.values() for card in cards if not typed[card["oracle_id"]]})
    by_set = {set_code: [card for card in cards if typed[card["oracle_id"]]] for set_code, cards in by_set.items()}
    promotions = {set_code: classes._write_admitted(root, set_code, [rows[set_code][card["oracle_id"]] for card in cards])  # noqa: SLF001
                  for set_code, cards in sorted(by_set.items()) if cards}
    written = {case_id for cards in by_set.values() for card in cards for case_id in card["generated_cases"]}
    for case_id in sorted({case_id for cards in by_set.values() for card in cards for case_id in card["hand_cases"]}):
        if case_id in written:
            continue  # the generator wrote this case's file in its place
        path = case_path(root, case_id)
        path.unlink(missing_ok=True)
        path.with_suffix(".check").unlink(missing_ok=True)
    return promotions, refused
