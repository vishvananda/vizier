"""Registered foundation references and pending-card dependency ranking.

`status: parsed` in a set audit means the Oracle text compiled into IR. It does not mean the engine executes
what it compiled, nor that the rules-text renderer can render it back. The harvest lane read `parsed` as "this
card is free" and on 2026-09-21 three supposedly free packets had to change the engine: eight cards whose
landwalk or protection the compiler accepted and `compiler_permanent_condition.rs` did not implement, five
storage lands that entered untapped until `game/actions.rs` learned otherwise, and eight whose triggers did not
render.

The registry links features to foundation case IDs. `proven` checks that a list
is nonempty; it does not check execution evidence or its engine binding. `ready`
checks registered printed features, not complete behavior or template coverage.
Each entry also declares whether a class template expresses the family
(`template`, validated by `template_classification`). An unbuilt entry may
carry a `hold`, the owner's one-line reason not to plan the family yet
(`planning_hold`): the planner gives it no foundation packet and its cards wait.
Ranking joins audited source to support status and counts pending Oracle IDs;
it does not grant admission or establish that a template can cover a consumer.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
from enum import Enum
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
POLICY = ROOT / 'policy/proven-features.json'
MAX_BYTES = 1024 * 1024
REMINDER = re.compile(r'\([^)]*\)')
ORDINARY_COST = re.compile(r'(\{(?:[0-9]+|W|U|B|R|G)\})*')
_CACHE: dict = {}


class SubjectRole(Enum):
    ATTACKER = 'attacker'
    BLOCKER = 'blocker'
    REJECTED_ATTACKER = 'rejected-attacker'
    # A shape template's subject: the source of the ability the case activates, on the battlefield.
    SOURCE = 'source'
    # The case casts the subject rather than fighting with it (flash); whether it may attack is beside the point.
    SPELL = 'spell'


@dataclass(frozen=True)
class SubjectContract:
    role: SubjectRole
    excluded_keywords: frozenset[str] = frozenset()
    maximum_power: int | None = None
    minimum_power: int | None = None
    maximum_toughness: int | None = None
    # Every other printed keyword a subject may carry. A template whose case another keyword could decide (a
    # second evasion that also rejects the block, a way to survive the damage the case deals) is valid only for
    # the keywords its author checked, so an unlisted keyword refuses the subject: a keyword whose template
    # lands later stays out of this case until someone adds it here.
    compatible_keywords: frozenset[str] | None = None
    # Composition (`composition_fields`): whether the row may host another unit of the card, each pair admitted
    # by execution, and the shapes its author knows decide its case.
    composition: str | None = None
    excluded_shapes: frozenset[str] = frozenset()

    @property
    def composes(self) -> bool:
        return self.composition == COMPOSITION

    def accepts(self, keywords: frozenset[str], power: int, toughness: int,
                own: frozenset[str] = frozenset(), mana_cost: str | None = None) -> bool:
        # The class compiler separately verifies a constant-stat creature with
        # no behavior beyond these intrinsic keywords. These are applicability
        # requirements for that bounded subject, not general combat legality.
        if toughness <= 0 or self.excluded_keywords & keywords:
            return False
        # A cast subject is paid from the case's fixture pool of the five colors, which pays only a cost of
        # generic and single-color symbols: the adapter refuses to choose a hybrid or Phyrexian payment, and
        # the pool holds no colorless mana.
        if self.role == SubjectRole.SPELL and ORDINARY_COST.fullmatch(mana_cost or '') is None:
            return False
        if self.maximum_power is not None and power > self.maximum_power:
            return False
        if self.minimum_power is not None and power < self.minimum_power:
            return False
        if self.maximum_toughness is not None and toughness > self.maximum_toughness:
            return False
        if self.compatible_keywords is not None and not keywords - own <= self.compatible_keywords:
            return False
        if self.role == SubjectRole.ATTACKER and 'defender' in keywords:
            return False
        if self.role == SubjectRole.REJECTED_ATTACKER and 'defender' not in keywords:
            return False
        return True


@dataclass(frozen=True)
class CaseTemplate:
    case_id: str
    subject: str
    contract: SubjectContract
    rampage_blockers: int | None = None
    # The printed keywords of the feature this case proves; empty means all of them (landwalk has one case per
    # land type).
    for_keywords: frozenset[str] = frozenset()
    # The player whose life the case asserts after the subject's combat damage; the generated case derives
    # that assertion from the real card's power (card_class_numeric.player_damage_check).
    player_damage: str | None = None
    # The player whose life the case asserts after the subject's lifelink gain, its controller; the generated
    # case derives that assertion from the real card's power (card_class_numeric.life_gain_check).
    life_gain: str | None = None
    # The feature's printed keywords this case proves: for_keywords, or all of the feature's.
    keywords: frozenset[str] = frozenset()
    # The whole-text shape this case proves (card_class_shapes), for a shape entry; None for a keyword's.
    shape: str | None = None
    # The option of the shape's ability the mutant removes instead of the ability (a restriction template).
    mutation: str | None = None
    # The binding of the shape's word this template serves (`each_opponent` for enters-damage), when the
    # shape's templates differ by it; None serves every card of the shape.
    variant: str | None = None

    def serves(self, keyword: str) -> bool:
        return not self.for_keywords or keyword in self.for_keywords

    @property
    def composes(self) -> bool:
        """Whether the row may host the card's other units, each pair admitted by execution."""
        return self.contract.composes

    def accepts(self, printed: frozenset[str], power: int, toughness: int, mana_cost: str | None = None) -> bool:
        """Whether a subject printing `printed` fits the contract; the case's own keyword is always compatible."""
        return self.contract.accepts(printed, power, toughness, self.keywords, mana_cost)


