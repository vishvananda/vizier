#!/usr/bin/env python3
"""Generate prospective set cases from bounded foundation templates.

The source matcher identifies vanilla and keyword-creature candidates. Planning
and writing also compile each candidate and require the typed template shape
and complete source-blind rendering. They execute its linked foundations on a
clean committed base before admitting it. A foundation's generic subject does not
establish that a real card compiles to the same behavior, so this writes
ordinary set cases:

- `set.<SET>.<slug>`: the card's printed characteristics, read off the real card
  (the `foundation.characteristics.printed_face` templates);
- `set.<SET>.<slug>.<keyword>`: the keyword's foundation case with the real card
  in the place of the generic one. Plain keyword templates retain the original
  expectations; the Rampage contract derives the subject's two stat assertions,
  and a life template (trample's defender, lifelink's controller) derives that
  player's life from the card's power.

Since the typed template bindings (design/compliance-templates.md) every such
case whose template is `compliance = 4` runs as an instance the card's support
record lists, and this module renders its text only to prove the instance
expands to it; a file is written only for a template without placeholders for
what the card changes.

After execution and promotion, the support record cites the foundation and set
cases. A registry reference alone does not establish fresh foundation execution.
Plain keyword cases must hold for any eligible creature in the subject's place.
The numeric Rampage class checks its fixed blocker count and signed-integer
bounds before changing typed power/toughness expectations. It preserves the
scenario and unrelated assertions.

A class is a matcher from a card row to the foundation cases that cover it.
Keywords are the first, numeric Rampage the second; a shape class matches a
card whose whole text is one common non-keyword sentence with typed parameters
(`card_class_shapes`), compares them with the class compiler's decoded
parameters and derives the template's mana pool and stat assertions from them.
A shape names the card kinds it covers: a creature, a land (played or tapped
by its case) or an instant or sorcery (cast from hand by its case); a land's or
a spell's characteristics case pins no power or toughness.

A composed class (`composed_class`, design/card-template-composition.md) matches
a creature whose text is several paragraphs, each a list of templated keywords or
one shape. Each unit's templates run with the real card in the subject's place,
so the card's other units are present in every run, and each template derives
its numbers from its own unit (`derived`). Compatibility between a unit and
another unit's templates is executed (`card_class_mutation.Pair`) in the same
proof run as the cited foundations.
"""
from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass
import inspect
from functools import cache
import json
from pathlib import Path
import re
import subprocess
import sys
import unicodedata

import card_agent_proven_features as proven_features
import card_agent_foundation_proof as foundation_proof
import card_class_mutation as mutation
from card_class_numeric import (MANA_CONSUMERS, RampageParameters, attacks_each_combat_case, block_only_flying_case, cant_be_blocked_case, cant_block_case, convoke_case,
                                convoke_pool, cycling_case, enters_tapped_case, life_gain_check, morph_case, player_damage_check,
                                pump_case, rampage_check, regenerate_case, spell_damage_case, spell_draw_case, spell_pump_case, spell_pump_controlled_case, spell_pump_trample_case,
                                tap_mana_case, tap_mana_any_color_case, tap_mana_choice_case, tap_mana_damage_case, tap_target_case)
import card_class_shapes as shapes
import release_binding

ROOT = Path(__file__).resolve().parents[1]
GENERATED_TAG = "class:generated"
# A case the runner expands from a template with the card in its subject's place; the card's support record
# lists it (design/compliance-templates.md) and no case file is written.
INSTANCE_TAG = "class:instance"

CHARACTERISTIC_RULES = ("202.2", "205.2", "205.3", "208.1")
# The printed-face templates: a permanent is asserted on the battlefield, an instant or sorcery in its owner's hand.
CHARACTERISTICS_TEMPLATES = {"battlefield": "foundation.characteristics.printed_face",
                             "hand": "foundation.characteristics.printed_spell_face"}
# A supertype's rule acts on the supertype, which the characteristics case asserts on the real card; the rule
# itself is proven once. Its foundation case casts a real card for its cost, so it is cited, not instantiated.
COLORS = {"W": "white", "U": "blue", "B": "black", "R": "red", "G": "green"}
# A verified card must cite a foundation case. A creature with no text cites what any creature does with its
# printed numbers, proven once on a generic 2/2, as the hand-verified vanilla creatures do; its characteristics
# case pins the real card's numbers.
CREATURE_PROOF = "foundation.combat.bear_damages_player"
SUPERTYPE_PROOFS = {"Legendary": "foundation.effects.legend_rule_duplicate_names"}


@dataclass(frozen=True)
class Unit:
    """One shape unit of a card: the shape with the parameters its paragraph bound, its display position on the
    face (the case language's `ability printed N`, which the class compiler reports as the unit's `index`) and the
    template cases selected for it, whose derivations read this unit's numbers."""
    match: shapes.Match
    position: int
    case_ids: tuple[str, ...]


@dataclass(frozen=True)
class Coverage:
    """What proves one card: foundation cases, and the generic card each one lets the real card replace."""
    kind: str
    templates: tuple[tuple[str, str, str], ...]  # (suffix, foundation case id, subject)
    proofs: tuple[str, ...] = ()                  # foundation cases cited without a per-card case
    numeric: RampageParameters | None = None
    player_damage: tuple[str, ...] = ()           # template cases whose defender's life the card's power sets
    shape: shapes.Match | None = None             # the one shape the card's text is, with its typed parameters
    life_gain: tuple[str, ...] = ()               # template cases whose controller's life the card's power sets
    units: tuple[Unit, ...] = ()                  # the card's shape units in face order
    pairs: tuple[mutation.Pair, ...] = ()         # the executed pairs its composition needs


def proof_ids(found: Coverage) -> tuple[str, ...]:
    """The foundations required by one complete template coverage decision."""
    return tuple(sorted(set(found.proofs) | {case for _, case, _ in found.templates}))


def slugify(value: str) -> str:
    normalized = unicodedata.normalize("NFKD", value).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", normalized.lower()).strip("-")


def printed_keywords(card: dict) -> list[str] | None:
    """The card's text as keywords, when it is nothing else and the source's own keyword list agrees.

    Scryfall adds the umbrella "Landwalk" to every card that prints a particular walk; the text names only
    the walk, so the umbrella is dropped when a walk is printed.
    """
    text = re.sub(r"\([^)]*\)", "", card.get("oracle_text") or "").strip()
    printed = sorted(part.strip().lower() for part in re.split(r"[\n,;]", text) if part.strip())
    source = [keyword.lower() for keyword in card.get("keywords") or []]
    if "landwalk" in source and "landwalk" not in printed and any(
            word.endswith("walk") and word != "landwalk" for word in printed):
        source.remove("landwalk")
    # Two independent readings must agree: the text itself and the source's own keyword list.
    return printed if printed == sorted(source) else None


def keyword_class(card: dict, policy: Path | None = None) -> Coverage | None:
    """A single-faced creature with whole-number stats whose text is nothing, or only covered keywords."""
    if (card.get("layout") != "normal" or card.get("card_faces") or "Creature" not in (card.get("type_line") or "")
            or not all(re.fullmatch(r"-?\d+", str(card.get(key) or "")) for key in ("power", "toughness"))):
        return None
    printed = printed_keywords(card)
    if printed is None:
        return None
    if 'convoke' in printed:
        try:
            convoke_pool(card.get('mana_cost'))
        except ValueError:
            return None
    templates = proven_features.substitutable(policy)
    if len(set(printed)) != len(printed) or any(keyword not in templates for keyword in printed):
        return None
    supertypes = (card.get("type_line") or "").partition("—")[0].split()
    if any(word in ("World", "Snow", "Basic") for word in supertypes):
        return None  # no cited proof for these supertypes yet
    selected, primary_proofs, damage, gain = [], [], [], []
    for keyword in printed:
        options = templates[keyword]
        template = next((item for item in options if item.rampage_blockers is None and item.accepts(
            frozenset(printed), int(card["power"]), int(card["toughness"]), card.get("mana_cost"))), None)
        if template is None:
            return None
        selected.append((slugify(keyword), template.case_id, template.subject))
        if template.player_damage is not None:
            damage.append(template.case_id)
        if template.life_gain is not None:
            gain.append(template.case_id)
        if template != options[0]:
            primary_proofs.append(options[0].case_id)
    return Coverage("keyword" if printed else "vanilla",
                    tuple(selected),
                    (*(() if printed else (CREATURE_PROOF,)),
                     *primary_proofs,
                     *(proof for word, proof in SUPERTYPE_PROOFS.items() if word in supertypes)),
                    player_damage=tuple(damage), life_gain=tuple(gain))


def rampage_class(card: dict, policy: Path | None = None) -> Coverage | None:
    """Discover a single intrinsic numeric keyword; the compiler proves its graph."""
    if (card.get('layout') != 'normal' or card.get('card_faces')
            or 'Creature' not in (card.get('type_line') or '')
            or card.get('keywords') != ['Rampage']
            or not all(re.fullmatch(r'-?\d+', str(card.get(key) or '')) for key in ('power', 'toughness'))):
        return None
    text = re.sub(r'\([^)]*\)', '', card.get('oracle_text') or '').strip()
    match = re.fullmatch(r'Rampage ([1-9][0-9]*)', text)
    if match is None:
        return None
    options = proven_features.substitutable(policy).get('rampage', ())
    if len(options) != 1 or options[0].rampage_blockers is None:
        return None
    template = options[0]
    try:
        numeric = RampageParameters(int(card['power']), int(card['toughness']), int(match[1]), template.rampage_blockers)
    except ValueError:
        return None
    if not template.accepts(frozenset({'rampage'}), numeric.power, numeric.toughness):
        return None
    supertypes = card['type_line'].partition('—')[0].split()
    if any(word in ('World', 'Snow', 'Basic') for word in supertypes):
        return None
    entry = next(entry for entry in proven_features.features(policy) if entry['name'] == 'rampage')
    return Coverage('rampage', (('rampage', template.case_id, template.subject),),
                    (*entry['proof'], *(proof for word, proof in SUPERTYPE_PROOFS.items() if word in supertypes)),
                    numeric)


def shape_suffix(name: str, template, index: int) -> str:
    """Keep distinct executable cases of one shape distinct, including non-option alternatives."""
    if template.mutation is not None:
        return name + '-' + template.mutation.replace('_', '-')
    if index == 0:
        return name
    tail = template.case_id.rsplit('.', 1)[-1].removeprefix(name.replace('-', '_') + '_')
    return name + '-' + tail.replace('_', '-')


