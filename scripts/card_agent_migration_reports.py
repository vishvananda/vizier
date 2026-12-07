"""Read-only candidate reports for the migration lane (design/migration-lane.md, "Candidate reports").

Three reports over a checkout, each a backlog the lane's planner may later admit from:

- `text_forms`: any retained primary clause receipts from the retired Magic parser and their source locations.
- `definitions`: `EffectSpec` and `ActionKind` variants by the supported cards that use them, single-consumer
  variants grouped into name families, and each family's consolidation group (`consolidation_groups`): the
  single-consumer variants it would fold into the family's generic owner, their consumers as exemplars, the files
  the fold changes, whether it is representation-only or changes an encoding, and its rank (the shared porting
  order first, then the files card packets touch most). The `definition` planner admits from the groups.
- `template_units`: every card split into units, each unit tested alone by the class matcher, and the untemplated
  units ranked by the cards they would complete.

`backlog` reduces the reports to the counts `policy/migration-backlog.json` records; `regressions` names any count
that grew against that file. Nothing here writes to the repository except `write_backlog`.
"""

from __future__ import annotations

from collections import Counter, defaultdict
import gzip
import json
from pathlib import Path
import re
import subprocess

SCHEMA = 1
EVIDENCE = "fixtures/cardpacks/supported-playtest.evidence"
SOURCE = "fixtures/cards/supported-playtest.jsonl"
CENSUS = "policy/card-scale-middle-tier-census.json"
EFFECT_SPEC = "crates/vizier-content-magic-compiler/src/ability_spec.rs"
ORACLE = "research/snapshots/oracle-cards.jsonl.gz"
BACKLOG = "policy/migration-backlog.json"
BOUNDARIES = "policy/serialized-boundaries.json"
PORTING = "policy/shared-effect-porting.json"
ACTION_KIND = "crates/vizier-rules/src/model.rs"
# The shared porting order, the registry's families in `PORTING` in priority order: they name their variants; a
# group outside them is placed by the words of its variants, and everything else comes after.
PORTING_ORDER = ("continuous-stat-modification", "counters", "prevention-shields", "keyword-grants", "zone-moves",
                 "life")
PORTING_WORDS = (("continuous-stat-modification", re.compile(r"PowerToughness|Pump|Characteristic|Animate")),
                 ("counters", re.compile(r"Counter")),
                 ("prevention-shields", re.compile(r"Prevent|Redirect|Reflect|Shield|ReplaceDamage")),
                 ("keyword-grants", re.compile(r"Keyword|Landwalk|GrantAbility|Flying|Haste|Defender")),
                 ("zone-moves", re.compile(r"Move|Shuffle|Exile|Return|Sacrifice|Destroy|Zone|Library|Attach")),
                 ("life", re.compile(r"Life")))
# How far back `touch` counts the commits that changed a group's owner files: the files card packets touch most
# are where a consolidation saves the most merge conflicts.
TOUCH_DAYS = 90
MAX_EXEMPLARS = 12
# Report heuristics, not grammar: phrases that mark a clause as naming its own subject or target.
SUBJECT_MARKERS = re.compile(
    r"\b(?:you control|your opponents control|an opponent controls|you don't control|target (?:creature|permanent|"
    r"artifact|enchantment|land|player|opponent|spell)|(?:all|each|other) (?:creatures|permanents|artifacts|lands)|"
    r"creatures (?:you|your)|nonland|noncreature|attacking creatures|blocking creatures)\b", re.IGNORECASE)
GROWTH_KEYS = ("text_forms.subject_forms", "definitions.single_consumer_effect_spec",
               "definitions.single_consumer_action_kind")
NO_UNITS = {"cards": 0, "status": {}, "units": []}