BOUNDS = ('maximum_power', 'minimum_power', 'maximum_toughness')


# Template composition (design/card-template-composition.md). `"composition": "executed"` on a row's subject
# contract says the row may host the card's other units: its author checked that it asserts only its own unit's
# outcome, and each pair a card needs is admitted by running it (`card_class_mutation.Pair`), not by a list.
# `excluded_shapes` names shapes its author knows decide the case, with the reason in the entry's `comment`; an
# excluded pair needs no run and admits nothing. A row without the field stays whole-text only.
COMPOSITION = 'executed'
COMPOSITION_KEYS = ('composition', 'excluded_shapes')
SHAPE_NAME = re.compile(r'[a-z][a-z0-9-]*')


def composition_fields(value: dict) -> tuple[str | None, frozenset[str]]:
    """The contract's validated `composition` and `excluded_shapes`; a contract may omit both."""
    composition, excluded = value.get('composition'), value.get('excluded_shapes', [])
    if 'composition' in value and composition != COMPOSITION:
        raise ValueError(f'a template subject contract declares "composition": "{COMPOSITION}" or nothing')
    if (not isinstance(excluded, list) or len(set(excluded)) != len(excluded)
            or any(not isinstance(name, str) or SHAPE_NAME.fullmatch(name) is None for name in excluded)):
        raise ValueError('excluded_shapes is a list of distinct shape names')
    if excluded and composition != COMPOSITION:
        raise ValueError('excluded_shapes refuses pairs of a row that composes; declare "composition" first')
    return composition, frozenset(excluded)


def subject_contract(value: dict) -> SubjectContract:
    if (not isinstance(value, dict)
            or not set(value) <= {'role', 'excluded_keywords', 'compatible_keywords', *BOUNDS, *COMPOSITION_KEYS}
            or any(not isinstance(value.get(key, []), list)
                   or any(not isinstance(word, str) or not word or word != word.lower() for word in value.get(key, []))
                   for key in ('excluded_keywords', 'compatible_keywords'))
            or any(key in value and (type(value[key]) is not int or not -(2**63) <= value[key] < 2**63)
                   for key in BOUNDS)
            or set(value.get('excluded_keywords', [])) & set(value.get('compatible_keywords', []))):
        raise ValueError('invalid template subject contract')
    try:
        role = SubjectRole(value.get('role'))
    except ValueError as error:
        raise ValueError('unknown template subject role') from error
    compatible = value.get('compatible_keywords')
    composition, excluded_shapes = composition_fields(value)
    return SubjectContract(role, frozenset(value.get('excluded_keywords', [])), value.get('maximum_power'),
                           value.get('minimum_power'), value.get('maximum_toughness'),
                           None if compatible is None else frozenset(compatible), composition, excluded_shapes)


ROW_KEYS = {'case', 'subject', 'subject_contract', 'rampage_blockers', 'for_keywords', 'player_damage',
            'life_gain', 'mutation', 'variant'}
ENTRY_TEMPLATE_KEYS = ('subject', 'subject_contract', 'alternatives', 'rampage_blockers', 'for_keywords',
                       'player_damage', 'life_gain', 'mutation', 'variant')
# Keyword-template fields a shape template's row cannot carry.
SHAPE_ONLY_KEYS = ('for_keywords', 'rampage_blockers', 'player_damage', 'life_gain')