def shape_class(card: dict, policy: Path | None = None) -> Coverage | None:
    """A single-faced card of a shape's kind whose whole text is that shape and no keyword ability.

    A creature needs whole-number stats; a land or a spell has none (`card_class_shapes.kind_of`). The source's
    keyword list is the second reading, as for keyword cards: it may name only the keyword actions the shape's
    text uses (`Regenerate`), never a keyword ability the pattern did not see.
    """
    if card.get('layout') != 'normal' or card.get('card_faces') or shapes.kind_of(card) is None:
        return None
    found = shapes.match(card)
    if found is None or not {str(word).lower() for word in card.get('keywords') or ()} <= found.shape.source_keywords:
        return None
    shape, parameters = found.shape, found.parameters
    supertypes = card['type_line'].partition('—')[0].split()
    if any(word in ('World', 'Snow', 'Basic') for word in supertypes):
        return None
    selected = []
    variant = shape.variant(parameters)
    for template in proven_features.shape_templates(policy).get(shape.name, ()):
        if template.mutation not in (None, 'once_each_turn'):
            return None  # a restriction this generator cannot derive
        if template.mutation == 'once_each_turn' and not getattr(parameters, 'once_each_turn', False):
            continue
        if template.variant is not None and template.variant != variant:
            continue  # a template for another binding of the shape's word (damage to a creature, not a player)
        # A source contract bounds only a creature's stats; a land or a spell has none to bound.
        if (shapes.kind_of(card) == 'creature'
                and not template.accepts(frozenset(), int(card['power']), int(card['toughness']))):
            return None
        suffix = shape_suffix(shape.name, template, len(selected))
        selected.append((suffix, template.case_id, template.subject))
    if not selected or selected[0][0] != shape.name:
        return None
    entry = next(entry for entry in proven_features.features(policy) if entry.get('shape') == shape.name)
    # The whole text is one paragraph, so the shape is the face's first ability.
    return Coverage(shape.name, tuple(selected),
                    (*entry['proof'], *(proof for word, proof in SUPERTYPE_PROOFS.items() if word in supertypes)),
                    shape=found, units=(Unit(found, 1, tuple(case for _, case, _ in selected)),))


# The most generated template cases a card may have beside its characteristics case
# (`card_class_generation.MAX_CASES`, which counts both).
MAX_TEMPLATE_CASES = 7


def read_units(card: dict, keywords) -> tuple[list[tuple[str, int]], list[tuple[shapes.Match, int]]] | None:
    """The card's paragraphs as units: (keyword, position) and (shape match, position), or None.

    A paragraph whose comma-separated words all satisfy `keywords` (a predicate on a lowercased word) is a
    set of keyword units, read as `printed_keywords` reads them. Any other paragraph must fullmatch exactly one
    shape of the card's kind, with parameters in bounds. A paragraph that is neither, a unit printed twice, or
    two triggered units on one event refuse the card. Positions are one-based paragraph numbers, which the
    class compiler reports as each ability's display position.
    """
    words, units = [], []
    for position, paragraph in enumerate(shapes.paragraphs(card), 1):
        parts = [part.strip().lower() for part in re.split(r'[,;]', paragraph) if part.strip()]
        if parts and all(keywords(part) for part in parts):
            words.extend((part, position) for part in parts)
            continue
        found = shapes.paragraph_matches(card, paragraph)
        if len(found) != 1 or found[0] is None:
            return None
        units.append((found[0], position))
    names = [word for word, _ in words] + [found.shape.name for found, _ in units]
    events = [found.shape.event for found, _ in units if found.shape.event is not None]
    if len(set(names)) != len(names) or len(set(events)) != len(events):
        return None
    return words, units


def source_agrees(card: dict, words: list[str], units) -> bool:
    """The source keyword list is the keyword units plus keyword actions the shape units' text uses."""
    source = {str(word).lower() for word in card.get('keywords') or ()}
    if 'landwalk' in source and 'landwalk' not in words and any(
            word.endswith('walk') and word != 'landwalk' for word in words):
        source.discard('landwalk')
    actions = frozenset().union(*(found.shape.source_keywords for found, _ in units))
    return set(words) <= source and source - set(words) <= actions


def _shape_rows(found: shapes.Match, policy: Path | None):
    """The shape's template rows this card selects (as `shape_class` selects them), or None when one refuses."""
    rows = []
    for template in proven_features.shape_templates(policy).get(found.shape.name, ()):
        if template.mutation not in (None, 'once_each_turn'):
            return None
        if template.mutation == 'once_each_turn' and not getattr(found.parameters, 'once_each_turn', False):
            continue
        if template.variant is not None and template.variant != found.shape.variant(found.parameters):
            continue
        rows.append(template)
    return rows if rows and rows[0].mutation is None else None


def _guest(name: str, found: shapes.Match | None, policy: Path | None) -> tuple:
    """(guest name, the template its statement is copied from, variant) for a unit added to another's subject."""
    if found is None:
        return name, None, None
    variant = found.shape.variant(found.parameters)
    effect = next(row for row in _shape_rows(found, policy) if row.mutation is None)
    return name, mutation.Template(name, effect.case_id, effect.subject, found.shape.ability), variant


def composed_class(card: dict, policy: Path | None = None) -> Coverage | None:
    """A creature's keyword and shape paragraphs, or a land's shape paragraphs, with at least two units.

    Every template row selected for a unit hosts every other unit of the card: a keyword guest on a keyword row
    by that row's `compatible_keywords`, every other pair by execution (`Coverage.pairs`, run by admission). A
    row that does not declare `"composition": "executed"` or excludes a guest refuses the card. Keywords compose
    only on creatures; land shapes each decide their own kind. Rampage stays alone, as the class compiler requires.
    """
    kind = shapes.kind_of(card)
    if card.get('layout') != 'normal' or card.get('card_faces') or kind not in ('creature', 'land', 'spell'):
        return None
    supertypes = (card.get('type_line') or '').partition('—')[0].split()
    if any(word in ('World', 'Snow', 'Basic') for word in supertypes):
        return None
    keyword_templates = proven_features.substitutable(policy)
    read = read_units(card, lambda word: word in keyword_templates and word != 'rampage')
    if read is None:
        return None
    positioned, shaped = read
    words = [word for word, _ in positioned]
    if kind != 'creature' and words:
        return None
    if not shaped or len(words) + len(shaped) < 2 or not source_agrees(card, words, shaped):
        return None
    power, toughness = (int(card['power']), int(card['toughness'])) if kind == 'creature' else (None, None)
    guests = [_guest(word, None, policy) for word in words]
    selected, proofs, damage, gain, units, hosts = [], [], [], [], [], []
    for word in words:
        options = keyword_templates[word]
        template = next((item for item in options if item.rampage_blockers is None and item.accepts(
            frozenset(words), power, toughness, card.get('mana_cost'))), None)
        if template is None:
            return None
        selected.append((slugify(word), template.case_id, template.subject))
        damage.extend([template.case_id] if template.player_damage is not None else [])
        gain.extend([template.case_id] if template.life_gain is not None else [])
        proofs.extend([options[0].case_id] if template != options[0] else [])
        hosts.append((template, mutation.Template(word, template.case_id, template.subject), word))
    for found, position in shaped:
        rows = _shape_rows(found, policy)
        if rows is None:
            return None
        guests.append(_guest(found.shape.name, found, policy))
        for index, template in enumerate(rows):
            if ((kind == 'creature' and not template.accepts(frozenset(), power, toughness))
                    or template.contract.excluded_keywords & set(words)):
                return None
            suffix = shape_suffix(found.shape.name, template, index)
            selected.append((suffix, template.case_id, template.subject))
            hosts.append((template, mutation.Template(found.shape.name, template.case_id, template.subject,
                                                      found.shape.ability, template.mutation, found.shape.inert),
                          found.shape.name))
        entry = next(entry for entry in proven_features.features(policy) if entry.get('shape') == found.shape.name)
        proofs.extend(entry['proof'])
        units.append(Unit(found, position, tuple(template.case_id for template in rows)))
    if len(selected) > MAX_TEMPLATE_CASES:
        return None
    pairs = []
    for template, host, own in hosts:
        for name, guest, variant in guests:
            if name == own or (guest is None and host.ability is None):
                continue   # itself, or a keyword guest on a keyword row: its compatible_keywords decided
            if (not template.composes or name in template.contract.excluded_shapes
                    or name in template.contract.excluded_keywords):
                return None
            pairs.append(mutation.Pair(host, name, guest, variant))
    return Coverage('composed', tuple(selected),
                    (*proofs, *(proof for word, proof in SUPERTYPE_PROOFS.items() if word in supertypes)),
                    player_damage=tuple(damage), life_gain=tuple(gain), units=tuple(units), pairs=tuple(pairs))


CLASSES = (keyword_class, rampage_class, shape_class, composed_class)
# Each shape's derivation: the template and its check with the real card's numbers (card_class_numeric for
# the activated shapes, the shape's own `derive` for the rest).
SHAPE_CASES = {'activated-pump': pump_case, 'activated-regenerate': regenerate_case,
               'draw-a-card': spell_draw_case,
               'spell-pump-draw': spell_draw_case, 'spell-damage-draw': spell_draw_case,
               'activated-tap-target': tap_target_case, 'activated-tap-mana': tap_mana_case,
               'activated-tap-mana-any-color': tap_mana_any_color_case,
               'activated-tap-mana-choice': tap_mana_choice_case,
               'activated-tap-mana-damage': tap_mana_damage_case,
               'spell-pump-controlled': spell_pump_controlled_case, 'spell-pump-target': spell_pump_case,
               'spell-pump-trample': spell_pump_trample_case, 'spell-damage-any-target': spell_damage_case,
               'land-enters-tapped': enters_tapped_case, 'attacks-each-combat': attacks_each_combat_case,
               'this-creature-can-block-only-creatures-with-4bec72': block_only_flying_case, 'cant-be-blocked': cant_be_blocked_case, 'cant-block': cant_block_case, 'cycling': cycling_case, 'morph': morph_case,
               **{name: shape.derive for name, shape in shapes.SHAPES.items() if shape.derive is not None}}


def coverage(card: dict, policy: Path | None = None) -> Coverage | None:
    for matcher in CLASSES:
        found = matcher(card, policy)
        if found is not None:
            return found
    return None


def compiled_coverage(root: Path, cards: list[dict]) -> dict[str, bool]:
    """Compile this batch and check the whole template shape and source-blind rendering.

    The report comes directly from Cargo's current compiler, never from a saved
    audit or a caller-supplied pass record. Foundation execution and ordinary
    per-card publication evidence remain separate requirements.
    """
    if not cards:
        return {}
    identities = [card["oracle_id"] for card in cards]
    if len(set(identities)) != len(identities):
        raise ValueError("class coverage requires unique Oracle IDs")
    result = subprocess.run(
        ["cargo", "run", "--locked", "--quiet", "-p", "vizier-content-magic-compiler",
         "--features", "oracle-grammar", "--bin", "cardpack",
         "--", "class-coverage", "--oracle-grammar", "-"], cwd=root, check=True, stdout=subprocess.PIPE, text=True,
        input="".join(json.dumps(card, ensure_ascii=False) + "\n" for card in cards),
    )
    report = json.loads(result.stdout)
    if (not isinstance(report, dict) or report.get("schema") != 6
            or not isinstance(report.get("cards"), list)
            or any(not isinstance(row, dict) for row in report["cards"])
            or [row.get("oracle_id") for row in report["cards"]] != identities):
        raise ValueError("class compiler returned an incompatible or mismatched coverage report")
    found = {}
    policy = root / "policy/proven-features.json"
    for card, row in zip(cards, report["cards"]):
        shape = row.get("shape")
        candidate = coverage(card, policy)
        found[card["oracle_id"]] = (
            candidate is not None
            and row.get("render_complete") is True and row.get("reason") is None
            and isinstance(shape, dict)
            and 'rampage_amount' in shape
            and (shape['rampage_amount'] is None if candidate.numeric is None else
                 type(shape['rampage_amount']) is int and shape['rampage_amount'] == candidate.numeric.amount)
            # The compiled abilities and the text are two independent readings of the units: each printed
            # ability decodes into the unit its paragraph is, at the same position, with the same parameters.
            # A shape whose decoder the compiler lacks reports no unit, so its card is refused.
            and shape.get("abilities") == compiled_units(candidate)
            and isinstance(shape.get("keywords"), list)
            and without_absorbed(shape["keywords"], candidate) == compiled_keywords(card, candidate)
            and shape.get("legendary") is ("Legendary" in card["type_line"].partition("—")[0].split())
            # A creature's compiled stats are its printed ones; a land or a spell compiles none.
            and all(("power" in shape and "toughness" in shape) and (
                shape[field] is None if shapes.kind_of(card) != "creature"
                else type(shape[field]) is int and shape[field] == int(card[field]))
                for field in ("power", "toughness"))
        )
    return found