def clause_uses(root: Path) -> list[dict]:
    """Primary definition receipts with their source face and keywords."""
    evidence = json.loads((root / EVIDENCE).read_text())
    faces = {}
    for line in (root / SOURCE).read_text().splitlines():
        if line.strip():
            card = json.loads(line)
            parts = card.get("card_faces") or [card]
            faces[card["oracle_id"]] = (card["name"], [(face.get("name") or card["name"]) for face in parts],
                                        card.get("keywords") or [])
    uses = []
    for use in evidence["syntax"]["uses"]:
        binding, span = use["subject"].get("binding") or {}, use.get("span") or {}
        form, text = binding.get("syntax_form"), span.get("text")
        known = faces.get(use["subject"].get("oracle_id"))
        if (binding.get("kind") != "ability" or binding.get("clause_index") is not None
                or not form or not text or not known):
            continue
        name, names, keywords = known
        face = binding.get("face_index") or 0
        uses.append({"oracle_id": use["subject"]["oracle_id"], "card": name, "form": form, "clause": text,
                     "face_name": names[face] if face < len(names) else name, "keywords": keywords})
    return uses


def text_forms(uses: list[dict], comparisons: list[dict] | None = None) -> dict:
    """Per inner form: uses, cards, the share of its clauses that spell a subject, and its subsumption status."""
    rows = defaultdict(lambda: {"uses": 0, "cards": set(), "subject": 0, "general": 0, "identical": 0,
                                "differs": [], "examples": []})
    for index, use in enumerate(uses):
        row = rows[use["form"]]
        row["uses"] += 1
        row["cards"].add(use["card"])
        row["subject"] += bool(SUBJECT_MARKERS.search(use["clause"]))
        if len(row["examples"]) < 3:
            row["examples"].append(use["clause"])
        found = comparisons[index] if comparisons else None
        if found and found.get("general_form") and found["general_form"] != use["form"]:
            row["general"] += 1
            row["identical"] += bool(found.get("identical"))
            if not found.get("identical") and len(row["differs"]) < 5:
                row["differs"].append(use["card"])
    forms = {}
    for form, row in sorted(rows.items()):
        status = ("subsumed" if row["general"] and row["identical"] == row["uses"] else
                  "portable" if row["general"] else
                  "spells-subject" if row["subject"] * 2 >= row["uses"] else "neutral")
        forms[form] = {"status": status, "uses": row["uses"], "cards": len(row["cards"]),
                       "subject_uses": row["subject"], "general_uses": row["general"],
                       "identical_uses": row["identical"], "differs": row["differs"], "examples": row["examples"]}
    return {"schema": SCHEMA, "compared": comparisons is not None, "forms": forms}


def form_owners(root: Path, form: str) -> list[str]:
    """The compiler files that name a syntax form: its recognizer and the tests that pin it."""
    needle = f'"{form}"'
    return sorted(path.relative_to(root).as_posix() for path in (root / "crates").glob("*/src/**/*.rs")
                  if needle in path.read_text(encoding="utf-8", errors="replace"))


def migratable_forms(root: Path, uses: list[dict], report: dict) -> dict:
    """The subsumed and portable forms with what a `text-form` packet needs: their exemplar cards (name, Oracle
    ID and the set of the record that holds it) and the files that name the form."""
    support = support_sets(root)
    cards = defaultdict(dict)
    for use in uses:
        if use["oracle_id"] in support:
            cards[use["form"]].setdefault(use["oracle_id"], use["card"])
    for form, row in report["forms"].items():
        if row["status"] in ("subsumed", "portable"):
            row["exemplar_cards"] = [{"name": name, "oracle_id": oracle, "set": support[oracle]}
                                     for oracle, name in sorted(cards[form].items(), key=lambda item: item[1])][:12]
            row["owners"] = form_owners(root, form)
    return report


def effect_signatures(root: Path) -> dict[str, str]:
    """`EffectSpec` variant -> its field types, read from the enum's source."""
    source = (root / EFFECT_SPEC).read_text()
    body = source[source.index("pub enum EffectSpec {"):]
    depth, end = 0, 0
    for index, char in enumerate(body):
        depth += {"{": 1, "}": -1}.get(char, 0)
        if depth == 0 and char == "}":
            end = index
            break
    body = re.sub(r"//[^\n]*", "", body[len("pub enum EffectSpec {"):end])
    signatures, depth, start = {}, 0, 0
    for index, char in enumerate(body + ","):
        depth += {"{": 1, "(": 1, "<": 1, "}": -1, ")": -1, ">": -1}.get(char, 0)
        if char == "," and depth == 0:
            variant = body[start:index].strip()
            start = index + 1
            match = re.match(r"(?:#\[[^\]]*\]\s*)*([A-Z]\w*)\s*(.*)", variant, re.S)
            if match:
                types = re.findall(r":\s*([^,}]+)", match.group(2)) or re.findall(r"[^(),\s][^(),]*", match.group(2))
                signatures[match.group(1)] = ", ".join(sorted(t.strip() for t in types))
    return signatures