def live_set_proof_ids(root: Path) -> frozenset[str]:
    """Index authored set evidence separately from substitutable templates.

    Executability and committed-source binding remain the proof runner's job.
    """
    result = set()
    for path in (root / "compliance/cases/sets").glob("*/*.mtg"):
        code = path.parent.name
        if re.fullmatch(r"[A-Z0-9]{3}", code) is None or not path.with_suffix(".check").is_file():
            continue
        text = path.read_text(encoding="utf-8")
        match = re.search(r'^id = "([^"]+)";', text, re.M)
        tags = re.search(r'^tags = (\[[^;]*\]);', text, re.M)
        if not match or not tags:
            continue
        try:
            labels = json.loads(tags.group(1))
        except (TypeError, ValueError):
            continue
        if (isinstance(labels, list) and all(isinstance(label, str) for label in labels)
                and f"set:{code}" in labels
                and not {"class:generated", "class:instance"}.intersection(labels)
                and match.group(1) == f"set.{code}.{path.stem}"):
            result.add(match.group(1))
    return frozenset(result)


def entry_templates(entry: dict) -> tuple[CaseTemplate, ...]:
    if not entry.get('substitutable'):
        if any(key in entry for key in ENTRY_TEMPLATE_KEYS):
            raise ValueError('non-substitutable feature cannot declare a template')
        return ()
    shape = entry.get('shape')
    if not entry['proof'] or not (entry.get('keywords') or shape):
        raise ValueError('substitutable feature needs proof cases and keywords or a shape')
    alternatives = entry.get('alternatives', [])
    if not isinstance(alternatives, list):
        raise ValueError('template alternatives must be a list')
    rows = [{'case': entry['proof'][0], 'subject': entry.get('subject'),
             'subject_contract': entry.get('subject_contract'),
             **{key: entry[key] for key in (*SHAPE_ONLY_KEYS, 'mutation', 'variant') if key in entry}},
            *alternatives]
    printed = {word.lower() for word in entry.get('keywords') or ()}
    result, seen = [], set()
    for row in rows:
        if (not isinstance(row, dict) or not {'case', 'subject', 'subject_contract'} <= set(row)
                or not set(row) <= ROW_KEYS
                or row.get('case') not in entry['proof'] or row['case'] in seen
                or not isinstance(row.get('subject'), str)
                or re.fullmatch(r'[a-z][a-z0-9_]*', row['subject']) is None):
            raise ValueError('template needs a unique linked proof case and subject')
        blockers = row.get('rampage_blockers')
        contract = subject_contract(row['subject_contract'])
        if ('rampage_blockers' in row and
                (type(blockers) is not int or blockers not in (1, 2, 3)
                 or entry['name'] != 'rampage' or entry['keywords'] != ['Rampage']
                 or contract.role != SubjectRole.ATTACKER)):
            raise ValueError('numeric Rampage template requires one to three blockers and an attacker')
        serves = row.get('for_keywords', [])
        if (not isinstance(serves, list) or ('for_keywords' in row and not serves)
                or any(not isinstance(word, str) or word not in printed for word in serves)):
            raise ValueError('template keywords must name keywords the feature prints')
        damage, gain = row.get('player_damage'), row.get('life_gain')
        # Each life derivation follows the attacking subject's power once, so it needs a positive minimum
        # power; a case derives one player's life, so a row declares at most one of them.
        derived = (('player_damage' in row) + ('life_gain' in row) + ('rampage_blockers' in row) > 1
                   or (('player_damage' in row or 'life_gain' in row)
                       and (contract.role != SubjectRole.ATTACKER
                            or contract.minimum_power is None or contract.minimum_power < 1)))
        if derived or ('player_damage' in row and damage != 'B'):
            raise ValueError("a player-damage template has attacker B's defender and a positive minimum power")
        if 'life_gain' in row and gain != 'A':
            raise ValueError("a life-gain template asserts attacker A's own life and a positive minimum power")
        mutation = row.get('mutation')
        if 'mutation' in row and (shape is None or not isinstance(mutation, str)
                                  or re.fullmatch(r'[a-z][a-z0-9_]*', mutation) is None):
            raise ValueError('a mutation names the option of a shape template that its mutant removes')
        variant = row.get('variant')
        if 'variant' in row and (shape is None or not isinstance(variant, str)
                                 or re.fullmatch(r'[a-z][a-z0-9_]*', variant) is None):
            raise ValueError("a variant names the binding of a shape's word that its template serves")
        if shape is not None and (any(key in row for key in SHAPE_ONLY_KEYS) or contract.role != SubjectRole.SOURCE):
            raise ValueError("a shape template's subject is the ability's source, with no keyword or combat fields")
        if shape is None and contract.role == SubjectRole.SOURCE:
            raise ValueError('a keyword template cannot use the source role')
        if shape is not None and shape in contract.excluded_shapes:
            raise ValueError("a shape template's own shape is its unit, not a pair it excludes")
        result.append(CaseTemplate(row['case'], row['subject'], contract, blockers, frozenset(serves), damage,
                                   gain, frozenset(serves) or frozenset(printed), shape, mutation, variant))
        seen.add(row['case'])
    return tuple(result)