def compiled_units(found: Coverage) -> list[dict]:
    """The class compiler's schema-6 `abilities` for a card printing exactly `found`'s units."""
    return [{"index": unit.position, "shape": unit.match.shape.name, "parameters": unit.match.parameters.compiled()}
            for unit in found.units]


def absorbed_keywords(found: Coverage) -> frozenset[str]:
    """The source keywords `found`'s units compile into abilities rather than keywords (`Shape.absorbed_keywords`):
    the `Equip` the compiler builds as an activated ability. Whether the compiler also lists such a keyword
    depends on the clause's reminder text, so both keyword readings are compared without them."""
    return frozenset().union(*(unit.match.shape.absorbed_keywords for unit in found.units))


def without_absorbed(keywords, found: Coverage) -> list[str]:
    absorbed = absorbed_keywords(found)
    return sorted(word for word in keywords if str(word).lower() not in absorbed)


def compiled_keywords(card: dict, found: Coverage) -> list[str]:
    """The keywords the class compiler must report for a card whose source lists `card["keywords"]` and whose
    units are `found`'s: the source's list less the absorbed ones, which the report is compared without too."""
    return without_absorbed(card.get("keywords") or [], found)


def admission(root: Path, cards: list[dict], *, expected_base: str | None = None,
              refuse_invalid: bool = False) -> dict[str, bool]:
    """Require the compiled class contract and freshly executed foundation cases.

    A template the derivation cannot read raises, so a writer or promotion stops on it. The driver's class sweep
    passes `refuse_invalid`: there the card alone is refused, because one bad template must not stop every
    admission (2026-09-25).
    """
    if not cards and expected_base is None:
        return {}
    source = release_binding.source(root)
    if expected_base is not None and source['commit'] != expected_base:
        raise ValueError('class admission requires the exact accepted base')
    if not cards:
        return {}
    policy = root / "policy/proven-features.json"
    proven_features.features(policy, fresh=True)
    typed = compiled_coverage(root, cards)
    requirements, needed, index = {}, {}, None
    for card in cards:
        if typed[card["oracle_id"]]:
            found = coverage(card, policy)
            try:
                if (found.numeric is not None or found.player_damage or found.life_gain
                        or found.shape is not None or found.units):
                    index = foundation_cases(root) if index is None else index
                    for _, case_id, subject in found.templates:
                        path = index.get(case_id)
                        if path is not None:
                            derived(found, card, case_id, subject, *template_text(path))
                runs = {}
                if found.pairs:
                    index = foundation_cases(root) if index is None else index
                    runs = mutation.pair_cases(root, found.pairs, index)
            except ValueError as error:
                # On 2026-09-25 the enters-gain-life template cast its subject from the actions instead of
                # placing it, and the derivation's error stopped every class admission for hours.
                if not refuse_invalid:
                    raise
                print(f"class admission refused {card.get('name', card['oracle_id'])}: {error}", file=sys.stderr)
                typed[card["oracle_id"]] = False
                continue
            needed.update(runs)
            requirements[card["oracle_id"]] = (*proof_ids(found), *sorted(runs))
    if needed:
        # A composed card's pairs run in the same prepared corpus and runner invocation as the foundations.
        run = foundation_proof.execute(root, {case for cases in requirements.values() for case in cases
                                              if case not in needed}, pairs=needed)
        proved = run.admit(requirements)
        for card in cards:
            failing = [f"{case_id}: {run.problems[case_id]}" for case_id in requirements.get(card["oracle_id"], ())
                       if case_id in run.problems]
            if failing:
                print(f"class admission refused {card.get('name', card['oracle_id'])}: a pair did not hold: "
                      + "; ".join(failing), file=sys.stderr)
    else:
        proved = foundation_proof.admit(root, requirements)
    if release_binding.source(root) != source:
        raise ValueError("class admission source changed during validation")
    return {identity: covered and proved.get(identity, False) for identity, covered in typed.items()}


def _combat_power(found: Coverage, card: dict) -> int:
    """Power after attack triggers resolve in the damage-reading keyword scenarios."""
    return int(card['power']) + sum(unit.match.parameters.power_change for unit in found.units
                                  if unit.match.shape.name == 'attacks-self-pump')


def derived(found: Coverage, card: dict, case_id: str, subject: str, template: str, check: str) -> tuple[str, str]:
    """A template and its check with the numbers the real card changes; plain templates keep theirs.

    Each template reads its own unit: a shape unit's template derives from that unit's parameters and activates
    the unit at its face position; a keyword template reads the card's printed numbers.
    """
    unit = next((unit for unit in found.units if case_id in unit.case_ids), None)
    if unit is not None:
        mtg, check = SHAPE_CASES[unit.match.shape.name](template, check, subject, unit.match.parameters)
        return printed_position(mtg, subject, unit.position), check
    if found.numeric is not None:
        return template, rampage_check(template, check, subject, found.numeric)
    if case_id == 'foundation.mana.convoke_casts_with_creature':
        return convoke_case(template, check, subject, card.get('mana_cost'))
    if case_id in found.player_damage:
        return template, player_damage_check(template, check, subject, _combat_power(found, card))
    if case_id in found.life_gain:
        return template, life_gain_check(template, check, subject, _combat_power(found, card))
    return template, check


def printed_position(template: str, subject: str, position: int) -> str:
    """The template activating its subject's ability at the real card's face position instead of the first.

    The generic subject prints its one ability first. A real card's unit may sit later: a keyword paragraph
    before it takes a position (`ability printed 2` on a card printing Flying and then the ability).
    """
    if position == 1:
        return template
    placed = re.findall(r"\bcard @" + re.escape(subject) + r" as (\$[a-z][a-z0-9_]*)", template)
    if not placed or len(placed) != len(set(placed)):
        raise ValueError(f"template must place @{subject} with distinct aliases to address its ability")
    pattern = r"(\bactivate (?:" + '|'.join(map(re.escape, placed)) + r") ability printed )([0-9]+)\b"
    if any(number != "1" for _, number in re.findall(pattern, template)):
        raise ValueError(f"template activates an ability of @{subject} other than its one printed ability")
    return re.sub(pattern, lambda match: match[1] + str(position), template)


def _templates():
    sys.path.insert(0, str(ROOT / "compliance/runner"))
    from mtg_compliance import template
    return template


SUPERTYPES = ("Basic", "Legendary", "Snow", "World")
CONVOKE_TEMPLATE = "foundation.mana.convoke_casts_with_creature"


def _activations(template_text: str, subject: str) -> int:
    """How often the template activates its subject's printed ability: the pool pays its cost that many times."""
    aliases = set(re.findall(r"\bcard @" + re.escape(subject) + r" as (\$[a-z][a-z0-9_]*)", template_text))
    return sum(len(re.findall(r"\bactivate " + re.escape(alias) + r" ability printed ", template_text))
               for alias in aliases)


def _pool(found: Coverage, card: dict, template_id: str, unit: Unit | None, template_text: str, subject: str):
    """The mana pool the real card's cost needs: the convoke template's missing-symbol pool, a cast shape's printed
    cost, or an activated shape's cost paid once per activation of the template."""
    if template_id == CONVOKE_TEMPLATE:
        return convoke_pool(card.get("mana_cost"))
    if unit is None or not hasattr(unit.match.parameters, "pool"):
        raise ValueError(f"{template_id} binds a pool, which no shape unit of {card['name']} pays")
    pool = unit.match.parameters.pool
    if inspect.signature(pool).parameters:
        return pool(max(1, _activations(template_text, subject)))
    return pool()


def _printed_fact(name: str, found: Coverage, card: dict, template_id: str, unit: Unit | None,
                  template_text: str, subject: str, templates):
    """One parameter read from the card's printed face, as a template value, or ABSENT for a fact the card lacks."""
    if name in ("power", "toughness"):
        if name == 'power' and template_id in (*found.player_damage, *found.life_gain):
            return _combat_power(found, card)
        printed = str(card.get(name) or "")
        return int(printed) if re.fullmatch(r"-?[0-9]+", printed) else templates.ABSENT
    if name == "rampage" and found.numeric is not None:
        return found.numeric.amount
    left, _, right = (card.get("type_line") or "").partition("\u2014")
    words = left.split()
    if name == "colors":
        return templates.Items(tuple(templates.Word(color) for color in sorted(COLORS[c] for c in card.get("colors") or [])))
    if name == "supertypes":
        supertypes = sorted(word for word in words if word in SUPERTYPES)
        return templates.Items(tuple(supertypes)) if supertypes else templates.ABSENT
    if name == "card_types":
        return templates.Items(tuple(sorted(word for word in words if word not in SUPERTYPES)))
    if name == "subtypes":
        subtypes = set(right.split())
        if "Changeling" in (card.get("keywords") or ()):
            subtypes |= set((ROOT / "crates/vizier-content-magic/src/creature_subtypes.txt").read_text().splitlines())
        return templates.Items(tuple(sorted(subtypes)))
    if name == "pool":
        return templates.Counts(tuple(_pool(found, card, template_id, unit, template_text, subject).items()))
    if unit is None:
        raise ValueError(f"{template_id} declares {name!r}, which no printed fact of {card['name']} binds")
    if template_id == "foundation.mana.tap_mana_activation_pays_its_color":
        if name == "consumer":
            return MANA_CONSUMERS[unit.match.parameters.color()][0]
        if name == "consumer_extra":
            return MANA_CONSUMERS[unit.match.parameters.color()][1]
    if name == "position":
        return unit.position
    if name == "color":
        return templates.Word(unit.match.parameters.color())
    if name in ("scry_bottom", "scry_remaining_bottom", "scry_remaining_top") and hasattr(unit.match.parameters, "library_order"):
        index = ("scry_bottom", "scry_remaining_bottom", "scry_remaining_top").index(name)
        return templates.Word(unit.match.parameters.library_order()[index])
    if name == "scry_top_choice" and hasattr(unit.match.parameters, "library_order"):
        return 0 if unit.match.parameters.amount >= 3 else templates.ABSENT
    if name in ("power_change", "toughness_change", "amount") and hasattr(unit.match.parameters, name):
        return getattr(unit.match.parameters, name)
    raise ValueError(f"{template_id} declares {name!r}, which no printed fact of {card['name']} binds")