def tokens(name: str) -> frozenset[str]:
    return frozenset(re.findall(r"[A-Z][a-z0-9]*", name))


def families(table: dict[str, set], single: set[str], signatures: dict[str, str],
             threshold: float = 0.5) -> list[dict]:
    """Variants whose names share most of their words, linked transitively, kept when a family holds a
    single-consumer variant: `SelfSpellReductionIfBargained` beside `SelfSpellCostReductionIfControllerAttacked`."""
    names = sorted(table)
    parent = {name: name for name in names}

    def root_of(name: str) -> str:
        while parent[name] != name:
            parent[name] = parent[parent[name]]
            name = parent[name]
        return name
    words = {name: tokens(name) for name in names}
    for index, left in enumerate(names):
        for right in names[index + 1:]:
            shared = words[left] & words[right]
            if len(shared) >= 2 and len(shared) / len(words[left] | words[right]) >= threshold:
                parent[root_of(left)] = root_of(right)
    grouped = defaultdict(list)
    for name in names:
        grouped[root_of(name)].append(name)
    found = [{"variants": [{"variant": v, "consumers": len(table[v]), "signature": signatures.get(v, "?"),
                            "examples": sorted(table[v])[:3]} for v in members],
              "single_consumer": sorted(v for v in members if v in single)}
             for members in grouped.values() if len(members) > 1 and any(v in single for v in members)]
    return sorted(found, key=lambda family: (-len(family["variants"]), family["variants"][0]["variant"]))


def definitions(root: Path, touch=None) -> dict:
    """Variant use by supported cards; single-consumer variants in name families; each family's consolidation
    group. `touch(root, paths)` counts the commits that changed `paths` (tests replace it)."""
    census = json.loads((root / CENSUS).read_text())
    users = {"effect_spec": defaultdict(set), "action_kind": defaultdict(set)}
    oracles: dict[str, str] = {}
    for card in census["cards"]:
        oracles.setdefault(card["name"], card.get("oracle_id", ""))
        for kind, table in users.items():
            for variant in card.get(kind) or []:
                table[variant].add(card["name"])
    single = {kind: {v: sorted(cards)[0] for v, cards in table.items() if len(cards) == 1}
              for kind, table in users.items()}
    signatures = effect_signatures(root)
    candidates = {kind: families(table, set(single[kind]), signatures if kind == "effect_spec" else {})
                  for kind, table in users.items()}
    groups = consolidation_groups(root, users, candidates, signatures, oracles, touch=touch)
    return {"schema": SCHEMA,
            "variants": {kind: {v: len(cards) for v, cards in sorted(table.items())} for kind, table in users.items()},
            "single_consumer": single, "families": candidates, "groups": groups}


def support_sets(root: Path) -> dict[str, str]:
    """Oracle ID -> the first set whose support record holds it: where a card's record and cases live. A record
    is filed under its Oracle ID (`fixtures/card-support/SET/cards/xx/ORACLE.json`), so the path says it."""
    found: dict[str, str] = {}
    for path in sorted((root / "fixtures/card-support").glob("*/cards/*/*.json")):
        found.setdefault(path.stem, path.parts[-4])
    return found


def boundary_paths(root: Path) -> dict[str, list[str]]:
    """Serialized boundary -> the path prefixes it owns (policy/serialized-boundaries.json)."""
    path = root / BOUNDARIES
    if not path.is_file():
        return {}
    return {name: list(row.get("paths") or []) for name, row in json.loads(path.read_text())["boundaries"].items()}