# Whether a family foundation must add a class template (`card_agent_foundation_template`): `keyword` for a
# keyword a creature prints alone, `shape` for a whole-text shape (`card_class_shapes`), `none` for anything
# else, with the reason in `template_reason`. The decision is the entry's own, so a foundation that adds or
# splits a family classifies it in the same edit. An entry without the field comes from a registry older
# than it; the foundation gate refuses such a family unless trusted tooling classifies it.
TEMPLATE_KINDS = ('keyword', 'shape', 'none')
MAX_TEMPLATE_REASON = 240


def template_classification(entry: dict) -> None:
    """Refuse a malformed `template` or `template_reason` on one entry; an entry may omit both."""
    kind, reason = entry.get('template'), entry.get('template_reason')
    if 'template' not in entry:
        if 'template_reason' in entry:
            raise ValueError(f"{entry['name']}: template_reason explains \"template\": \"none\"")
        return
    if kind not in TEMPLATE_KINDS:
        raise ValueError(f"{entry['name']}: template must be one of {', '.join(TEMPLATE_KINDS)}")
    if kind == 'none':
        if (not isinstance(reason, str) or not reason.strip() or reason != reason.strip() or '\n' in reason
                or len(reason) > MAX_TEMPLATE_REASON):
            raise ValueError(f"{entry['name']}: \"template\": \"none\" needs a template_reason of one line and "
                             f'at most {MAX_TEMPLATE_REASON} characters saying why no class template expresses it')
        if entry.get('substitutable'):
            raise ValueError(f"{entry['name']}: a substitutable entry declares its template kind, not none")
    elif 'template_reason' in entry:
        raise ValueError(f"{entry['name']}: template_reason explains \"template\": \"none\" only")
    if kind == 'shape' and not entry.get('shape'):
        raise ValueError(f"{entry['name']}: \"template\": \"shape\" needs the registered shape the entry names "
                         '("shape")')
    if kind == 'keyword' and not entry.get('keywords'):
        raise ValueError(f"{entry['name']}: \"template\": \"keyword\" needs the keywords the entry names")
    if entry.get('shape') and kind != 'shape':
        raise ValueError(f"{entry['name']}: an entry that names a shape is classified \"template\": \"shape\"")


# An owner's decision not to plan a family yet, with its one-line reason: `"hold": "planeswalkers are not
# implemented; ..."`. The planner gives a held family no foundation packet, makes no card that needs it an
# exemplar or a consumer, and reports those cards as waiting on the hold
# (`card_agent_optimistic_capability.foundations`). A hold is about an unbuilt rule, so proof ends it: an entry
# with proof cannot carry one, and whoever builds the family removes the hold in the same registry edit.
MAX_HOLD = 240


def planning_hold(entry: dict) -> None:
    """Refuse a malformed `hold`, or one on a family with proof; an entry may omit it."""
    if 'hold' not in entry:
        return
    reason = entry['hold']
    if (not isinstance(reason, str) or not reason.strip() or reason != reason.strip() or '\n' in reason
            or len(reason) > MAX_HOLD):
        raise ValueError(f"{entry['name']}: hold needs a reason of one line and at most {MAX_HOLD} characters "
                         'saying why the family is not planned yet')
    if entry['proof']:
        raise ValueError(f"{entry['name']}: a hold keeps an unbuilt family out of planning; a family with proof "
                         'is built, so remove its hold')


def holds_of(entries) -> dict[str, str]:
    """Held family name -> the reason it is not planned yet."""
    return {entry['name']: entry['hold'] for entry in entries if 'hold' in entry}


def held(path: Path | None = None) -> dict[str, str]:
    return holds_of(features(path))