def bind(found: Coverage, card: dict, template_id: str, parameters: dict, template_text: str = "",
         subject: str = "") -> dict[str, int | str]:
    """A template's bindings: each declared parameter read from the card's printed face, in record form.

    The binder is the game's vocabulary for parameters: `power` and `toughness` are the printed stats (absent on
    a card without them), `rampage` the printed Rampage amount, `colors`, `supertypes` (absent when the card
    prints none), `card_types` and `subtypes` the printed type line, `pool` the mana the card's cost needs,
    `position` the unit's face position, `color` the mana a tap-mana unit adds and `power_change`,
    `toughness_change` and `amount` the unit's numbers. A parameter it cannot read, or one whose fact has
    another type than the template's default, refuses the card, so a template's values never come from the
    engine under test.
    """
    templates = _templates()
    unit = next((unit for unit in found.units if template_id in unit.case_ids), None)
    values = {}
    for name in sorted(parameters):
        value = _printed_fact(name, found, card, template_id, unit, template_text, subject, templates)
        declared = templates.kind(parameters[name])
        if value is not templates.ABSENT and templates.kind(value) != declared:
            raise ValueError(f"{template_id} declares {name} as a {declared}; {card['name']} prints a "
                             f"{templates.kind(value)}")
        values[name] = templates.binding(value)
    return values


def instances(root: Path, set_code: str, card: dict, generated: dict | None = None,
              index: dict[str, Path] | None = None) -> dict[str, dict]:
    """{case id: {template, bindings}} for the card's cases its templates run as instances.

    A `compliance = 4` template runs as an instance with the card's bindings. The instance must expand to
    exactly the case this generator renders for the card (`generated`, from `cases`), apart from its tag: the
    template's placeholders say what the derivation says, or the card is refused.
    """
    found = coverage(card, root / "policy/proven-features.json")
    if found is None:
        return {}
    index = foundation_cases(root) if index is None else index
    generated = cases(root, set_code, card, index) if generated is None else generated
    templates = _templates()
    own = f"set.{set_code}.{slugify(card['name'])}"
    result = {}
    selected = [(own, characteristics_template(card), "card"),
                *((f"{own}.{suffix}", template_id, subject) for suffix, template_id, subject in found.templates)]
    for case_id, template_id, subject in selected:
        path = index.get(template_id)
        raw = path.read_text(encoding="utf-8") if path is not None else ""
        if not templates.is_template(raw):
            continue
        declared = templates.parse(raw)
        if declared.subject != subject:
            raise ValueError(f"{template_id} names subject @{declared.subject}; its class places @{subject}")
        bindings = bind(found, card, template_id, declared.parameters, raw, subject)
        instance = templates.Instance(case_id, card["name"], (f"set:{set_code}", INSTANCE_TAG), bindings)
        raw_check = path.with_suffix(".check").read_text(encoding="utf-8")
        _, mtg, check = generated[case_id]
        expected = mtg.replace(json.dumps([f"set:{set_code}", GENERATED_TAG]),
                               json.dumps([f"set:{set_code}", INSTANCE_TAG]), 1)
        if (templates.expand_input(raw, instance) != expected
                or templates.expand_check(raw_check, raw, instance) != check):
            raise ValueError(f"{template_id} as an instance of {card['name']} differs from its derived case")
        result[case_id] = {"template": template_id, "bindings": bindings}
    return result


def _listed_instances(root: Path):
    """(set code, support record path, record, derived instances or the error deriving them) per record that
    lists instances."""
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    import card_support
    index = foundation_cases(root)
    with card_set.shared_support_records():
        for directory in sorted((root / "fixtures/card-support").iterdir()):
            if not (directory / "collection.json").is_file():
                continue
            context = card_set.set_context(directory.name, root)
            records = [record for record in card_set.set_records(context) if record.get("instances")]
            if not records:
                continue
            rows = {json.loads(line)["oracle_id"]: json.loads(line)
                    for line in context.candidates.read_text(encoding="utf-8").splitlines() if line.strip()}
            for record in records:
                card = rows.get(record["oracle_id"])
                path = card_support.shard_path(record["oracle_id"], context.cards)
                try:
                    if card is None or card["name"] != record["name"]:
                        raise ValueError("its candidate row is missing or renamed")
                    derived = instances(root, directory.name, card, index=index)
                except (KeyError, ValueError) as error:
                    yield directory.name, path, record, error
                    continue
                yield directory.name, path, record, derived


def _differs(record: dict, derived: dict) -> bool:
    return any(derived.get(value["case_id"]) != {"template": value["template"], "bindings": value["bindings"]}
               for value in record["instances"])


def drifted(root: Path) -> list[str]:
    """Instances a support record lists that its card's templates no longer derive exactly.

    The staleness check over instances, as `stale` is over generated case files: a template change or a
    corrected binder that moves a card's bindings shows here (`card_class_cases.py refresh` rewrites them)."""
    problems = []
    for code, _, record, derived in _listed_instances(root):
        if isinstance(derived, Exception):
            problems.append(f"{code} {record['name']}: {derived}")
        elif _differs(record, derived):
            problems.append(f"{code} {record['name']}: listed instances differ from their derivation {derived}")
    return problems


def refresh_instances(root: Path) -> list[str]:
    """Rewrite each record's drifted instances from their current templates; refuse one that no longer derives."""
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    from card_promotion import with_instances
    changed, lost = [], []
    for code, path, record, derived in list(_listed_instances(root)):
        listed = [value["case_id"] for value in record["instances"]]
        if isinstance(derived, Exception) or any(case_id not in derived for case_id in listed):
            lost.append(f"{code} {record['name']}")
        elif _differs(record, derived):
            path.write_bytes(card_set.json_bytes(with_instances(
                record, {case_id: derived[case_id] for case_id in listed})))
            changed.append(str(path.relative_to(root)))
    if lost:
        raise ValueError("no template derives these listed instances any more: " + ", ".join(lost))
    return changed


@cache
def _catalog_rows() -> dict[str, list[dict]]:
    path = ROOT / "fixtures/cards/supported-playtest.jsonl"
    found: dict[str, list[dict]] = {}
    with path.open(encoding="utf-8") as source:
        for line in source:
            row = json.loads(line)
            found.setdefault(row["name"], []).append(row)
    return found


def _catalog_mana(values: tuple[str, ...]) -> str:
    values = [value.removeprefix("{").removesuffix("}") for value in values]
    symbols = [f"generic {value}" if value.isdecimal() else f"colored {COLORS[value]} 1" for value in values]
    return "[" + ", ".join(symbols) + "]"


def _recognized_probe_shape(row: dict) -> str:
    """Render the mutable clause of a printed subject through the class's typed parameters."""
    text = shapes.normalized(row)
    if match := re.fullmatch(r"Bushido ([1-9][0-9]*)", text):
        amount = match[1]
        return f" abilities {{ trigger source_blocks_or_becomes_blocked self_pump_until_end_of_turn {amount} {amount}; }}"
    if text == "~ attacks each combat if able.":
        return " abilities { static attacks_each_combat_if_able; }"
    for paragraph in shapes.paragraphs(row):
        matches = [unit for unit in shapes.paragraph_matches(row, paragraph) if unit]
        for unit in matches:
            params = unit.parameters
            match unit.shape.name:
                case "activated-pump":
                    cost = _catalog_mana(params.cost)
                    restriction = " once_each_turn = true;" if params.once_each_turn else ""
                    # The legacy numeric derivation needs a nonzero probe delta.
                    power = params.power_change or 1
                    toughness = params.toughness_change or 1
                    return (f" abilities {{ activated self_pump_until_end_of_turn {power}"
                            f" {toughness} {{ mana_cost = {cost};{restriction} }} }}")
                case "spell-damage-any-target":
                    return f" mana_cost = {_catalog_mana(params.cost)}; abilities {{ spell deal_damage target {params.amount}; }}"
                case "enters-gain-life":
                    return (f" mana_cost = {_catalog_mana(params.mana_cost)}; abilities {{ trigger source_enters"
                            f" effect gain_life source_controller {params.amount}; }}")
    return ""