def boundaries_owning(paths: list[str], owned: dict[str, list[str]]) -> dict[str, list[str]]:
    """{path: [boundary, ...]} for the paths a serialized boundary owns; tests are nobody's."""
    found = {}
    for path in paths:
        if path.endswith("_tests.rs"):
            continue
        owners = sorted(name for name, prefixes in owned.items() if any(path.startswith(p) for p in prefixes))
        if owners:
            found[path] = owners
    return found


def variant_index(root: Path) -> dict[str, dict[str, set[str]]]:
    """{kind: {variant: the Rust files naming it}}: every `EffectSpec::V` or `ActionKind::V` (qualified, or in a
    brace import) under crates/, read in one pass, plus each enum's own source for every variant."""
    found: dict[str, dict[str, set[str]]] = {kind: defaultdict(set) for kind in ENUMS}
    by_enum = {enum: kind for kind, enum in ENUMS.items()}
    token = re.compile(r"\b(EffectSpec|ActionKind)::(?:([A-Z]\w*)|\{([^}]*)\})")
    for path in (root / "crates").glob("*/src/**/*.rs"):
        relative = path.relative_to(root).as_posix()
        for match in token.finditer(path.read_text(encoding="utf-8", errors="replace")):
            kind = by_enum[match.group(1)]
            names = [match.group(2)] if match.group(2) else re.findall(r"\b([A-Z]\w*)\b", match.group(3))
            for name in names:
                found[kind][name].add(relative)
    return found


def variant_owners(index: dict, root: Path, kind: str, variants: list[str]) -> list[str]:
    """The Rust files that construct, match, lower, render or hash the variants, and the enum's own source."""
    source = {"effect_spec": EFFECT_SPEC, "action_kind": ACTION_KIND}[kind]
    found = {source} if (root / source).is_file() else set()
    for variant in variants:
        found |= index[kind].get(variant, set())
    return sorted(found)


# An owner file naming at least this many variants of the enum is a walker over the whole enum (the enum's own
# source, `effect_structure.rs`, the resolution-number and schedule walkers), which every packet adding a variant
# touches: it is `shared`, and the planner's overlap gate ignores it (design/migration-lane.md, "Definitions").
SHARED_VARIANTS = 32


def shared_owners(index: dict, kind: str) -> set[str]:
    """The files that name SHARED_VARIANTS or more variants of the enum, plus its hash adapters and source."""
    counts: dict[str, int] = defaultdict(int)
    for files in index.get(kind, {}).values():
        for path in files:
            counts[path] += 1
    return {path for path, count in counts.items() if count >= SHARED_VARIANTS}


def owner_kinds(owners: list[str], shared: set[str] = frozenset()) -> dict[str, list[str]]:
    """The owners by what they are: compiler constructors and matches, hash adapters, engine lowering, codec
    and vocabulary, and tests; and, across those, the `shared` ones no packet can avoid touching (the enum's
    source, the hash adapters and the walkers in `shared`)."""
    kinds: dict[str, list[str]] = {"compiler": [], "hash_adapters": [], "engine": [], "codec": [], "tests": [],
                                   "shared": []}
    sources = set(ENUM_SOURCES.values())
    for path in owners:
        name = path.rsplit("/", 1)[-1]
        if name.endswith("_tests.rs") or "/tests/" in path:
            kinds["tests"].append(path)
        elif name.startswith("hash_"):
            kinds["hash_adapters"].append(path)
        elif path.startswith("crates/vizier-content-magic-compiler/") or path.startswith("crates/vizier-compliance/"):
            kinds["compiler"].append(path)
        elif path.startswith("crates/vizier-magic/") or path.startswith("crates/vizier-engine/"):
            kinds["engine"].append(path)
        else:
            kinds["codec"].append(path)
        if path in shared or path in sources or name.startswith("hash_"):
            kinds["shared"].append(path)
    return kinds