def decode(value: dict, *, inherited: dict | None = None) -> tuple[dict, ...]:
    """Validate a registry from a file or an immutable accepted-base archive.

    `inherited` is the raw registry of the base a candidate was built on. An entry identical to the base's
    entry of the same name was not the candidate's to write, so a rule added after that base (a boundary that
    moves a version constant must list version-migration) does not refuse it there: frozen foundation
    candidates on older bases carried hybrid-mana's pre-rule boundaries and every one was refused at the
    handoff (batch 8c662ecb, 2026-09-27). An entry the candidate adds or changes meets every rule, and the
    merged tree, on the current base, is decoded without `inherited`.
    """
    if (not isinstance(value, dict) or value.get('schema') != 2
            or not isinstance(value.get('features'), list) or not value['features']):
        raise ValueError('proven feature policy needs a schema 2 feature list')
    base = ({item['name']: item for item in inherited['features'] if isinstance(item, dict) and 'name' in item}
            if isinstance(inherited, dict) and isinstance(inherited.get('features'), list) else {})
    names = set()
    for entry in value['features']:
        if (not isinstance(entry, dict) or not set(entry) - set(DISCOVERY_KEYS) <= {'name', 'description', 'keywords',
                                                              'text_patterns', 'proof', 'subject',
                                                              'substitutable', 'comment', 'subject_contract',
                                                              'alternatives', 'rampage_blockers',
                                                              'for_keywords', 'player_damage', 'life_gain',
                                                              'shape', 'mutation', 'variant', 'template',
                                                              'template_reason', 'hold'}
                or not isinstance(entry.get('name'), str) or not entry['name'] or entry['name'] in names
                or not isinstance(entry.get('description'), str) or not entry['description']
                or not isinstance(entry.get('proof'), list)
                or any(not isinstance(case, str) or not case for case in entry['proof'])
                or type(entry.get('substitutable', False)) is not bool
                or not (entry.get('keywords') or entry.get('text_patterns') or entry.get('shape')
                        or any(entry.get(key) for key in MATCHERS))
                or any(not isinstance(item, str) or not item
                       for item in (entry.get('keywords') or []) + (entry.get('text_patterns') or []))
                # A shape entry is named by its shape and matched by the class generator's pattern, never by
                # keywords. A scheduling family whose text a shape expresses (enters-gain-life) keeps its text
                # patterns on the same entry: they mark the cards that wait on it, the shape generates the
                # cases once the family is proven.
                or ('shape' in entry and (entry['shape'] != entry['name']
                                          or re.fullmatch(r'[a-z][a-z0-9-]*', entry['shape']) is None
                                          or entry.get('keywords')))):
            raise ValueError('invalid proven feature entry: ' + str(entry))
        template_classification(entry)
        planning_hold(entry)
        entry_templates(entry)
        discovery_fields(entry, inherited=base.get(entry['name']) == entry)
        names.add(entry['name'])
    return tuple(value['features'])


# Matchers beyond printed keywords and text patterns. `layouts` names Scryfall layouts (`transform`, `saga`,
# `modal_dfc`), for a card whose layout the compiler refuses as a whole: a job's card carries no layout, so the
# planner reads it from the card's `unsupported_layout` blocker. `card_types` names card types as printed
# (`Planeswalker`), matched on the type line before its dash. `cost_symbols` names classes of mana symbol in any
# face's mana cost (`COST_CLASSES`): `hybrid` ({G/W}), `generic-hybrid` ({2/W}) and `phyrexian` ({W/P}); a
# hybrid Phyrexian symbol ({G/W/P}) is both hybrid and phyrexian. An entry the planner discovered from shared
# compiler gaps (`card_agent_gap_discovery`) says so in `discovered`: the day and how many pending cards had
# the gap. It is provenance only; the entry is registered, proved and templated like any other.
#
# `boundaries` lists the serialized boundaries (`card_agent_contract.SERIALIZED_BOUNDARIES`) a family's
# foundation must change, such as the public state schema and checkpoint codec for a new kind of mana cost. The
# planner copies them into the foundation's `claims.serialized_boundaries` and grants the format files
# (`card_agent_foundation_authority.FORMAT_PATHS`) such a change edits. A boundary that moves a version constant
# (policy/serialized-boundaries.json) is listed with `version-migration`, which owns the compatibility ledgers.
MATCHERS = ('layouts', 'card_types', 'cost_symbols')
DISCOVERY_KEYS = (*MATCHERS, 'discovered', 'boundaries')
LAYOUT = re.compile(r'[a-z][a-z0-9_]*')
CARD_TYPE = re.compile(r'[A-Z][a-z]+')
COST_CLASSES = ('hybrid', 'generic-hybrid', 'phyrexian')
COST_CLASS = re.compile('|'.join(COST_CLASSES))
DAY = re.compile(r'[0-9]{4}-[0-9]{2}-[0-9]{2}')
EXAMPLES = {'layouts': 'transform', 'card_types': 'Planeswalker', 'cost_symbols': 'hybrid'}