@cache
def _catalog_shape(name: str) -> str:
    """Bounded source facts needed to validate a catalog-backed shape subject."""
    matches = _catalog_rows().get(name, [])
    if len(matches) != 1:
        return ""
    row = matches[0]
    printed = row.get("oracle_text") or ""
    if recognized := _recognized_probe_shape(row):
        return recognized
    if (row.get("type_line") == "Instant" and row.get("mana_cost") == "{W}"
            and printed == "Creatures you control get +1/+1 until end of turn."):
        return (" mana_cost = [colored white 1]; types = [instant];"
                " abilities { spell pump_until_end_of_turn 1 1 each controlled_creature; }")
    if row.get("type_line") == "Instant" and row.get("mana_cost") == "{G}":
        pumps = {"Target creature gets +3/+3 until end of turn.": "3 3",
                 "Target creature gets +1/+1 and gains trample until end of turn.": "1 1 with trample"}
        if printed in pumps:
            return (" mana_cost = [colored green 1]; types = [instant];"
                    f" abilities {{ spell pump_until_end_of_turn {pumps[printed]}; }}")
    if (name == "Charging Paladin" and row.get("power") == "2" and row.get("toughness") == "2"
            and printed == "Whenever this creature attacks, it gets +0/+3 until end of turn."):
        return "\n    abilities {\n      trigger source_attacks self_pump_until_end_of_turn 0 3;\n    }"
    if (name == "Cenote Scout" and row.get("mana_cost") == "{G}"
            and printed.startswith("When this creature enters, it explores.")):
        return " mana_cost = [colored green 1]; abilities { trigger source_enters explore; }"
    if (name == "Augury Owl" and row.get("mana_cost") == "{1}{U}"
            and printed.startswith("Flying\nWhen this creature enters, scry 3.")):
        return " mana_cost = [generic 1, colored blue 1]; abilities { trigger source_enters scry 3; }"
    if (name == "Llanowar Elves" and row.get("mana_cost") == "{G}"
            and printed == "{T}: Add {G}."):
        return " abilities { mana add green; }"
    if (name == "Short Sword" and row.get("type_line") == "Artifact — Equipment"
            and row.get("mana_cost") == "{1}"
            and printed.startswith("Equipped creature gets +1/+1.\nEquip {1}")):
        return ("\n    abilities {\n      static modify_power_toughness 1 1 where attached_creature;\n"
                "      activated equip_target_creature { mana_cost = [generic 1]; }\n    }")
    if (name == "Gladecover Scout" and row.get("mana_cost") == "{G}"
            and printed.startswith("Hexproof (This creature can't be the target")):
        return "\n    abilities {\n      keyword hexproof;\n    }"
    if (name == "Benalish Infantry" and row.get("power") == "1" and row.get("toughness") == "3"
            and printed.startswith("Banding (Any creatures with banding")):
        return " colors = [white]; types = [creature]; power = 1; toughness = 3; abilities { keyword banding; }"
    if name == "Yoked Plowbeast" and printed == "Cycling {2} ({2}, Discard this card: Draw a card.)":
        return " types = [creature]; power = 5; toughness = 5;\n    abilities {\n      activated cycling { mana_cost = [generic 2]; }\n    }"
    if (name == "Reach Through Mists" and row.get("type_line") == "Instant — Arcane"
            and row.get("mana_cost") == "{U}" and printed == "Draw a card."):
        return " mana_cost = [colored blue 1]; types = [instant]; subtypes = [arcane];\n    abilities {\n      spell controller_draw 1;\n    }"
    if (name == "Elfhame Palace" and row.get("type_line") == "Land"
            and printed == "This land enters tapped.\n{T}: Add {G} or {W}."):
        return " types = [land];\n    abilities {\n      static enters_tapped;\n    }"
    if (name == "Swiftwater Cliffs" and row.get("type_line") == "Land"
            and printed == "This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {U} or {R}."):
        return " types = [land];\n    abilities {\n      trigger source_enters effect gain_life source_controller 1;\n    }"
    if (name == "Blinding Mage" and row.get("mana_cost") == "{1}{W}"
            and printed == "{W}, {T}: Tap target creature."):
        return (" power = 1; toughness = 2;\n    abilities {\n      activated set_tapped target true card_types [creature] {"
                " mana_cost = [colored white 1]; taps_source = true; }\n    }")
    if (name == "Pincher Beetles" and row.get("mana_cost") == "{2}{G}"
            and printed.startswith("Shroud (This creature can't be the target")):
        return "\n    abilities {\n      keyword shroud;\n    }"
    if (name == "Ledev Guardian" and row.get("mana_cost") == "{3}{W}"
            and printed.startswith("Convoke (Your creatures can help cast")):
        return " mana_cost = [generic 3, colored white 1];\n    abilities {\n      keyword convoke;\n    }"
    if (name == "Nimble-Blade Khenra" and row.get("mana_cost") == "{1}{R}"
            and printed.startswith("Prowess (Whenever you cast a noncreature spell")):
        return "\n    abilities {\n      keyword prowess;\n    }"
    if (name == "Spined Basher" and row.get("mana_cost") == "{2}{B}"
            and row.get("power") == "3" and row.get("toughness") == "1"
            and printed.startswith("Morph {2}{B} (You may cast this card face down")):
        return (" name = \"Spined Basher\";\n    abilities {\n      activated morph {"
                " mana_cost = [generic 2, colored black 1]; }\n    }")
    if (name == "Flying Men" and row.get("type_line") == "Creature — Human"
            and row.get("mana_cost") == "{U}" and row.get("power") == "1"
            and row.get("toughness") == "1" and printed == "Flying"):
        return (" name = \"Class Flyer\"; types = [creature]; power = 1; toughness = 1;"
                "\n    abilities {\n      keyword flying;\n    }")
    if (name == "Wild Elephant" and row.get("type_line") == "Creature — Elephant"
            and row.get("mana_cost") == "{3}{G}" and row.get("power") == "3"
            and row.get("toughness") == "3" and printed == "Trample"):
        return (" name = \"Class Trampler\"; types = [creature]; toughness = 3;"
                "\n    abilities {\n      keyword trample;\n    }")
    trigger_defaults = {
        ("Kinsbaile Skirmisher", "When this creature enters, target creature gets +1/+1 until end of turn.", "{1}{W}"):
            "mana_cost = [generic 1, colored white 1]; abilities { trigger source_enters effect pump_until_end_of_turn 1 1 target creature; }",
        ("Feral Prowler", "When this creature dies, draw a card.", "{1}{G}"):
            "abilities { trigger source_dies effect draw_cards source_controller 1; }",
        ("Elvish Visionary", "When this creature enters, draw a card.", "{1}{G}"):
            "mana_cost = [generic 1, colored green 1]; abilities { trigger source_enters draw_cards 1; }",
        ("Sparkmage Apprentice", "When this creature enters, it deals 1 damage to any target.", "{1}{R}"):
            "mana_cost = [generic 1, colored red 1]; abilities { trigger source_enters effect deal_damage target 1; }",
        ("Lava Hounds", "Haste\nWhen this creature enters, it deals 4 damage to you.", "{2}{R}{R}"):
            "mana_cost = [generic 2, colored red 2]; abilities { trigger source_enters effect deal_damage source_controller 4; }",
        ("Fire Imp", "When this creature enters, it deals 2 damage to target creature.", "{2}{R}"):
            "mana_cost = [generic 2, colored red 1]; abilities { trigger source_enters effect deal_damage target_creature 2; }",
    }
    trigger = trigger_defaults.get((name, printed, row.get("mana_cost")))
    if trigger:
        return " " + trigger
    if (row.get("name") == "Drowned" and row.get("power") == "1" and row.get("toughness") == "1"
            and printed == "{B}: Regenerate this creature."):
        return (" power = 1; toughness = 1; abilities { activated self_regenerate"
                " { mana_cost = [colored black 1]; } }")
    if "Creature" not in row.get("type_line", ""):
        return ""
    rampage = re.match(r"^Rampage ([0-9]+)(?:\s|\(|$)", printed)
    if rampage:
        return f" abilities {{ static rampage {int(rampage.group(1))}; }}"
    abilities = {"This creature can't be blocked.": "cant_be_blocked",
                 "This creature can't block.": "cant_block",
                 "Reach\nThis creature can block only creatures with flying.": "can_block_only_flying"}
    ability = abilities.get(matches[0].get("oracle_text"))
    return f" types = [creature]; abilities {{ static {ability}; }}" if ability else ""




@cache
def _catalog_subject_base(name: str) -> tuple[list[str], list[str], int | None, int | None]:
    """Printed characteristics needed for an executable local mutation subject."""
    rows = _catalog_rows().get(name, [])
    if len(rows) != 1:
        raise ValueError(f"missing unique catalog subject {name!r}")
    row = rows[0]
    types, _, subtypes = (row.get("type_line") or "").partition(" — ")
    known = {"Artifact", "Creature", "Enchantment", "Instant", "Land", "Planeswalker", "Sorcery"}
    card_types = [word.lower() for word in types.split() if word in known]
    if not card_types:
        raise ValueError(f"unsupported catalog subject types for {name!r}")
    def integer(field):
        value = row.get(field)
        return int(value) if isinstance(value, str) and re.fullmatch(r"-?\d+", value) else None
    return card_types, subtypes.split(), integer("power"), integer("toughness")


@cache
def _catalog_keyword_subject(name: str) -> tuple[str, int, int] | None:
    """Reconstruct a keyword-only creature from the pinned catalog for synthetic mutation runs."""
    rows = _catalog_rows().get(name, [])
    if len(rows) != 1:
        return None
    row = rows[0]
    words = printed_keywords(row)
    allowed = {"changeling", "deathtouch", "defender", "double strike", "exalted", "fear", "first strike", "flash", "flying",
               "forestwalk", "haste", "horsemanship", "indestructible", "infect", "islandwalk", "lifelink",
               "legendary landwalk", "menace", "mountainwalk", "nonbasic landwalk", "reach", "shroud", "snow landwalk",
               "swampwalk", "trample", "vigilance", "wither"}
    types, _, subtypes = (row.get("type_line") or "").partition(" — ")
    card_types = types.split()
    if (not words or not set(words) <= allowed or "Creature" not in card_types
            or not set(card_types) <= {"Artifact", "Creature", "Enchantment"}
            or not re.fullmatch(r"-?\d+", str(row.get("power") or ""))
            or not re.fullmatch(r"-?\d+", str(row.get("toughness") or ""))):
        return None
    colors = {"W": "white", "U": "blue", "B": "black", "R": "red", "G": "green"}
    color_values = row.get("colors") or []
    if any(color not in colors for color in color_values):
        return None
    fields = (' name = "Class Keyword Subject"; types = [' + ', '.join(t.lower() for t in card_types) + '];'
              + (' subtypes = [' + ', '.join(json.dumps(t) for t in subtypes.split()) + '];' if subtypes else '')
              + ' colors = [' + ', '.join(colors[c] for c in color_values) + '];'
              + "\n    abilities {\n" + ''.join('      keyword ' + word.replace(' ', '_') + ';\n' for word in words)
              + '    }')
    return fields, int(row["power"]), int(row["toughness"])


def _with_probe_definition(text: str, definition: str) -> str:
    definitions = re.search(r"^definitions \{\n", text, re.M)
    if definitions:
        return text[:definitions.end()] + definition + text[definitions.end():]
    state = re.search(r"^state \{", text, re.M)
    if state is None:
        raise ValueError("class mutation needs a state block")
    return text[:state.start()] + "definitions {\n" + definition + "}\n\n" + text[state.start():]


def _concrete_subject_probe(text: str, subject: str, name: str, ability: str, toughness_adjustment: int = 0) -> str:
    """Recover the local subject used by derivation and mutation from a concrete printed witness."""
    named = f"card {json.dumps(name)} as $"
    if named not in text:
        raise ValueError(f"class proof lacks its printed subject {name}")
    types, _, power, toughness = _catalog_subject_base(name)
    text = text.replace(named, f"card @{subject} as $")
    if toughness_adjustment:
        text = re.sub(r'(card @' + re.escape(subject) + r' as \$\w+ \{) counters = \{"\+0/\+1": 1\};',
                      r'\1', text)
    type_list = ", ".join(types)
    fields = (f'  card @{subject} {{ name = "Class Template Subject"; types = [{type_list}];'
              f' power = {power}; toughness = {toughness + toughness_adjustment}; abilities {{ {ability} }} }}\n')
    return _with_probe_definition(text, fields)


def _printed_cantrip_probe(text: str, filename: str) -> str:
    """Reconstruct a class-only mutable subject from an exact printed cantrip.

    The public fixture and its checks stay unchanged. Both subject placements
    must be present so the legal and fizzling casts exercise the same card.
    """
    candidates = {
        "spell-draw-damage.mtg": (
            "Zap", "56115482-3fd4-45fb-b800-be68c5509cf2", "{2}{R}", "Zap deals 1 damage to any target.\nDraw a card.",
            "[generic 2, colored red 1]", "spell cantrip deal_damage target 1;",
        ),
        "spell-draw-pump.mtg": (
            "Aggressive Urge", "43f5a93b-0f8d-48d2-ab9d-275d44cf88b5", "{1}{G}",
            "Target creature gets +1/+1 until end of turn.\nDraw a card.",
            "[generic 1, colored green 1]", "spell cantrip pump_until_end_of_turn 1 1;",
        ),
    }
    name, identity, cost, oracle, mana, ability = candidates[filename]
    rows = _catalog_rows().get(name, [])
    if (len(rows) != 1 or rows[0].get("type_line") != "Instant"
            or rows[0].get("oracle_id") != identity or rows[0].get("mana_cost") != cost
            or rows[0].get("oracle_text") != oracle):
        raise ValueError("printed cantrip source no longer matches its exact class contract")
    for alias in ("spell", "fizzled"):
        named = f'card {json.dumps(name)} as ${alias} '
        if text.count(named) != 1:
            raise ValueError(f"printed cantrip must place exactly one {alias} subject")
        text = text.replace(named, f'card @draw_spell as ${alias} ', 1)
    definition = (f'  card @draw_spell {{ name = "Class Template Subject"; '
                  f'mana_cost = {mana}; types = [instant]; abilities {{ {ability} }} }}\n')
    return _with_probe_definition(text, definition)