def encoding(kind: str, owners: list[str], owned: dict[str, list[str]]) -> dict:
    """Whether folding the group changes only representation.

    `EffectSpec` is the compiler's authoring type: its lowering emits the same programs and its hash adapters
    keep the moved variants' tags, so nothing committed moves unless an owner file sits under a serialized
    boundary. `ActionKind` is the runtime action vocabulary (`tagged_kinds!`): its tags are in every compiled
    program and the artifact codec, so folding a variant re-emits programs and moves the catalog, a format step
    under design/serialized-boundary-admission.md."""
    if kind == "action_kind":
        return {"representation_only": False, "boundary_paths": {},
                "reason": "ActionKind is the runtime action vocabulary (tagged_kinds!, " + ACTION_KIND + "): its "
                          "tags are encoded in every compiled program and the artifact codec, so folding a variant "
                          "re-emits programs and moves the catalog hash; this needs a declared format step"}
    bounded = boundaries_owning(owners, owned)
    if bounded:
        names = sorted({name for owners_ in bounded.values() for name in owners_})
        return {"representation_only": False, "boundary_paths": bounded,
                "reason": "owner files sit under the serialized boundary " + ", ".join(names)}
    return {"representation_only": True, "boundary_paths": {},
            "reason": "an authoring type: the lowering keeps the compiled programs and the hash adapters keep "
                      "the moved variants' tags"}


def porting_family(root: Path, variants: list[str]) -> str | None:
    """The porting family a group belongs to, by the registry's variants first, then by its words."""
    path = root / PORTING
    if path.is_file():
        for family in json.loads(path.read_text()).get("families", []):
            known = set(family.get("variants") or []) | set((family.get("legacy_names") or {}).keys())
            if family.get("name") in PORTING_ORDER and known & set(variants):
                return family["name"]
    for name, words in PORTING_WORDS:
        if any(words.search(v) for v in variants):
            return name
    return None


def touch_index(root: Path) -> dict[str, set[str]]:
    """{file: the commits of the last TOUCH_DAYS days that changed it} ({} when the tree has no history)."""
    try:
        result = subprocess.run(["git", "-C", str(root), "log", f"--since={TOUCH_DAYS} days ago", "--pretty=%H",
                                 "--name-only", "--", "crates"], capture_output=True, text=True, check=True)
    except (OSError, subprocess.CalledProcessError):
        return {}
    found: dict[str, set[str]] = defaultdict(set)
    commit = None
    for line in result.stdout.splitlines():
        if re.fullmatch(r"[0-9a-f]{40}", line):
            commit = line
        elif line and commit:
            found[line].add(commit)
    return found


def touch_count(index: dict[str, set[str]], paths: list[str]) -> int:
    """How many commits changed any of the group's owner sources (tests excluded)."""
    commits: set[str] = set()
    for path in paths:
        if not path.endswith("_tests.rs"):
            commits |= index.get(path, set())
    return len(commits)


ENUMS = {"effect_spec": "EffectSpec", "action_kind": "ActionKind"}
ENUM_SOURCES = {"effect_spec": EFFECT_SPEC, "action_kind": ACTION_KIND}


def group_subject(kind: str, moved: list[str], target: str | None) -> str:
    """The planner's unit for a group: what folds into what, in the enum's own spelling."""
    enum = ENUMS[kind]
    into = f"{enum}::{target}" if target else "(no generic owner)"
    return ", ".join(f"{enum}::{v}" for v in moved) + f" -> {into}"


def target_for(moved: str, members: list[str], table: dict) -> str | None:
    """The family member a single-consumer variant folds into: the one with more than one consumer that shares
    the most words of its name, the most-used first; None when none shares two words (no generic owner)."""
    words = tokens(moved)
    scored = sorted(((len(words & tokens(member)), len(table[member]), member) for member in members
                     if member != moved and len(table[member]) > 1), reverse=True)
    if not scored or scored[0][0] < 2:
        return None
    return scored[0][2]


def confidence(moved: list[str], target: str) -> str:
    """`strong` when each moved name extends the target's or shares its verb (`MoveSourceThen` into
    `MoveSource`); `weak` when the names only share words (`AnimateObjectSet` into `MoveObjectSet`), which the
    editor judges first."""
    into = tokens(target)
    for name in moved:
        words = tokens(name)
        if not (into <= words or words <= into or re.findall(r"[A-Z][a-z0-9]*", name)[0]
                == re.findall(r"[A-Z][a-z0-9]*", target)[0]):
            return "weak"
    return "strong"