def discovery_fields(entry: dict, *, inherited: bool = False) -> None:
    """Refuse a malformed `layouts`, `card_types`, `cost_symbols`, `boundaries` or `discovered` on one entry;
    an entry may omit them.

    `inherited` marks an entry a candidate carries unchanged from its own base: the version-migration rule
    (2026-09-27) is then the base's business, not the candidate's (see `decode`).
    """
    from card_agent_contract import SERIALIZED_BOUNDARIES
    for key, form in (('layouts', LAYOUT), ('card_types', CARD_TYPE), ('cost_symbols', COST_CLASS)):
        if key in entry and (not isinstance(entry[key], list) or not entry[key]
                             or len(set(entry[key])) != len(entry[key])
                             or any(not isinstance(item, str) or form.fullmatch(item) is None
                                    for item in entry[key])):
            raise ValueError(f"{entry['name']}: {key} is a nonempty list of distinct names like {EXAMPLES[key]}")
    boundaries = entry.get('boundaries')
    if 'boundaries' in entry and (not isinstance(boundaries, list) or not boundaries
                                  or boundaries != sorted(set(boundaries))
                                  or any(item not in SERIALIZED_BOUNDARIES for item in boundaries)):
        raise ValueError(f"{entry['name']}: boundaries is a sorted list of distinct serialized boundaries: "
                         + ', '.join(sorted(SERIALIZED_BOUNDARIES)))
    if boundaries and 'version-migration' not in boundaries and not inherited:
        # A boundary whose change moves a version constant needs the compatibility ledgers, which
        # `version-migration` owns (policy/serialized-boundaries.json), so its foundation claims both.
        from card_agent_serialized_admission import table
        versioned = [name for name in boundaries if table()[name]['versions']]
        if versioned:
            raise ValueError(f"{entry['name']}: {', '.join(versioned)} moves a version constant, so boundaries "
                             "must also list version-migration, which owns the compatibility ledgers")
    found = entry.get('discovered')
    if 'discovered' in entry and (not isinstance(found, dict) or set(found) != {'at', 'cards'}
                                  or not isinstance(found['at'], str) or DAY.fullmatch(found['at']) is None
                                  or type(found['cards']) is not int or found['cards'] < 1):
        raise ValueError(f"{entry['name']}: discovered records the day (YYYY-MM-DD) and the pending card count")


COST_SYMBOL = re.compile(r'\{([^}]+)\}')


def cost_classes(card: dict) -> frozenset[str]:
    """The `COST_CLASSES` of the mana symbols a card's costs print, every face's (a job's card joins them).

    That is its mana cost and the costs in its rules text without reminder text: Harried Artisan's
    "{3}{W/P}: Transform this creature." needs Phyrexian payment as much as a {W/P} mana cost does, and
    reading only the mana cost made it a transform foundation's exemplar (corpus-fnd-97da0aef, 2026-09-26).
    """
    faces = [face for face in card.get('card_faces') or () if isinstance(face, dict)]
    costs = [str(card.get('mana_cost') or '')] + [str(face.get('mana_cost') or '') for face in faces]
    costs += [REMINDER.sub(' ', str(value.get('oracle_text') or '')) for value in [card, *faces]]
    found = set()
    for symbol in COST_SYMBOL.findall(' '.join(costs).upper()):
        parts = symbol.split('/')
        if len(parts) < 2:
            continue
        if parts[-1] == 'P':
            found.add('phyrexian')
            parts = parts[:-1]
        if len(parts) == 2:
            found.add('generic-hybrid' if parts[0].isdigit() else 'hybrid')
    return frozenset(found)


def card_type_words(card: dict) -> frozenset[str]:
    """The card types and supertypes a type line prints, before its dash, as written (`Planeswalker`)."""
    line = str(card.get('type_line') or '')
    return frozenset(word for face in line.split('//') for word in face.split('\u2014')[0].split())


def feature_index(entries):
    return tuple((item['name'], frozenset(word.lower() for word in item.get('keywords') or ()),
                  tuple(pattern.lower() for pattern in item.get('text_patterns') or ()),
                  frozenset(item.get('layouts') or ()), frozenset(item.get('card_types') or ()),
                  frozenset(item.get('cost_symbols') or ()))
                 for item in entries)


def features(path: Path | None = None, *, fresh: bool = False) -> tuple[dict, ...]:
    """The registry, validated and cached by file identity."""
    path = path or POLICY
    # The policy ships beside these scripts, so a missing file is a broken tree, not an empty registry: say so
    # rather than quietly proving nothing (which would drop every keyword out of the class lane).
    stat = path.stat()
    key = (str(path), stat.st_mtime_ns, stat.st_size)
    if fresh or _CACHE.get('key') != key:
        if stat.st_size > MAX_BYTES or path.is_symlink():
            raise ValueError('proven feature policy must be a bounded regular file')
        entries = decode(json.loads(path.read_text(encoding='utf-8')))
        _CACHE.clear()
        # `named` runs over every card in the catalog, several times each, so the lowercasing every entry
        # needs is done once here rather than once per card.
        _CACHE.update(key=key, features=entries, index=feature_index(entries))
    return _CACHE['features']


def proven(path: Path | None = None) -> frozenset[str]:
    return frozenset(entry['name'] for entry in features(path) if entry['proof'])


def substitutable(path: Path | None = None) -> dict[str, tuple[CaseTemplate, ...]]:
    """Printed keyword -> ordered templates with explicit subject requirements.

    These references require fresh execution before admission. The first case
    remains the feature's primary witness when a consumer needs an alternative.
    A template limited to some of the feature's keywords serves only those.
    """
    return templates_of(features(path))