def _printed_cantrip_check(check: str, filename: str) -> str:
    """Keep draw/fizzle evidence while dropping the original card's fixed effect.

    Generated class members can have a different amount and may choose a
    different target; the separately executed public proof keeps these facts.
    Refuse unexpected edits instead of silently relaxing any other assertion.
    """
    expected = {
        "spell-draw-damage.mtg": ("$target.damage = 1;",),
        "spell-draw-pump.mtg": ("$target.power = 3;", "$target.toughness = 3;"),
    }[filename]
    lines = check.splitlines(keepends=True)
    for fact in expected:
        matches = [line for line in lines if line.strip() == fact]
        if len(matches) != 1:
            raise ValueError("printed cantrip check changed its source-specific assertion")
        lines.remove(matches[0])
    return "".join(lines)


def _printed_mana_probe(text: str, filename: str) -> str:
    """Recover the exact class-only mana slot and paid witnesses from a real fixture."""
    color_names = ("white", "blue", "black", "red", "green")
    specs = {
        "tap-mana-any-color-pays-each-color.mtg": (
            "Ornithopter of Paradise", "3a940dfa-a026-4969-8981-ef90cdfbe9ef",
            "Flying\n{T}: Add one mana of any color.", 2, "creature", "mana add any_color;",
            [("consumer", "Sliver Queen", "white blue black red green")]),
        "tap-mana-choice-pays-either-color.mtg": (
            "Simic Guildgate", "e8705df9-6439-4930-91b6-229f818559af",
            "This land enters tapped.\n{T}: Add {G} or {U}.", 2, "creature", "mana add blue or green;",
            [("first_consumer", "Fugitive Wizard", "blue"), ("second_consumer", "Willow Elf", "green")]),
        "tap-mana-controller-damage.mtg": (
            "Grand Coliseum", "1cea9b82-d2e9-4758-8ec8-729fcf4bb7d7",
            "This land enters tapped.\n{T}: Add {C}.\n{T}: Add one mana of any color. This land deals 1 damage to you.",
            3, "land", "mana add any_color { taps_source = true; controller_damage = 1; }",
            list(zip((c + "_consumer" for c in color_names),
                     ("Eager Cadet", "Fugitive Wizard", "Muck Rats", "Dwarven Trader", "Willow Elf"), color_names))),
    }
    name, identity, oracle, position, kind, ability, consumers = specs[filename]
    rows = _catalog_rows().get(name, [])
    if len(rows) != 1 or rows[0].get("oracle_id") != identity or rows[0].get("oracle_text") != oracle:
        raise ValueError("printed mana source no longer matches its exact class contract")
    aliases = (["first_source", "second_source"] if len(consumers) == 2
               else [color + "_source" for color in color_names])
    for alias in aliases:
        placement = f'card {json.dumps(name)} as ${alias} '
        action = f'activate ${alias} ability printed {position} producing '
        if text.count(placement) != 1 or text.count(action) != 1:
            raise ValueError("printed mana source placement or ability position changed")
        text = text.replace(placement, f'card @source as ${alias} ', 1)
        text = text.replace(action, f'activate ${alias} ability printed 1 producing ', 1)
    stats = " power = 1; toughness = 1;" if kind == "creature" else ""
    definitions = (f'  card @source {{ name = "Class Template Subject"; types = [{kind}];'
                   f'{stats} abilities {{ {ability} }} }}\n')
    symbols = {"white": "W", "blue": "U", "black": "B", "red": "R", "green": "G"}
    for alias, consumer, colors in consumers:
        oracle_rows = _catalog_rows().get(consumer, [])
        wanted_cost = "".join("{" + symbols[color] + "}" for color in colors.split())
        if (len(oracle_rows) != 1 or oracle_rows[0].get("mana_cost") != wanted_cost
                or "Creature" not in oracle_rows[0].get("type_line", "")):
            raise ValueError("printed mana consumer no longer has the expected creature cost")
        action = f'A cast {json.dumps(consumer)} as ${alias};'
        if text.count(action) != 1:
            raise ValueError("printed mana consumer action changed")
        text = text.replace(action, f'A cast @{alias} as ${alias};', 1)
        costs = ", ".join("colored " + color + " 1" for color in colors.split())
        definitions += (f'  card @{alias} {{ name = "Class Mana Consumer {alias}";\n'
                        f'    mana_cost = [{costs}];\n    types = [creature]; power = 1; toughness = 1; }}\n')
    return _with_probe_definition(text, definitions)


def _materialize_mana_consumers(text: str, template_id: str) -> str:
    """Replace internal derivation slots with real spells of the derived costs."""
    if template_id == "foundation.mana.tap_mana_any_color_pays_each_color":
        slots = ("consumer",)
    elif template_id == "foundation.mana.tap_mana_choice_pays_either_color":
        slots = ("first_consumer", "second_consumer")
    elif template_id == "foundation.mana.tap_mana_controller_damage":
        slots = tuple(color + "_consumer" for color in ("white", "blue", "black", "red", "green"))
    else:
        return text
    from card_class_numeric import MANA_CONSUMERS
    symbol = {"white": "W", "blue": "U", "black": "B", "red": "R", "green": "G"}
    for slot in slots:
        block = re.search(
            r'(?m)^  card @' + re.escape(slot) +
            r' \{ name = "Class Mana Consumer ' + re.escape(slot) + r'";\n    mana_cost = \[(?P<cost>[^]\n]+)\];\n'
            r'    types = \[creature\]; power = 1; toughness = 1; \}', text)
        if block is None or not re.fullmatch(
                r'colored (?:white|blue|black|red|green) 1(?:, colored (?:white|blue|black|red|green) 1)*',
                block['cost']):
            raise ValueError("class mana consumer definition changed")
        costs = re.findall(r'colored (white|blue|black|red|green) 1', block['cost'])
        if slot == "consumer":
            if costs != list(symbol):
                raise ValueError("class five-color consumer cost changed")
            name, expected_cost = "Sliver Queen", "{W}{U}{B}{R}{G}"
        elif len(costs) == 1:
            name = MANA_CONSUMERS[costs[0]][0]
            expected_cost = "{" + symbol[costs[0]] + "}"
        else:
            raise ValueError("class mana consumer cost changed")
        rows = _catalog_rows().get(name, [])
        if (len(rows) != 1 or rows[0].get("mana_cost") != expected_cost
                or "Creature" not in rows[0].get("type_line", "")):
            raise ValueError("printed mana consumer unavailable or cost changed")
        action = f'A cast @{slot} as ${slot};'
        if text.count(action) != 1:
            raise ValueError("class mana consumer action changed")
        text = without_definition(text, slot).replace(action, f'A cast {json.dumps(name)} as ${slot};', 1)
    return text


CONCRETE_LANDWALK = {
    "legendary-landwalk-rejects-colorless-reach-blocker.mtg": ("Ayumi, the Last Visitor", "legendary_landwalk"),
    "nonbasic-landwalk-rejects-colorless-reach-blocker.mtg": ("Dryad Sophisticate", "nonbasic_landwalk"),
    "snow-landwalk-rejects-colorless-reach-blocker.mtg": ("Zombie Musher", "snow_landwalk"),
}


def template_text(path: Path) -> tuple[str, str]:
    """A foundation case's input and check as version 3 text: a `compliance = 4` template's standalone expansion
    with its defaults (design/compliance-templates.md), or the file as written."""
    text, check = path.read_text(encoding="utf-8"), path.with_suffix(".check").read_text(encoding="utf-8")
    sys.path.insert(0, str(ROOT / "compliance/runner"))
    from mtg_compliance import template
    if template.is_template(text):
        spec = template.parse(text)
        if (spec.default_card is not None
                and "activated self_pump_until_end_of_turn" in _catalog_shape(spec.default_card)):
            for stat in ("power", "toughness"):
                parameter = stat + "_change"
                if (spec.parameters.get(parameter) == 0
                        and re.search(r"%\{\s*" + stat + r"\s*\+\s*" + parameter + r"\s*\}", check)):
                    text = re.sub(r"(\b" + parameter + r"\s*=\s*)0(?=\s*;)", r"\g<1>1", text, count=1)
    expanded = template.expand_input(text)
    if path.name in ("spell-draw-damage.mtg", "spell-draw-pump.mtg"):
        expanded = _printed_cantrip_probe(expanded, path.name)
        check = _printed_cantrip_check(check, path.name)
    if path.name in ("tap-mana-any-color-pays-each-color.mtg", "tap-mana-choice-pays-either-color.mtg",
                     "tap-mana-controller-damage.mtg"):
        expanded = _printed_mana_probe(expanded, path.name)
    if path.name in CONCRETE_LANDWALK:
        name, keyword = CONCRETE_LANDWALK[path.name]
        expanded = _concrete_subject_probe(expanded, "walker", name, f"keyword {keyword};")
    if path.name in ("bushido-template.mtg", "bushido-cleanup-template.mtg"):
        name = "Jade Avenger"
        ability = re.search(r"abilities \{ (.*) \}", _catalog_shape(name))
        if ability is None:
            raise ValueError("Bushido probe subject must print Bushido")
        expanded = _concrete_subject_probe(expanded, "subject", name, ability[1], toughness_adjustment=1)
    # This attack proof deliberately places three copies to distinguish the active,
    # expired and idle subjects. Reconstruct a local subject for class substitution.
    if path.name == "attacks-self-pump-template.mtg":
        named = 'card "Charging Paladin" as $'
        if expanded.count(named) != 3:
            raise ValueError("attack pump template needs its three printed subjects")
        shape = _catalog_shape("Charging Paladin")
        if not shape:
            raise ValueError("attack pump template printed subject changed")
        expanded = expanded.replace(named, 'card @source as $')
        definition = ('definitions {\n  card @source { name = "Class Template Subject"; '
                      'types = [creature]; power = 2; toughness = 2;' + shape + ' }\n}\n\n')
        expanded = expanded.replace('state {', definition + 'state {', 1)
    if template.is_template(text):
        spec = template.parse(text)
        if spec.default_card is not None:
            # Keep the subject as an alias for the class generator's derivation and
            # substitution. Restrict replacement to its original placement: the
            # same named card can also occur as an unrelated helper.
            placement = re.search(r"\bcard\s+@" + re.escape(spec.subject) + r"\s+as\s+(\$[a-z][a-z0-9_]*)", text)
            alias = placement.group(1)
            named = f'card {json.dumps(spec.default_card)} as {alias}'
            if expanded.count(named) != 1:
                raise ValueError(f"catalog subject @{spec.subject} has ambiguous placement")
            expanded = expanded.replace(named, f'card @{spec.subject} as {alias}', 1)
            position = spec.parameters.get("position")
            if type(position) is int and position != 1:
                expanded = re.sub(r"(\bactivate\s+" + re.escape(alias) + r"\s+ability\s+printed\s+)"
                                  + str(position) + r"\b", r"\g<1>1", expanded)
            # An internal placeholder lets the existing class derivation and
            # materializer use the same path as an authored local subject.
            power = spec.parameters.get("power")
            toughness = spec.parameters.get("toughness")
            shape = _catalog_shape(spec.default_card)
            keyword_subject = _catalog_keyword_subject(spec.default_card) if not shape else None
            if keyword_subject is not None:
                shape, printed_power, printed_toughness = keyword_subject
                power = printed_power if power is None else power
                toughness = printed_toughness if toughness is None else toughness
            card_types, subtypes, printed_power, printed_toughness = _catalog_subject_base(spec.default_card)
            shape = re.sub(r'\bname\s*=\s*"[^"\n]*"\s*;', '', shape)
            name_field = ' name = "Class Template Subject";'
            types_field = ('' if re.search(r'\btypes\s*=', shape)
                           else ' types = [' + ', '.join(card_types) + '];')
            subtype_field = ('' if not subtypes or re.search(r'\bsubtypes\s*=', shape)
                             else ' subtypes = [' + ', '.join(json.dumps(t) for t in subtypes) + '];')
            if power is None and not re.search(r'\bpower\s*=', shape):
                power = printed_power
            if toughness is None and not re.search(r'\btoughness\s*=', shape):
                toughness = printed_toughness
            power_field = f" power = {power};" if type(power) is int else ""
            toughness_field = f" toughness = {toughness};" if type(toughness) is int else ""
            definition = (f"  card @{spec.subject} {{{name_field}{types_field}{subtype_field}{power_field}{toughness_field}"
                          f"{shape} }}\n")
            expanded = _with_probe_definition(expanded, definition)
            position = spec.parameters.get("position", 1)
            if position != 1 and " activated " in shape:
                expanded = expanded.replace(f"activate {alias} ability printed {position}",
                                            f"activate {alias} ability printed 1")
    return expanded, template.expand_check(check, text)