def reverse_primitive_folds(by_target: dict, signatures: dict) -> None:
    """Never move a shared `EffectPrimitive` into an `EffectSpec` variant; fold that variant into it instead.

    The census names a card's primitives beside its `EffectSpec` variants, so a primitive with one consumer reads
    as a variant to move, and `EffectSpec` has none to remove. Packet 2fed5095aebc (2026-10-24) was asked to fold
    `ChooseStoredInteger`, already an `EffectPrimitive`, into `EffectSpec::EntersChooseStoredInteger`; its editor
    found nothing to change. A primitive's group becomes the `EffectSpec` member folding into the primitive when
    nothing else folds into that member, and is dropped otherwise. `signatures` holds the `EffectSpec` variants."""
    for target in [name for name in by_target if name is not None]:
        primitives = [v for v in by_target[target] if v not in signatures]
        if not primitives:
            continue
        by_target[target] = [v for v in by_target[target] if v in signatures]
        if by_target[target]:
            continue
        del by_target[target]
        if len(primitives) == 1 and target in signatures and primitives[0] not in by_target:
            by_target[primitives[0]] = [target]


def consolidation_groups(root: Path, users: dict, found_families: dict, signatures: dict, oracles: dict,
                         touch=None) -> list[dict]:
    """One consolidation group per (family, generic owner): the family's single-consumer variants that fold into
    the same member (`target_for`), or listed without a target when none shares their name, which no packet can
    fold. Representation-only groups first, then the shared porting order, then the most-touched owner files.
    `touch(root, paths)` counts the commits that changed `paths`; the default reads the tree's history once."""
    if touch is None:
        touched = touch_index(root)
        touch = lambda _root, paths: touch_count(touched, paths)  # noqa: E731
    support = support_sets(root)
    owned = boundary_paths(root)
    index = variant_index(root)
    groups = []
    for kind, family_list in found_families.items():
        table = users[kind]
        shared = shared_owners(index, kind)
        for family in family_list:
            members = [v["variant"] for v in family["variants"]]
            by_target: dict[str | None, list[str]] = defaultdict(list)
            for variant in family["single_consumer"]:
                by_target[target_for(variant, members, table)].append(variant)
            if kind == "effect_spec":
                reverse_primitive_folds(by_target, signatures)
            for target, moved in sorted(by_target.items(), key=lambda item: item[0] or ""):
                variants = moved + ([target] if target else [])
                owners = variant_owners(index, root, kind, variants)
                consumers = sorted({name for v in moved for name in table[v]})
                others = sorted(table[target] - set(consumers)) if target else []
                exemplars = [{"name": name, "oracle_id": oracles[name], "set": support[oracles[name]]}
                             for name in consumers + others if oracles.get(name) in support][:MAX_EXEMPLARS]
                family_name = porting_family(root, variants)
                signature = (lambda v: signatures.get(v, "?")) if kind == "effect_spec" else (lambda v: "?")
                groups.append({
                    "subject": group_subject(kind, moved, target), "kind": kind, "family": members,
                    "moved": [{"variant": v, "signature": signature(v), "consumers": sorted(table[v])} for v in moved],
                    "target": ({"variant": target, "signature": signature(target), "consumers": len(table[target])}
                               if target else None),
                    "confidence": confidence(moved, target) if target else None,
                    "consumers": consumers, "exemplar_cards": exemplars,
                    "owners": owners, "owner_kinds": owner_kinds(owners, shared),
                    "encoding": encoding(kind, owners, owned),
                    "porting_family": family_name,
                    "rank": {"porting": (PORTING_ORDER.index(family_name) if family_name in PORTING_ORDER
                                         else len(PORTING_ORDER)),
                             "touch": touch(root, owners)},
                })
    return sorted(groups, key=lambda g: (not g["encoding"]["representation_only"], g["target"] is None,
                                         g["confidence"] == "weak", g["rank"]["porting"], -g["rank"]["touch"],
                                         g["subject"]))