def templates_of(entries) -> dict[str, tuple[CaseTemplate, ...]]:
    found = {}
    for entry in entries:
        if entry['proof'] and entry.get('substitutable') and not entry.get('shape'):
            templates = entry_templates(entry)
            for keyword in entry['keywords']:
                serving = tuple(template for template in templates if template.serves(keyword.lower()))
                if serving:
                    found[keyword.lower()] = serving
    return found


def shape_templates(path: Path | None = None) -> dict[str, tuple[CaseTemplate, ...]]:
    """Shape name -> its templates: the effect template first, then restriction templates with a `mutation`."""
    return {entry['shape']: entry_templates(entry) for entry in features(path)
            if entry['proof'] and entry.get('substitutable') and entry.get('shape')}


def described(path: Path | None = None) -> dict[str, str]:
    """Feature name -> how a packet contract should name the rule it needs."""
    return {entry['name']: entry['description'] for entry in features(path)}


def named(card: dict, path: Path | None = None) -> frozenset[str]:
    """Every registered feature this card names, by its printed keywords and its text."""
    features(path)
    return named_in(card, _CACHE['index'])


def named_in(card: dict, index) -> frozenset[str]:
    """Discover stable scheduling families; a reference is not execution proof.

    A card is named by a printed keyword, a text pattern in its Oracle text without reminder text, its
    Scryfall `layout`, a card type on its type line (`card_types`, matched as whole words before the dash), or
    a class of mana symbol in its mana cost (`cost_symbols`).
    """
    keywords = {str(value).lower() for value in card.get('keywords') or []}
    text = types = costs = None
    found = set()
    for name, words, patterns, layouts, card_types, cost_symbols in index:
        if keywords & words or layouts and card.get('layout') in layouts:
            found.add(name)
        elif card_types and (types := card_type_words(card) if types is None else types) & card_types:
            found.add(name)
        elif cost_symbols and (costs := cost_classes(card) if costs is None else costs) & cost_symbols:
            found.add(name)
        elif patterns:
            if text is None:   # reminder text describes a keyword, it does not give the card one
                text = REMINDER.sub(' ', str(card.get('oracle_text') or '')).lower()
            if any(pattern in text for pattern in patterns):
                found.add(name)
    return frozenset(found)


WORD = re.compile(r"[a-z0-9']+")


class FeatureMatcher:
    """`named_in` over one index, answered from lookups: planning asks it of every card with hundreds of
    families. A text pattern is tried only on cards printing its rarest whole word."""

    def __init__(self, index):
        self.keywords, self.layouts, self.types, self.costs = {}, {}, {}, {}
        self.patterns = []
        for name, words, patterns, layouts, card_types, cost_symbols in index:
            for table, keys in ((self.keywords, words), (self.layouts, layouts), (self.types, card_types),
                                (self.costs, cost_symbols)):
                for key in keys:
                    table.setdefault(key, set()).add(name)
            for pattern in patterns:
                inner = [match.group(0) for match in WORD.finditer(pattern)
                         if match.start() > 0 and match.end() < len(pattern)]
                self.patterns.append((name, pattern, max(inner, key=len) if inner else None))

    def named(self, card: dict) -> frozenset[str]:
        found = set()
        for value in card.get('keywords') or []:
            found.update(self.keywords.get(str(value).lower(), ()))
        found.update(self.layouts.get(card.get('layout'), ()))
        if self.types:
            for word in card_type_words(card):
                found.update(self.types.get(word, ()))
        if self.costs:
            for symbol in cost_classes(card):
                found.update(self.costs.get(symbol, ()))
        if self.patterns:
            text = REMINDER.sub(' ', str(card.get('oracle_text') or '')).lower()
            words = set(WORD.findall(text))
            found.update(name for name, pattern, word in self.patterns
                         if name not in found and (word is None or word in words) and pattern in text)
        return frozenset(found)


def unproven(card: dict, path: Path | None = None) -> frozenset[str]:
    """The registered features this card names that nothing has proved yet."""
    return named(card, path) - proven(path)


def ready(card: dict, path: Path | None = None) -> bool:
    """Whether every feature this card names is proven. It says nothing about features nobody has registered."""
    return not unproven(card, path)