def foundation_cases(root: Path) -> dict[str, Path]:
    found = {}
    for path in sorted((root / "compliance/cases/foundation").rglob("*.mtg")):
        match = re.search(r'^id = "([^"]+)";', path.read_text(encoding="utf-8"), re.M)
        if match:
            found[match.group(1)] = path
    return found


def without_definition(text: str, subject: str) -> str:
    """Drop `card @subject { ... }` and an emptied `definitions { }` block."""
    start = re.search(r"^[ \t]*card @" + re.escape(subject) + r" \{", text, re.M)
    if start is None:
        raise ValueError(f"template defines no @{subject}")
    depth, index = 0, start.end() - 1
    while True:
        depth += {"{": 1, "}": -1}.get(text[index], 0)
        index += 1
        if depth == 0:
            break
    text = text[:start.start()] + text[index:].lstrip("\n")
    return re.sub(r"^definitions \{\s*\}\n+", "", text, flags=re.M)


def header(text: str, field: str, value: str) -> str:
    # A callable replacement is inserted literally. As a template, the `\u00fb` that `json.dumps` writes for
    # "Lim-Dûl's High Guard" was a bad escape that stopped every class sweep reply (2026-09-26).
    line = f"{field} = {value};"
    replaced, count = re.subn(r"^" + field + r" = .*?;$", lambda _: line, text, count=1, flags=re.M | re.S)
    if count != 1:
        raise ValueError(f"template has no {field} header")
    return replaced


def instantiate(template: str, template_id: str, subject: str, card: dict, case_id: str, set_code: str) -> str:
    text = without_definition(template, subject)
    aliases = re.findall(r"\bcard @" + re.escape(subject) + r" as (\$[a-z][a-z0-9_]*)", text)
    if not aliases or len(aliases) != len(set(aliases)) or "@" + subject in re.sub(
            r"\bcard @" + re.escape(subject) + r" as \$", "", text):
        raise ValueError(f"{template_id} must place @{subject} with distinct aliases and use it nowhere else")
    placed = f'card {json.dumps(card["name"])} as $'
    text = re.sub(r"\bcard @" + re.escape(subject) + r" as \$", lambda _: placed, text)
    text = _materialize_mana_consumers(text, template_id)
    text = header(text, "id", json.dumps(case_id))
    text = header(text, "case", json.dumps(f'{card["name"]} in the place of the generic card of {template_id}'))
    return header(text, "tags", json.dumps([f"set:{set_code}", GENERATED_TAG]))


def characteristics_template(card: dict) -> str:
    """The printed-face template the card's characteristics case is an instance of."""
    return CHARACTERISTICS_TEMPLATES["hand" if shapes.kind_of(card) == "spell" else "battlefield"]


def characteristics(card: dict, case_id: str, set_code: str, template: str) -> tuple[str, str]:
    """The card's printed face, asserted on the real card, as the printed-face template's instance renders it.
    Header pins come from a foundation case.

    A permanent is asserted on the battlefield; an instant or sorcery, which cannot be there, in its owner's
    hand. Power and toughness are asserted when the card prints whole numbers, supertypes when it prints one.
    """
    pins = {field: re.search(r"^" + field + r" = (.*?);$", template, re.M).group(1)
            for field in ("compliance", "rules", "oracle", "defaults")}
    left, _, right = (card["type_line"] or "").partition("—")
    words = left.split()
    supertypes = [word for word in words if word in ("Basic", "Legendary", "Snow", "World")]
    types = sorted(word for word in words if word not in supertypes)
    subtypes = sorted(right.split())
    if 'Changeling' in card.get('keywords', ()):
        subtypes = sorted(set(subtypes) | set((ROOT / 'crates/vizier-content-magic/src/creature_subtypes.txt').read_text().splitlines()))
    zone, expected_zone = ("hand", "A.hand") if shapes.kind_of(card) == "spell" else ("battlefield", "battlefield")
    mtg = (f'compliance = {pins["compliance"]};\nid = {json.dumps(case_id)};\n'
           f'case = {json.dumps(card["name"] + " in the place of the generic card of " + characteristics_template(card))};\n'
           f'rules = {pins["rules"]};\noracle = {pins["oracle"]};\ndefaults = {pins["defaults"]};\n'
           f'tags = {json.dumps([f"set:{set_code}", GENERATED_TAG])};\n'
           f'covers = {json.dumps(list(CHARACTERISTIC_RULES))};\n\n'
           f'state {{\n  card {json.dumps(card["name"])} as $card {{\n'
           f'    owner = A; controller = A; zone = {zone};\n  }}\n}}\n\nactions {{ A pass priority; }}\n')
    colors = ", ".join(sorted(COLORS[letter] for letter in card.get("colors") or []))
    stats = all(re.fullmatch(r"-?\d+", str(card.get(key) or "")) for key in ("power", "toughness"))
    check = (f"legal;\n$card.zone = {expected_zone};\n$card.colors = [{colors}];\n"
             + (f"$card.supertypes = {json.dumps(sorted(supertypes))};\n" if supertypes else "")
             + f"$card.card_types = {json.dumps(types)};\n$card.subtypes = {json.dumps(subtypes)};\n"
             + (f'$card.power = {int(card["power"])};\n$card.toughness = {int(card["toughness"])};\n' if stats else "")
             + "stack.objects = [];\n")
    return mtg, check


def cases(root: Path, set_code: str, card: dict,
          index: dict[str, Path] | None = None) -> dict[str, tuple[str, str, str]] | None:
    """{case id: (file stem, .mtg text, .check text)} for a covered card, else None. `index` is
    `foundation_cases(root)` when the caller already read it."""
    found = coverage(card, root / "policy/proven-features.json")
    if found is None:
        return None
    index = foundation_cases(root) if index is None else index
    slug = slugify(card["name"])
    own = f"set.{set_code}.{slug}"
    anchor = template_text(index[CREATURE_PROOF])[0]
    result = {own: (slug, *characteristics(card, own, set_code, anchor))}
    for suffix, template_id, subject in found.templates:
        path = index[template_id]
        case_id = f"{own}.{suffix}"
        template, check = derived(found, card, template_id, subject, *template_text(path))
        result[case_id] = (f"{slug}.{suffix}",
                           instantiate(template, template_id, subject, card, case_id, set_code), check)
    return result


def promotion(card: dict, generated: dict, *, root: Path = ROOT) -> str:
    """The `card_promotion.py --promote` argument: the record this card's cases earn."""
    found = coverage(card, root / "policy/proven-features.json")
    proofs = proof_ids(found)
    return f'{card["oracle_id"]}=' + ",".join([*proofs, *sorted(generated)])


def pending(root: Path, set_code: str) -> list[dict]:
    """Compiled, unverified cards of the set that a class covers and that have no case of their own yet."""
    return pending_sets(root, [set_code])[set_code]


def pending_sets(root: Path, set_codes: list[str]) -> dict[str, list[dict]]:
    """pending() for many sets under one compilation and one foundation proof.

    Proving each set separately compiled and executed the foundations once per
    set: about two minutes a set, seven hours for the 210-set corpus. A reprint
    is one Oracle card, so each identity is proved once and every set that
    prints it gets the same decision.
    """
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    selected = {}
    with card_set.shared_support_records():
        for set_code in set_codes:
            selected[set_code] = _class_candidates(root, card_set, set_code)
    from card_class_admission import oracle_cards
    unique = oracle_cards([card for cards in selected.values() for card in cards])
    typed = admission(root, unique)
    return {
        set_code: sorted((card for card in cards if typed[card["oracle_id"]]), key=lambda card: card["name"])
        for set_code, cards in selected.items()
    }


def _class_candidates(root: Path, card_set, set_code: str) -> list[dict]:
    context = card_set.set_context(set_code, root)
    rows = {}
    for line in context.candidates.read_text(encoding="utf-8").splitlines():
        if line.strip():
            row = json.loads(line)
            rows[row["oracle_id"]] = row
    _, records = card_set.load_support(context)
    directory = root / "compliance/cases/sets" / set_code
    selected = []
    for record in records:
        card = rows.get(record["oracle_id"])
        if (card is None or record["import_status"] != "compiled" or record["verification_status"] != "pending"
                or coverage(card, root / "policy/proven-features.json") is None):
            continue
        own = directory / f"{slugify(card['name'])}.mtg"
        if own.exists() and GENERATED_TAG not in own.read_text(encoding="utf-8"):
            continue  # somebody wrote this card's case by hand
        selected.append(card)
    return selected


def write(root: Path, set_code: str, cards: list[dict]) -> list[str]:
    typed = admission(root, cards)
    rejected = [card["name"] for card in cards if not typed[card["oracle_id"]]]
    if rejected:
        raise ValueError("cards outside compiled template/rendering coverage or current foundation proof: "
                         + ", ".join(rejected))
    return _write_admitted(root, set_code, cards)