def oracle_cards(root: Path) -> dict[str, dict]:
    cards = {}
    with gzip.open(root / ORACLE, "rt") as source:
        for line in source:
            card = json.loads(line)
            if card.get("layout") not in {"token", "art_series", "emblem", "double_faced_token"}:
                cards.setdefault(card["oracle_id"], card)
    return cards


def units(card: dict) -> list[str]:
    """A card's clauses and keyword items, reminder text removed, in printed order."""
    text = re.sub(r"\([^)]*\)", "", card.get("oracle_text") or "")
    keywords = {k.lower() for k in card.get("keywords") or []}
    found = []
    for line in (line.strip() for line in text.splitlines()):
        items = [item.strip() for item in line.split(",")]
        if line and all(item.split(" ")[0].lower() in keywords for item in items):
            found.extend(items)
            continue
        found.extend(part.strip() for part in re.split(r"(?<=[.])\s+(?=[A-Z])", line) if part.strip())
    return found


def unit_shape(unit: str, name: str) -> str:
    shape = unit.replace(name, "~")
    shape = re.sub(r"\{[^}]+\}", "{M}", shape)
    return re.sub(r"[+-]?\b\d+\b", "N", shape)


def hand_case_subjects(root: Path, names: set[str]) -> dict[str, list[str]]:
    """Card name -> its hand-written set cases (generated class cases excluded)."""
    found = defaultdict(list)
    for path in sorted((root / "compliance/cases/sets").glob("*/*.mtg")):
        text = path.read_text(errors="replace")
        if "class:generated" in text[:800]:
            continue
        tags = re.search(r"tags\s*=\s*\[([^\]]*)\]", text)
        named = [n for n in re.findall(r'"([^"]+)"', tags.group(1)) if n in names] if tags else []
        named = named or [n for n in re.findall(r'card "([^"]+)"', text) if n in names]
        if named:
            found[named[0]].append(path.relative_to(root).as_posix())
    return found


def template_units(root: Path, covered, registered=lambda unit, card: None) -> dict:
    """Untemplated units ranked by the cards they would complete; `covered(card)` is the class matcher.

    `registered(unit, card)` names the registered shape whose pattern reads the unit, whatever card kinds the
    shape serves. Such a unit already has its template: a card it does not complete lacks something else (the
    shape's kinds, or composition with its other units), so it is listed under `registered_units` for the
    composition or class lane, never ranked as a unit to author (2026-10-16: the published two-color mana shape
    serves lands and artifacts, and Maraleaf Pixie, a creature printing it, made the planner author it again)."""
    # Oracle ID -> the first set whose support record holds it: where an exemplar's hand cases and record live.
    support: dict[str, str] = {}
    for path in sorted((root / "fixtures/card-support").glob("*/cards/*/*.json")):
        support.setdefault(json.loads(path.read_text())["oracle_id"], path.parts[-4])
    cards = {oid: card for oid, card in oracle_cards(root).items() if oid in support and card.get("oracle_text")}
    cased = hand_case_subjects(root, {card["name"] for card in cards.values()})
    cache: dict[tuple, bool] = {}

    def templated(unit: str, card: dict) -> bool:
        key = (unit_shape(unit, card["name"]), card.get("type_line", "").split("—")[0].strip())
        if key not in cache:
            alone = {**card, "oracle_text": unit,
                     "keywords": [k for k in card.get("keywords") or [] if k.lower() in unit.lower()]}
            try:
                cache[key] = covered(alone)
            except (KeyError, ValueError, TypeError):
                cache[key] = False
        return cache[key]

    status, completes, printed = Counter(), defaultdict(lambda: {"hand": set(), "corpus": set()}), Counter()
    residual = defaultdict(lambda: {"shape": None, "kinds": set(), "cards": set()})
    for card in cards.values():
        name, parts = card["name"], units(card)
        for shape in {unit_shape(unit, name) for unit in parts}:
            printed[shape] += 1
        if covered(card):
            status["templated"] += 1
            continue
        missing = [unit for unit in parts if not templated(unit, card)]
        status["composition" if not missing else f"missing-{min(len(missing), 3)}"] += 1
        if len(missing) == 1 and (shape_name := registered(missing[0], card)):
            entry = residual[unit_shape(missing[0], name)]
            entry["shape"] = shape_name
            entry["kinds"].add(card.get("type_line", "").split("—")[0].strip())
            entry["cards"].add(name)
        elif len(missing) == 1:
            entry = completes[unit_shape(missing[0], name)]
            entry["corpus"].add(name)
            if name in cased:
                entry["hand"].add(name)
    ranked = sorted(completes.items(), key=lambda kv: (-len(kv[1]["hand"]), -len(kv[1]["corpus"]), kv[0]))
    by_name = {card["name"]: oid for oid, card in sorted(cards.items())}
    return {"schema": SCHEMA, "cards": len(cards), "status": dict(sorted(status.items())),
            "registered_units": [{"unit": shape, "shape": entry["shape"], "type_lines": sorted(entry["kinds"]),
                                  "cards": sorted(entry["cards"])[:12], "completes_corpus": len(entry["cards"])}
                                 for shape, entry in sorted(residual.items())],
            "units": [{"unit": shape, "completes_hand_cased": len(entry["hand"]),
                       "completes_corpus": len(entry["corpus"]), "printed_by": printed[shape],
                       "exemplars": sorted(entry["hand"] or entry["corpus"])[:12],
                       "exemplar_cards": [{"name": name, "oracle_id": by_name[name], "set": support[by_name[name]]}
                                          for name in sorted(entry["hand"] or entry["corpus"])[:12]],
                       "exemplar_cases": sorted(case for name in sorted(entry["hand"])[:12] for case in cased[name])}
                      for shape, entry in ranked]}