def audited(root: Path) -> list[tuple[str, dict]]:
    """Audited cards with their current support status, as (set code, card)."""
    found = []
    for directory in sorted(path for path in (root / 'fixtures/cards/sets').iterdir() if path.is_dir()):
        cards = {}
        for line in (directory / 'candidates.jsonl').read_text(encoding='utf-8').splitlines():
            if not line.strip():
                continue   # an empty set (BIG, BOT, G18) is one blank line
            card = json.loads(line)
            cards[card['oracle_id']] = card
        for row in json.loads((directory / 'audit.json').read_text(encoding='utf-8'))['cards']:
            card = cards.get(row['oracle_id'])
            if card is not None:
                oid = card['oracle_id']
                support = root / 'fixtures/card-support' / directory.name / 'cards' / oid[:2] / (oid + '.json')
                status = None
                if support.is_file():
                    record = json.loads(support.read_text(encoding='utf-8'))
                    if record.get('oracle_id') != oid:
                        raise ValueError('support shard names another Oracle ID: ' + str(support))
                    status = record.get('verification_status')
                found.append((directory.name, {**card, 'audit_status': row['status'],
                                               'audit_blockers': row.get('blockers') or [],
                                               'verification_status': status}))
    return found


def unlocks(root: Path, path: Path | None = None) -> list[dict]:
    """Rank registered dependencies of distinct pending Oracle IDs.

    These counts do not establish template applicability, rendering or admission.
    A verified Oracle in another set is revalidation work, not a new consumer.
    Missing support records cannot establish pending status.
    """
    from card_agent_global import load_verified_support

    audited_cards = audited(root)
    verified = set()
    support_root = root / 'fixtures/card-support'
    for directory in sorted(support_root.glob('*')):
        if directory.is_dir():
            verified.update(load_verified_support(support_root, directory.name)[0])
    pending: dict[str, dict] = {}
    for code, card in audited_cards:
        oid = card['oracle_id']
        if (oid in verified or card['verification_status'] != 'pending'
                or card['audit_status'] != 'parsed' or card['audit_blockers']):
            continue
        candidate = pending.setdefault(oid, {'oracle_id': oid, 'name': card['name'],
                                             'sets': set(), 'missing': set()})
        candidate['sets'].add(code)
        candidate['missing'].update(unproven(card, path))
    alone: dict[str, list[dict]] = {}
    paired: dict[tuple, list[dict]] = {}
    for candidate in pending.values():
        missing = candidate.pop('missing')
        candidate['sets'] = sorted(candidate['sets'])
        if len(missing) == 1:
            alone.setdefault(next(iter(missing)), []).append(candidate)
        elif missing:
            paired.setdefault(tuple(sorted(missing)), []).append(candidate)
    describes = described(path)
    holds = held(path)
    ranked = []
    for name in sorted(set(alone) | {feature for group in paired for feature in group}):
        cards = alone.get(name, [])
        paired_cards = [card for group, values in paired.items() if name in group for card in values]
        with_others = sorted({other for group in paired for other in group if name in group} - {name})
        ranked.append({'feature': name, 'description': describes[name], 'hold': holds.get(name),
                       'pending_single_feature': len(cards),
                       'also_waiting_on': with_others,
                       'pending_multi_feature': len(paired_cards),
                       'oracle_ids': sorted(card['oracle_id'] for card in cards),
                       'paired_oracle_ids': sorted(card['oracle_id'] for card in paired_cards),
                       'witnesses': sorted(cards or paired_cards, key=lambda card: card['oracle_id'])[:4],
                       'sets': sorted({code for card in cards + paired_cards for code in card['sets']})})
    return sorted(ranked, key=lambda value: (-value['pending_single_feature'], value['feature']))


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('command', choices=('rank', 'show'))
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--policy', type=Path, default=None)
    parser.add_argument('--json', action='store_true')
    value = parser.parse_args(arguments)
    if value.command == 'show':
        rows = [{'feature': entry['name'], 'proven': bool(entry['proof']), 'hold': entry.get('hold'),
                 'substitutable': bool(entry.get('substitutable')), 'proof': entry['proof']}
                for entry in features(value.policy)]
        if value.json:
            print(json.dumps(rows, indent=2))
        else:
            for row in rows:
                mark = 'proven' if row['proven'] else 'held' if row['hold'] else '-'
                print(f"{row['feature']:<20} {mark:<8} {'generates cases' if row['substitutable'] else ''}")
        return 0
    ranked = unlocks(value.root, value.policy)
    if value.json:
        print(json.dumps(ranked, indent=2))
        return 0
    print(f"{'feature':<20} {'pending':>7} {'+paired':>8}  witnesses")
    for row in ranked:
        witnesses = ', '.join(f"{card['name']} ({'/'.join(card['sets'])})" for card in row['witnesses'][:3])
        print(f"{row['feature']:<20} {row['pending_single_feature']:>7} {row['pending_multi_feature']:>8}  {witnesses}")
        if row['hold']:
            print(f"{'':<20} held, not planned: {row['hold']}")
    print(f"\n{sum(row['pending_single_feature'] for row in ranked)} distinct pending Oracle IDs wait on one registered feature.")
    print('Dependency counts only; template coverage, rendering and fresh proof still require validation.')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