def _write_admitted(root: Path, set_code: str, cards: list[dict]) -> list[str]:
    """Write inside the operation that just admitted this batch; no saved proof input."""
    directory = root / "compliance/cases/sets" / set_code
    if cards:
        directory.mkdir(parents=True, exist_ok=True)  # a newly imported set has no cases yet
    promotions = []
    index = foundation_cases(root) if cards else {}
    for card in cards:
        generated = cases(root, set_code, card, index)
        derived = instances(root, set_code, card, generated, index)
        for case_id, (stem, mtg, check) in generated.items():
            if case_id not in derived:
                (directory / f"{stem}.mtg").write_text(mtg, encoding="utf-8")
                (directory / f"{stem}.check").write_text(check, encoding="utf-8")
        if derived:
            write_instances(root, set_code, card["oracle_id"], derived)
        promotions.append(promotion(card, generated, root=root))
    return promotions


def write_instances(root: Path, set_code: str, oracle_id: str, values: dict[str, dict]) -> None:
    """List `values` in the card's support record; promotion then cites them like its case files."""
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    import card_support
    context = card_set.set_context(set_code, root)
    from card_promotion import with_instances
    path = card_support.shard_path(oracle_id, context.cards)
    record = with_instances(json.loads(path.read_text(encoding="utf-8")), values)
    card_support.validate_record(record, path, context.cards)
    path.write_bytes(card_set.json_bytes(record))


def seed(root: Path, set_code: str) -> list[str]:
    """Add the set's verified generated cards to the supported source, which selects what a set's pack publishes.

    Publication builds a set's evidence from the members of this file and refuses a verified card without
    evidence, so a newly verified card has to be listed before `update-publication-artifacts.sh` can run.
    """
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    context = card_set.set_context(set_code, root)
    path = root / "fixtures/cards/supported-playtest.jsonl"
    members = {json.loads(line)["oracle_id"]: line for line in path.read_text(encoding="utf-8").splitlines() if line}
    rows = {json.loads(line)["oracle_id"]: json.loads(line)
            for line in context.candidates.read_text(encoding="utf-8").splitlines() if line.strip()}
    _, records = card_set.load_support(context)
    directory = root / "compliance/cases/sets" / set_code
    added = []
    for record in records:
        own = directory / f"{slugify(record['name'])}.mtg"
        own_id = f"set.{set_code}.{slugify(record['name'])}"
        # A class-generated card's characteristics case is a generated file or, once converted, an instance.
        generated = ((own.exists() and GENERATED_TAG in own.read_text(encoding="utf-8"))
                     or any(value["case_id"] == own_id for value in record.get("instances", ())))
        if record["verification_status"] == "verified" and record["oracle_id"] not in members and generated:
            members[record["oracle_id"]] = json.dumps(rows[record["oracle_id"]], ensure_ascii=False,
                                                      separators=(",", ":"))
            added.append(record["name"])
    path.write_text("".join(members[key] + "\n" for key in sorted(members)), encoding="utf-8")
    return added


def _generated(root: Path):
    """Each committed generated case with what its template makes of it now (None when nothing covers it)."""
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    index = foundation_cases(root)
    for directory in sorted((root / "compliance/cases/sets").iterdir()):
        tagged = [path for path in sorted(directory.glob("*.mtg")) if GENERATED_TAG in path.read_text(encoding="utf-8")]
        if not tagged:
            continue
        context = card_set.set_context(directory.name, root)
        rows = {slugify(json.loads(line)["name"]): json.loads(line)
                for line in context.candidates.read_text(encoding="utf-8").splitlines() if line.strip()}
        expected = {}
        for slug in {path.stem.split(".")[0] for path in tagged}:
            generated = cases(root, directory.name, rows[slug], index) if slug in rows else None
            for stem, mtg, check in (generated or {}).values():
                expected[stem] = (mtg, check)
        for path in tagged:
            yield path, expected.get(path.stem)


def stale(root: Path) -> list[str]:
    """Generated cases missing current template behavior or using an outdated action trace.

    Card-specific checks may assert more than the template. Those assertions
    remain useful when a shared template changes.
    """
    return [str(path.relative_to(root)) for path, want in _generated(root)
            if want is None or path.read_text(encoding="utf-8") != want[0]
            or _missing_check_lines(path.with_suffix(".check").read_text(encoding="utf-8"), want[1])]


def _missing_check_lines(actual: str, template: str) -> list[str]:
    """Return template assertions absent from a committed check, including duplicates."""
    # Older reach cases pin both creatures' survival after a legal block.
    # This is a card-specific witness for Reach even though the generic
    # template now pins combat completion to allow deathtouch blockers.
    if (template == "legal;\ncombat.present = false;\n"
            and {"legal;", "$flyer.zone = battlefield;", "$reacher.zone = battlefield;"}
            <= set(actual.splitlines())):
        return []
    return list((Counter(template.splitlines()) - Counter(actual.splitlines())).elements())


def refresh(root: Path) -> list[str]:
    """Rewrite each stale generated case from its current template; refuse one no template covers any more.

    A template change (a corrected expectation, a new numeric derivation) changes the cases generated from it
    without changing their identities. Keep extra card-specific assertions while adding new template assertions.
    The refreshed cases are ordinary committed set cases: the corpus run of the gate executes them like any other.
    """
    changed, lost = [], []
    for path, want in list(_generated(root)):
        if want is None:
            lost.append(str(path.relative_to(root)))
            continue
        check_path = path.with_suffix(".check")
        actual_check = check_path.read_text(encoding="utf-8")
        missing = _missing_check_lines(actual_check, want[1])
        if path.read_text(encoding="utf-8") != want[0] or missing:
            path.write_text(want[0], encoding="utf-8")
            if missing:
                check_path.write_text(actual_check.rstrip("\n") + "\n" + "\n".join(missing) + "\n",
                                      encoding="utf-8")
            changed.append(str(path.relative_to(root)))
    if lost:
        raise ValueError("no template covers these generated cases any more: " + ", ".join(lost))
    return changed


def template_cases(root: Path, set_code: str, card: dict) -> dict[str, tuple[str, str, str, str]]:
    """{case id: (set, stem, .mtg, .check)} for a card's template cases, without its characteristics case."""
    generated = cases(root, set_code, card) or {}
    own = f"set.{set_code}.{slugify(card['name'])}"
    return {case_id: (set_code, *value) for case_id, value in generated.items() if case_id != own}


def candidate(root: Path, set_code: str, name: str) -> dict:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import card_set
    path = card_set.set_context(set_code, root).candidates
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    found = [row for row in rows if row["name"] == name]
    if len(found) != 1:
        raise ValueError(f"{set_code} has no single candidate named {name}")
    return found[0]


def mutation_command(root: Path, keywords: list[str], cards: list[str], pairs: list[str] = (),
                     composed: bool = False) -> int:
    policy = root / "policy/proven-features.json"
    names = {word.lower() for word in keywords} if keywords else None
    selected = mutation.templates(policy, names)
    if not selected:
        raise ValueError("no registered template serves " + ", ".join(keywords))  # a keyword or a shape name
    compatible = mutation.compatibilities(policy, names)
    runs = []
    for spec in pairs:
        host, _, guest = spec.partition(":")
        runs.extend(mutation.named_pairs(policy, host.strip().lower(), guest.strip().lower()))
    if composed:
        # Each claim becomes a pair: the same passing run, and its composed mutant, which must fail.
        runs.extend(mutation.Pair(claim.template, claim.keyword) for claim in compatible)
        compatible = []
    generated = {}
    for spec in cards:
        set_code, _, name = spec.partition(":")
        card = candidate(root, set_code, name)
        rendered = template_cases(root, set_code, card)
        if not rendered:
            raise ValueError(f"{spec} is outside every class template")
        generated.update(rendered)
        runs.extend(coverage(card, policy).pairs)
    verdicts = mutation.execute(root, foundation_proof._build_adapter(root), selected, generated,
                                compatible=compatible, pairs=runs)
    for kind in ("templates", "mutants", "compatibilities", "pairs", "generated"):
        for case_id, problem in verdicts[kind].items():
            detail = verdicts["evidence"].get(case_id) if kind == "mutants" and not problem else None
            print(f"{kind.rstrip('s').replace('ie', 'y')}\t{case_id}\t{problem or 'ok'}" + (f"\t{detail}" if detail else ""))
    problems = mutation.problems(verdicts)
    for problem in problems:
        print(problem, file=sys.stderr)
    return int(bool(problems))


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("plan", "write", "seed"):
        command = commands.add_parser(name)
        command.add_argument("sets", nargs="+")
        if name != "seed":
            command.add_argument("--except", dest="excluded", action="append", default=[], metavar="CARD_NAME",
                                 help="leave a card to the staged packet that already owns it")
    commands.add_parser("check")
    commands.add_parser("refresh", help="rewrite stale generated cases from their current templates")
    commands.add_parser("admit", help="execute one bounded accepted-base admission request from stdin")
    mutations = commands.add_parser("mutations", help="run each template as written, without its keyword and "
                                                       "with each keyword it claims compatible")
    mutations.add_argument("keywords", nargs="*",
                           help="printed keywords or shape names to check (default: every template)")
    mutations.add_argument("--card", action="append", default=[], metavar="SET:NAME",
                           help="also run this card's generated template cases, which must pass, and its pairs")
    mutations.add_argument("--pair", action="append", default=[], metavar="HOST:GUEST",
                           help="also run each template of HOST (a keyword or shape) with GUEST (a keyword or "
                                "shape) on its subject, which must pass, and its composed mutant, which must fail")
    mutations.add_argument("--composed", action="store_true",
                           help="run the selected compatibility claims as pairs, adding each composed mutant")
    options = parser.parse_args(arguments)
    if options.command == "admit":
        from card_class_admission import serve
        return serve(ROOT)
    if options.command == "mutations":
        return mutation_command(ROOT, options.keywords, options.card, options.pair, options.composed)
    if options.command == "refresh":
        for path in [*refresh(ROOT), *refresh_instances(ROOT)]:
            print(f"refreshed {path}")
        return 0
    if options.command == "check":
        problems = stale(ROOT)
        for path in problems:
            print(f"stale generated class case: {path}; run scripts/card_class_cases.py refresh", file=sys.stderr)
        drift = drifted(ROOT)
        for problem in drift:
            print(f"drifted template instance: {problem}", file=sys.stderr)
        return int(bool(problems or drift))
    # Admit all requested sets against the committed base before writing any
    # generated file. Our first set's output must not dirty the next set's base.
    operation_source = release_binding.source(ROOT) if options.command != "seed" else None
    planned = {} if options.command == "seed" else {
        set_code: [card for card in cards if card["name"] not in options.excluded]
        for set_code, cards in pending_sets(ROOT, list(options.sets)).items()
    }
    if operation_source is not None and release_binding.source(ROOT) != operation_source:
        raise ValueError("class command source changed while admitting sets")
    for set_code in options.sets:
        if options.command == "seed":
            for name in seed(ROOT, set_code):
                print(f"{set_code}\tlisted for publication\t{name}")
            continue
        cards = planned[set_code]
        if options.command == "plan":
            for card in cards:
                print(f"{set_code}\t{coverage(card).kind}\t{card['name']}\t{card.get('oracle_text') or '-'}")
        else:
            # pending() has just performed this batch's compilation and proof.
            # Do not build and execute the same foundations twice in one command.
            for value in _write_admitted(ROOT, set_code, cards):
                print(f"--promote {value}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