def backlog(forms: dict, defs: dict, unit_report: dict) -> dict:
    status = Counter(row["status"].replace("-", "_") for row in forms["forms"].values())
    subject_forms = sum(1 for row in forms["forms"].values() if row["subject_uses"] * 2 >= row["uses"])
    return {"schema": SCHEMA,
            "text_forms": {"forms": len(forms["forms"]), "subject_forms": subject_forms, **dict(sorted(status.items()))},
            "definitions": {"single_consumer_effect_spec": len(defs["single_consumer"]["effect_spec"]),
                            "single_consumer_action_kind": len(defs["single_consumer"]["action_kind"]),
                            **{f"{kind}_families": len(found) for kind, found in defs["families"].items()},
                            **{f"{kind}_single_consumer_in_families": sum(len(f["single_consumer"]) for f in found)
                               for kind, found in defs["families"].items()},
                            "groups": len(defs.get("groups", [])),
                            "representation_only_groups": sum(1 for g in defs.get("groups", [])
                                                              if g["encoding"]["representation_only"] and g["target"]),
                            "encoding_changing_groups": sum(1 for g in defs.get("groups", [])
                                                            if not g["encoding"]["representation_only"])},
            "template_units": {"cards": unit_report["cards"],
                               **{k.replace("-", "_"): v for k, v in unit_report["status"].items()},
                               "units_completing_hand_cased": sum(1 for u in unit_report["units"]
                                                                  if u["completes_hand_cased"])}}


def growth(root: Path) -> list[str]:
    """Recompute the counts `GROWTH_KEYS` track, without compiling, and compare them with the recorded backlog."""
    current = backlog(text_forms(clause_uses(root)), definitions(root), NO_UNITS)
    return regressions(current, json.loads((root / BACKLOG).read_text()))


def flat(value: dict, prefix: str = "") -> dict[str, int]:
    out = {}
    for key, item in value.items():
        if isinstance(item, dict):
            out.update(flat(item, f"{prefix}{key}."))
        elif isinstance(item, int) and not isinstance(item, bool):
            out[f"{prefix}{key}"] = item
    return out


def regressions(current: dict, recorded: dict) -> list[str]:
    """The tracked counts that grew past the recorded backlog: new legacy debt needs a backlog entry first."""
    now, before = flat(current), flat(recorded)
    return [f"{key}: {before.get(key, 0)} -> {now[key]}" for key in GROWTH_KEYS
            if now.get(key, 0) > before.get(key, 0)]


def write_backlog(root: Path, value: dict) -> None:
    (root / BACKLOG).write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")
