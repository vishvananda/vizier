"""Shape templates for triggered families: one enters or dies trigger as a paragraph.

Five scheduling families in `policy/proven-features.json` are triggered abilities with a fixed effect, each
the whole text of dozens of pending creatures: enters-gain-life (`When ~ enters, you gain N life.`),
enters-draw and dies-draw (`draw a card`), enters-pump-target (`target creature gets +P/+T until end of
turn`) and enters-damage (`it deals N damage to any target | target creature | each opponent | you`). Each is
a shape here (`card_class_shapes`): its pattern binds the amount, the change or the recipient; a paragraph
with a second sentence or a condition is outside it. The subject is a creature: the survey of
2026-09-24 found every whole-card match a creature printing "this creature", and the class, the
characteristics case and the class compiler take creature subjects, so the land, artifact and Aura wordings
the families' text patterns also name need their own template scenarios. Fixed life gain on a land has its
own played-from-hand template, `land-enters-gain-life`, composing with tapped entry and mana production.

**Unproven families.** A shape's registry entry is its family's: the entry keeps the text patterns that
mark the cards waiting on the family and names the shape, with `proof: []` until the family's foundation
lands. Nothing generates a case before then: `shape_class` selects a template only from
`proven_features.shape_templates`, which lists proven entries; the mutation check runs the same list; and
the class compiler's report is required to carry a shape's field only once its family is proven. The
foundation packet that builds the family registers `proof`, `substitutable`, the template's `subject` and
its `source` contract (and for enters-damage one row per recipient it proves, each with its `variant`), adds
the class compiler's decoder for the compiled ability, and its `check` then runs the template as written, its
mutant and each exemplar's generated case (`card_agent_foundation_template`).

**Composition** (design/card-template-composition.md, stage B). Each row's contract also declares
`"composition": "executed"` from the registration on, so a creature printing the trigger beside templated
keywords and other shapes (`Flying` and `When ~ enters, draw a card.`) is composed the moment the family's
foundation lands; the foundation's check runs the pairs the pending composed cards need. A trigger unit needs
nothing else of its own: its derivation reads its template and the real card's cost, never an `ability
printed N`, and a trigger's target is its event's one choice (`choice 0`), because two triggered units on one
event are refused (`Shape.event`). A trigger guest fires in a pair run whenever the host's scenario makes its
event happen (a cast subject enters, a destroyed one dies), so a host that does not script its trigger or
asserts what it changes refuses the pair, and its row names the shape in `excluded_shapes` with the reason.

**The generic subject's ability.** Each shape names the case-language statement its template's generic
subject prints, so the mutant can remove it and the derivation can read its numbers:

    trigger source_enters effect gain_life source_controller N;
    trigger source_enters draw_cards 1;
    trigger source_dies effect draw_cards source_controller 1;
    trigger source_enters effect pump_until_end_of_turn P T target creature;
    trigger source_enters effect deal_damage RECIPIENT N;   (target | target_creature | each_opponent |
                                                             source_controller)

These follow the corpus's existing spellings (`gain_life source_controller`, `deal_damage target`,
`pump_until_end_of_turn P T`), but `vizier-compliance` parses none of them yet: the foundation that builds a
family adds its spelling to the case language with the rule, or amends the spelling here with its tests.

**The generated case.** An enters template holds its generic subject in hand and casts it from a stated
pool equal to its printed cost; the derivation rewrites the pool to the real card's cost, as the activated
shapes do, and the trigger resolves on the real card. A dies template holds the subject on the battlefield
and destroys it. The derivation then moves the one assertion the amount decides from the generic subject's
number to the real card's: player A's life for gain-life, the target's two stats for pump-target, the
recipient's life or the target creature's damage for enters-damage; draw templates read no number and keep
their check (the drawn library card's zone and `cards_drawn` are the template's). Trigger targets are chosen
as the corpus chooses them, `A choose for $subject choice 0 = $target;`.
"""
from __future__ import annotations

from dataclasses import dataclass, replace
import re
import sys

from mtg_compliance.check_format import deserialize_check, serialize_check
from mtg_compliance.messages import CompareOperator, ComparePredicate, ExpectedResult, FactKind, TypedValue
from mtg_compliance.syntax import parse_document

import card_class_shapes as shapes
from card_class_numeric import POOL, POOL_ENTRY

I64_MIN, I64_MAX = shapes.I64_MIN, shapes.I64_MAX
AMOUNT = r'(?P<amount>[1-9][0-9]*)'
# The printed recipient of enters-damage, the registry `variant` naming it, and the case language's recipient
# operand of `deal_damage` (`target` is the corpus's any-target spelling, `source_controller` is "you").
RECIPIENTS = {'any target': 'any_target', 'target creature': 'target_creature', 'each opponent': 'each_opponent',
              'you': 'you'}
RECIPIENT_OPERANDS = {'any_target': 'target', 'target_creature': 'target_creature', 'each_opponent': 'each_opponent',
                      'you': 'source_controller'}


def _validate_creature(power: int, toughness: int, name: str) -> None:
    if type(power) is not int or type(toughness) is not int:
        raise ValueError(f'invalid {name} subject')
    if not I64_MIN <= power <= I64_MAX or not 1 <= toughness <= I64_MAX:
        raise ValueError(f'{name} subject needs signed 64-bit stats and a positive toughness')


def _validate_cost(cost: tuple[str, ...], name: str) -> None:
    """The cast subject's printed cost: the case states the pool that pays it."""
    if (not isinstance(cost, tuple) or not cost
            or any(not isinstance(symbol, str) or shapes.SYMBOL.fullmatch(symbol) is None for symbol in cost)
            or sum(shapes.pool(cost).values()) > shapes.MAX_PIPS):
        raise ValueError(f'{name} mana cost must be one to sixteen generic or single-color mana symbols')


def _validate_amount(amount: int, name: str) -> None:
    if type(amount) is not int or not 1 <= amount <= I64_MAX:
        raise ValueError(f'{name} amount must be a positive 64-bit integer')


@dataclass(frozen=True)
class EntersGainLifeParameters:
    """`When ~ enters, you gain N life.`, with the subject's printed stats and cost."""
    power: int
    toughness: int
    mana_cost: tuple[str, ...]
    amount: int

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'enters-gain-life')
        _validate_cost(self.mana_cost, 'enters-gain-life')
        _validate_amount(self.amount, 'enters-gain-life')

    def pool(self) -> dict[str, int]:
        return shapes.pool(self.mana_cost)

    def compiled(self) -> dict:
        """The class compiler's `enters_gain_life` report for a card printing exactly these parameters."""
        return {'amount': self.amount}


@dataclass(frozen=True)
class LandEntersGainLifeParameters:
    """A land played from hand gains its controller the printed fixed amount."""
    amount: int

    def __post_init__(self):
        _validate_amount(self.amount, 'land-enters-gain-life')

    def compiled(self) -> dict:
        return {'amount': self.amount}


def land_gain_life_parameters(card: dict, match: re.Match) -> LandEntersGainLifeParameters:
    return LandEntersGainLifeParameters(int(match['amount']))


@dataclass(frozen=True)
class EntersDrawParameters:
    """`When ~ enters, draw a card.`, with the subject's printed stats and cost."""
    power: int
    toughness: int
    mana_cost: tuple[str, ...]

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'enters-draw')
        _validate_cost(self.mana_cost, 'enters-draw')

    def pool(self) -> dict[str, int]:
        return shapes.pool(self.mana_cost)

    def compiled(self) -> dict:
        return {'count': 1}


@dataclass(frozen=True)
class EntersExploreParameters:
    """Explore has no printed number; only the casting pool varies."""
    power: int
    toughness: int
    mana_cost: tuple[str, ...]

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'enters-explore')
        _validate_cost(self.mana_cost, 'enters-explore')

    def pool(self) -> dict[str, int]:
        return shapes.pool(self.mana_cost)

    def compiled(self) -> dict:
        return {}


def enters_explore_parameters(card: dict, match: re.Match) -> EntersExploreParameters:
    return EntersExploreParameters(*_stats(card), _cost(card))


def enters_explore_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Keep the explored card's destination and counter assertions, deriving the casting pool."""
    document, alias, operands, fields = _subject(template, subject, 'hand', ENTERS_EXPLORE.ability)
    if operands:
        raise ValueError('enters-explore takes no operands')
    _cast(document, alias)
    expected = _legal(check, 'enters-explore')
    if any(isinstance(predicate, ComparePredicate) and predicate.fact.subject == alias[1:]
           and predicate.fact.kind == FactKind.CHARACTERISTICS_POWER for predicate in expected.final_assertions):
        # The land branch must leave both stats unchanged: absent counters have no observation fact.
        for kind, generic, real in zip(
                (FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS),
                _placed_stats(document, alias), (parameters.power, parameters.toughness)):
            check = _moved(_legal(check, 'enters-explore'),
                           lambda predicate: predicate.fact.subject == alias[1:] and predicate.fact.kind == kind,
                           generic, real, 'enters-explore', 'unchanged land-branch stat')
    else:
        _no_subject_stats(expected, alias, 'enters-explore')
    return _cast_from_pool(template, fields, parameters), check


@dataclass(frozen=True)
class DiesDrawParameters:
    """`When ~ dies, draw a card.`, with the subject's printed stats; the case destroys it on the battlefield."""
    power: int
    toughness: int

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'dies-draw')

    def compiled(self) -> dict:
        return {'count': 1}


@dataclass(frozen=True)
class EntersScryParameters:
    """Entry scry, including a short library when the printed count exceeds three."""
    power: int
    toughness: int
    mana_cost: tuple[str, ...]
    amount: int

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'enters-scry')
        _validate_cost(self.mana_cost, 'enters-scry')
        if type(self.amount) is not int or not 1 <= self.amount <= 1024:
            raise ValueError('enters-scry amount must fit the bounded library action')

    def pool(self) -> dict[str, int]:
        return shapes.pool(self.mana_cost)

    def compiled(self) -> dict:
        return {'amount': self.amount}

    def library_order(self) -> tuple[str, ...]:
        library = ('third', 'second', 'first')
        selected = library[-min(self.amount, len(library))]
        if self.amount >= len(library):
            return (selected, 'first', 'second')
        return (selected, *(alias for alias in library if alias != selected))


@dataclass(frozen=True)
class EntersPumpTargetParameters:
    """`When ~ enters, target creature gets +P/+T until end of turn.`, with the subject's stats and cost."""
    power: int
    toughness: int
    mana_cost: tuple[str, ...]
    power_change: int
    toughness_change: int

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'enters-pump-target')
        _validate_cost(self.mana_cost, 'enters-pump-target')
        changes = (self.power_change, self.toughness_change)
        if any(type(change) is not int or not 0 <= change <= I64_MAX for change in changes) or not any(changes):
            raise ValueError('enters-pump-target change must be +P/+T with a positive part')

    def pool(self) -> dict[str, int]:
        return shapes.pool(self.mana_cost)

    def compiled(self) -> dict:
        return {'power': self.power_change, 'toughness': self.toughness_change}


@dataclass(frozen=True)
class BushidoParameters:
    """A positive intrinsic bonus, observable on both sides of a block and after cleanup."""
    power: int
    toughness: int
    amount: int

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'bushido')
        _validate_amount(self.amount, 'bushido')
        if not I64_MIN <= self.power + self.amount < 1000000 or self.toughness + self.amount > I64_MAX:
            raise ValueError('bushido template needs observable stats within checked arithmetic')

    def compiled(self) -> dict:
        return {'amount': self.amount}


def bushido_parameters(card: dict, match: re.Match) -> BushidoParameters:
    return BushidoParameters(*_stats(card), int(match['amount']))


@dataclass(frozen=True)
class AttacksSelfPumpParameters:
    """A signed self-pump observed after resolution and again after cleanup."""
    power: int
    toughness: int
    power_change: int
    toughness_change: int

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'attacks-self-pump')
        changes = (self.power_change, self.toughness_change)
        if any(type(value) is not int or not I64_MIN <= value <= I64_MAX for value in changes) or not any(changes):
            raise ValueError('attacks-self-pump needs a nonzero signed 64-bit change')
        if (not I64_MIN <= self.power + self.power_change < 1000000
                or not 1 <= self.toughness + self.toughness_change <= I64_MAX):
            raise ValueError('attacks-self-pump must leave its subject and defending player alive, with stats in range')

    def compiled(self) -> dict:
        return {'power': self.power_change, 'toughness': self.toughness_change}


def attacks_self_pump_parameters(card: dict, match: re.Match) -> AttacksSelfPumpParameters:
    return AttacksSelfPumpParameters(*_stats(card), int(match['power']), int(match['toughness']))


@dataclass(frozen=True)
class EntersDamageParameters:
    """`When ~ enters, it deals N damage to RECIPIENT.`, with the subject's stats and cost."""
    power: int
    toughness: int
    mana_cost: tuple[str, ...]
    amount: int
    recipient: str   # a RECIPIENTS value

    def __post_init__(self):
        _validate_creature(self.power, self.toughness, 'enters-damage')
        _validate_cost(self.mana_cost, 'enters-damage')
        _validate_amount(self.amount, 'enters-damage')
        if self.recipient not in RECIPIENT_OPERANDS:
            raise ValueError('enters-damage recipient must be any target, target creature, each opponent or you')

    def pool(self) -> dict[str, int]:
        return shapes.pool(self.mana_cost)

    def compiled(self) -> dict:
        return {'amount': self.amount, 'recipient': self.recipient}


def _stats(card: dict) -> tuple[int, int]:
    """The card's printed power and toughness as whole numbers; a `*`, a missing stat or a land is refused."""
    values = tuple(str(card.get(key) if card.get(key) is not None else '') for key in ('power', 'toughness'))
    if any(re.fullmatch(r'-?[0-9]+', value) is None for value in values):
        raise ValueError('a triggered shape subject is a creature with whole-number stats')
    return int(values[0]), int(values[1])


def _cost(card: dict) -> tuple[str, ...]:
    """The card's printed mana cost as symbols; anything but generic and single-color symbols is refused."""
    cost = card.get('mana_cost') or ''
    if re.fullmatch(r'(?:\{(?:[0-9]+|[WUBRG])\})+', cost) is None:
        raise ValueError('a cast subject needs a printed cost of generic and single-color mana symbols')
    return tuple(shapes.SYMBOL.findall(cost))


def gain_life_parameters(card: dict, match: re.Match) -> EntersGainLifeParameters:
    return EntersGainLifeParameters(*_stats(card), _cost(card), int(match['amount']))


def enters_draw_parameters(card: dict, match: re.Match) -> EntersDrawParameters:
    return EntersDrawParameters(*_stats(card), _cost(card))


def enters_scry_parameters(card: dict, match: re.Match) -> EntersScryParameters:
    return EntersScryParameters(*_stats(card), _cost(card), int(match['amount']))


def dies_draw_parameters(card: dict, match: re.Match) -> DiesDrawParameters:
    return DiesDrawParameters(*_stats(card))


def pump_target_parameters(card: dict, match: re.Match) -> EntersPumpTargetParameters:
    return EntersPumpTargetParameters(*_stats(card), _cost(card), int(match['power']), int(match['toughness']))


def damage_parameters(card: dict, match: re.Match) -> EntersDamageParameters:
    return EntersDamageParameters(*_stats(card), _cost(card), int(match['amount']), RECIPIENTS[match['recipient']])


# --- Template reading: the generic subject, its placement, the cast, the pool and the chosen target ---------


def _head(statement) -> tuple:
    return tuple(token.value for token in statement.head)


def _block(statements, head: tuple):
    found = [statement for statement in statements if _head(statement) == head]
    if len(found) != 1 or found[0].children is None:
        raise ValueError('trigger template needs one ' + ' '.join(head) + ' block')
    return found[0].children


def _subject(template: str, subject: str, zone: str, ability: str):
    """(document, alias, ability operands, subject fields) for a generic subject printing only `ability`.

    The subject prints one `trigger ABILITY ...` statement without a body, is placed once with a runtime
    alias, and starts in `zone` (the hand of an enters template, the battlefield of a dies template).
    """
    document = parse_document(template, 'input')
    fields = _block(_block(document.statements, ('definitions',)), ('card', '@' + subject))
    abilities = _block(fields, ('abilities',))
    words = ('trigger', *ability.split())
    if len(abilities) != 1 or _head(abilities[0])[:len(words)] != words or abilities[0].children is not None:
        raise ValueError(f'trigger template subject needs only the {ability} ability')
    operands = _head(abilities[0])[len(words):]
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:2] == ('card', '@' + subject)]
    if len(placements) != 1 or len(placements[0].head) != 4 or _head(placements[0])[2] != 'as':
        raise ValueError('trigger template must place its subject once')
    alias = _head(placements[0])[3]
    if not isinstance(alias, str) or not alias.startswith('$'):
        raise ValueError('trigger template subject needs a runtime alias')
    zones = [_head(field) for field in placements[0].children or () if _head(field)[:1] == ('zone',)]
    if zones != [('zone', '=', zone)]:
        raise ValueError(f'trigger template subject must start in the {zone}')
    return document, alias, operands, fields


def _cast(document, alias: str) -> None:
    actions = _block(document.statements, ('actions',))
    if sum(_head(action)[:3] == ('A', 'cast', alias) for action in actions) != 1:
        raise ValueError('enters template must cast its subject once, as A')


def _card_cost(fields) -> dict[str, int]:
    """The generic subject's printed `mana_cost = [...]` as the pool that pays it."""
    heads = [_head(field) for field in fields if _head(field)[:2] == ('mana_cost', '=')]
    if len(heads) != 1 or heads[0][2:3] != ('[',) or heads[0][-1] != ']':
        raise ValueError('enters template subject needs one mana_cost list')
    if len(heads[0]) == 4:
        raise ValueError('enters template subject must pay mana to be cast')
    found: dict[str, int] = {}
    for part in ' '.join(str(token) for token in heads[0][3:-1]).split(','):
        words = part.split()
        if len(words) == 3 and words[0] == 'colored' and words[1] in shapes.POOL_ORDER[:-1] and words[2].isdigit():
            found[words[1]] = found.get(words[1], 0) + int(words[2])
        elif len(words) == 2 and words[0] == 'generic' and words[1].isdigit():
            found['colorless'] = found.get('colorless', 0) + int(words[1])
        else:
            raise ValueError('enters template subject cost must be colored and generic mana only')
    if not found:
        raise ValueError('enters template subject must pay mana to be cast')
    return {name: found[name] for name in shapes.POOL_ORDER if found.get(name)}


def _pool(template: str) -> tuple[re.Match, dict[str, int]]:
    pools = list(POOL.finditer(template))
    if len(pools) != 1 or pools[0]['player'] != 'A':
        raise ValueError("enters template must state player A's mana pool once")
    found = {}
    for entry in pools[0]['pool'].split(','):
        match = POOL_ENTRY.fullmatch(entry.strip())
        if match is None or match[1] in found:
            raise ValueError('enters template pool must list each mana kind once')
        found[match[1]] = int(match[2])
    return pools[0], found


def _cast_from_pool(template: str, fields, parameters) -> str:
    """The template with player A's pool paying the real card's printed cost instead of the generic's."""
    pool, stated = _pool(template)
    if stated != _card_cost(fields):
        raise ValueError("enters template pool must be its subject's printed cost")
    return template[:pool.start()] + f'{pool["indent"]}mana A = {shapes.pool_text(parameters.pool())};' + template[pool.end():]


def _chosen(document, alias: str):
    """What `A choose for $alias choice 0 = ...;` names, once: a runtime alias or a player."""
    actions = _block(document.statements, ('actions',))
    chosen = [_head(action)[7] for action in actions
              if len(action.head) == 8 and _head(action)[:7] == ('A', 'choose', 'for', alias, 'choice', 0, '=')]
    if len(chosen) != 1:
        raise ValueError("trigger template must choose its subject's target once")
    return chosen[0]


def _placed_stats(document, alias: str) -> tuple[int, int]:
    """The bounded current stats of the card placed as `alias`."""
    from card_class_numeric import _printed_stats
    if not isinstance(alias, str) or not alias.startswith('$'):
        raise ValueError('trigger template needs a target alias')
    return _printed_stats(document, alias[1:])


def _player_life(document, player: str) -> int:
    found = [statement for statement in _block(document.statements, ('state',)) if _head(statement) == ('player', player)]
    lives = [_head(field) for statement in found for field in statement.children or () if _head(field)[:1] == ('life',)]
    if len(found) != 1 or len(lives) != 1 or len(lives[0]) != 3 or type(lives[0][2]) is not int:
        raise ValueError('trigger template must state ' + player + "'s starting life once")
    return lives[0][2]


# --- Check rewriting -----------------------------------------------------------------------------------------


def _legal(check: str, name: str):
    expected = deserialize_check(check.encode(), f'<{name} foundation>')
    if expected.result != ExpectedResult.LEGAL:
        raise ValueError(f'{name} template must prove a legal outcome')
    return expected


def _no_subject_stats(expected, alias: str, name: str) -> None:
    if any(isinstance(predicate, ComparePredicate) and predicate.fact.subject == alias[1:]
           and predicate.fact.kind in (FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS)
           for predicate in expected.final_assertions):
        raise ValueError(f"{name} template must not read its subject's power or toughness")


def _moved(expected, selects, generic: int, real: int, name: str, what: str) -> str:
    """The check with the one assertion `selects` picks moved from the generic subject's number to the real's."""
    seen, predicates = 0, []
    for predicate in expected.final_assertions:
        if isinstance(predicate, ComparePredicate) and selects(predicate):
            if predicate.operator != CompareOperator.EQUAL or predicate.expected != TypedValue('integer', generic):
                raise ValueError(f'{name} template {what} assertion differs from its generic subject')
            seen += 1
            predicate = replace(predicate, expected=TypedValue('integer', real))
        predicates.append(predicate)
    if seen != 1:
        raise ValueError(f'{name} template must assert {what} once')
    return serialize_check(replace(expected, final_assertions=tuple(predicates))).decode()


def _life(player: str):
    return lambda predicate: predicate.fact.kind == FactKind.PLAYER_LIFE and predicate.fact.subject == player


# --- Derivations: the template and its check with the real card's numbers -------------------------------------


def gain_life_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template casting the real card from a pool paying its cost, with A's life raised by its amount."""
    document, alias, operands, fields = _subject(template, subject, 'hand', ENTERS_GAIN_LIFE.ability)
    if len(operands) != 2 or operands[0] != 'source_controller' or type(operands[1]) is not int or operands[1] < 1:
        raise ValueError('gain-life template subject must gain its controller a positive amount')
    _cast(document, alias)
    life = _player_life(document, 'A')
    if parameters.amount > I64_MAX - life:
        raise ValueError('gain-life amount must keep the life total in range')
    expected = _legal(check, 'gain-life')
    _no_subject_stats(expected, alias, 'gain-life')
    return (_cast_from_pool(template, fields, parameters),
            _moved(expected, _life('A'), life + operands[1], life + parameters.amount, 'gain-life', "player A's life"))


def land_gain_life_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Play the land and derive only its controller's life gain from the printed amount."""
    document, alias, operands, fields = _subject(template, subject, 'hand', LAND_ENTERS_GAIN_LIFE.ability)
    if len(operands) != 2 or operands[0] != 'source_controller' or type(operands[1]) is not int or operands[1] < 1:
        raise ValueError('land gain-life template subject must gain its controller a positive amount')
    if [_head(field) for field in fields if _head(field)[:1] == ('types',)] != [('types', '=', '[', 'land', ']')]:
        raise ValueError('land gain-life template subject must be a land')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    if actions.count(('A', 'play', alias)) != 1 or any(
            action != ('A', 'play', alias) and action not in (('A', 'pass', 'priority'), ('B', 'pass', 'priority'))
            for action in actions):
        raise ValueError('land gain-life template must play its subject once and pass priority')
    life = _player_life(document, 'A')
    if max(operands[1], parameters.amount) > I64_MAX - life:
        raise ValueError('land gain-life amount must keep the life total in range')
    expected = _legal(check, 'land gain-life')
    _no_subject_stats(expected, alias, 'land gain-life')
    return template, _moved(expected, _life('A'), life + operands[1], life + parameters.amount,
                            'land gain-life', "player A's life")


def enters_draw_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template casting the real card from a pool paying its cost; the draw it asserts is the template's."""
    document, alias, operands, fields = _subject(template, subject, 'hand', ENTERS_DRAW.ability)
    if operands != (1,):
        raise ValueError('enters-draw template subject must draw its controller one card')
    _cast(document, alias)
    _no_subject_stats(_legal(check, 'enters-draw'), alias, 'enters-draw')
    return _cast_from_pool(template, fields, parameters), check


def dies_draw_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card on the battlefield in the generic subject's place; nothing is rewritten."""
    _, alias, operands, _ = _subject(template, subject, 'battlefield', DIES_DRAW.ability)
    if operands != ('source_controller', 1):
        raise ValueError('dies-draw template subject must draw its controller one card')
    _no_subject_stats(_legal(check, 'dies-draw'), alias, 'dies-draw')
    return template, check


def enters_scry_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Bottom the deepest inspected card, retaining every other card in order."""
    document, alias, operands, fields = _subject(template, subject, 'hand', ENTERS_SCRY.ability)
    if operands != (3,):
        raise ValueError('enters-scry template must print scry three')
    _cast(document, alias)
    _no_subject_stats(_legal(check, 'enters-scry'), alias, 'enters-scry')
    choice = f'A choose for {alias} choice 0 = ordered [$third];'
    top_choice = f'  A choose for {alias} choice 0 = ordered [$second, $first];\n'
    order = 'A.library.objects = [$third, $first, $second];'
    if template.count(choice) != 1 or template.count(top_choice) != 1 or check.count(order) != 1:
        raise ValueError('enters-scry template must bottom its third inspected card, reorder the top and assert library order')
    selected, *remaining = parameters.library_order()
    template = template.replace(choice, f'A choose for {alias} choice 0 = ordered [${selected}];')
    if parameters.amount < 3:
        template = template.replace(top_choice, '')
    check = check.replace(order, 'A.library.objects = [' + ', '.join('$' + name for name in (selected, *remaining)) + '];')
    return _cast_from_pool(template, fields, parameters), check


def pump_target_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template casting the real card, with the chosen target's stats raised by the real card's change.

    The generic target's stat assertions are each its printed number or its pumped number; the real card's
    take the same side with its own change. Nonzero generic changes keep the two apart.
    """
    document, alias, operands, fields = _subject(template, subject, 'hand', ENTERS_PUMP_TARGET.ability)
    if (len(operands) != 4 or any(type(value) is not int or value == 0 for value in operands[:2])
            or operands[2:] != ('target', 'creature')):
        raise ValueError('pump-target template subject needs nonzero generic changes to a target creature')
    _cast(document, alias)
    target = _chosen(document, alias)
    if not isinstance(target, str) or not target.startswith('$'):
        raise ValueError('pump-target template must choose a placed creature')
    printed = dict(zip((FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS), _placed_stats(document, target)))
    changes = {FactKind.CHARACTERISTICS_POWER: (operands[0], parameters.power_change),
               FactKind.CHARACTERISTICS_TOUGHNESS: (operands[1], parameters.toughness_change)}
    if any(printed[kind] + real > I64_MAX for kind, (_, real) in changes.items()):
        raise ValueError('pump-target change must keep the target within checked arithmetic')
    expected = _legal(check, 'pump-target')
    _no_subject_stats(expected, alias, 'pump-target')
    seen, predicates = set(), []
    for predicate in expected.final_assertions:
        if (isinstance(predicate, ComparePredicate) and predicate.fact.subject == target[1:]
                and predicate.fact.kind in changes):
            generic, real = changes[predicate.fact.kind]
            if predicate.operator != CompareOperator.EQUAL:
                raise ValueError('pump-target template target assertions must be equalities')
            if predicate.expected == TypedValue('integer', printed[predicate.fact.kind]):
                value = printed[predicate.fact.kind]
            elif predicate.expected == TypedValue('integer', printed[predicate.fact.kind] + generic):
                value = printed[predicate.fact.kind] + real
            else:
                raise ValueError("pump-target template target assertions must be its printed or pumped number")
            seen.add(predicate.fact.kind)
            predicate = replace(predicate, expected=TypedValue('integer', value))
        predicates.append(predicate)
    if seen != set(changes):
        raise ValueError('pump-target template requires both target stat assertions')
    return (_cast_from_pool(template, fields, parameters),
            serialize_check(replace(expected, final_assertions=tuple(predicates))).decode())


def damage_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template casting the real card, with the recipient's life or damage moved by the real amount.

    The template's generic subject must deal damage to the card's own recipient: a registry row serves one
    recipient (`variant`), and a template for another is refused rather than rewritten.
    """
    document, alias, operands, fields = _subject(template, subject, 'hand', ENTERS_DAMAGE.ability)
    operand = RECIPIENT_OPERANDS[parameters.recipient]
    if len(operands) != 2 or operands[0] != operand or type(operands[1]) is not int or operands[1] < 1:
        raise ValueError(f'enters-damage template subject must deal a positive amount to {operand}')
    _cast(document, alias)
    generic, real = operands[1], parameters.amount
    expected = _legal(check, 'enters-damage')
    _no_subject_stats(expected, alias, 'enters-damage')
    if parameters.recipient == 'target_creature':
        victim = _chosen(document, alias)
        if not isinstance(victim, str) or not victim.startswith('$'):
            raise ValueError('enters-damage template must choose a placed creature')
        toughness = _placed_stats(document, victim)[1]
        if not real < toughness:
            raise ValueError('enters-damage amount must leave the target creature alive')
        moved = _moved(expected, lambda p: p.fact.kind == FactKind.OBJECT_DAMAGE and p.fact.subject == victim[1:],
                       generic, real, 'enters-damage', "the target creature's damage")
    else:
        player = 'A' if parameters.recipient == 'you' else 'B'
        if parameters.recipient == 'any_target' and _chosen(document, alias) != player:
            raise ValueError('enters-damage any-target template must choose player B')
        life = _player_life(document, player)
        if not real < life:
            raise ValueError('enters-damage amount must leave the player alive')
        moved = _moved(expected, _life(player), life - generic, life - real, 'enters-damage', f"player {player}'s life")
    return _cast_from_pool(template, fields, parameters), moved


def bushido_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Map only the copies' printed and boosted stats, validating the scenario and every assertion."""
    document = parse_document(template, 'input')
    fields = _block(_block(document.statements, ('definitions',)), ('card', '@' + subject))
    abilities = [_head(ability) for ability in _block(fields, ('abilities',))]
    prefix = ('trigger', *BUSHIDO.ability.split())
    if (len(abilities) != 1 or abilities[0][:len(prefix)] != prefix
            or len(abilities[0]) != len(prefix) + 2 or abilities[0][-2] != abilities[0][-1]):
        raise ValueError('bushido template subject needs only its equal self-pump')
    original = BushidoParameters(*_placed_stats(document, '$blocked'), abilities[0][-1])
    placements = [row for row in _block(document.statements, ('state',))
                  if _head(row)[:2] == ('card', '@' + subject)]
    aliases = {_head(row)[-1] for row in placements}
    cleanup = aliases == {'$blocked', '$expired'}
    wanted = {'$blocked', '$expired'} if cleanup else {'$blocked', '$blocking', '$unblocked'}
    if aliases != wanted or len(placements) != len(wanted) or any(
            [_head(field) for field in row.children or () if _head(field)[:1] == ('zone',)]
            != [('zone', '=', 'battlefield')] for row in placements):
        raise ValueError('bushido template needs its exact battlefield copies')
    actions = [_head(row) for row in _block(document.statements, ('actions',))]
    script = ('''B attack [$expired] at A hold; A block [$first -> $expired];
        B pass priority; A pass priority; B pass priority; A pass priority;
        B pass priority; A pass priority; B pass priority; A pass priority;
        B pass priority; A pass priority; B pass priority; A pass priority;
        A attack [$blocked] at B hold; B block [$second -> $blocked];
        A pass priority; B pass priority;''' if cleanup else '''
        A attack [$blocked, $unblocked, $other] at B hold;
        B block [$first -> $blocked, $second -> $blocked, $blocking -> $other];
        A pass priority; B pass priority; A pass priority; B pass priority;''')
    scripted = parse_document(template.rsplit('actions {', 1)[0] + 'actions {' + script + '}', 'input')
    if actions != [_head(row) for row in _block(scripted.statements, ('actions',))]:
        raise ValueError('bushido template must exercise its blocks and cleanup scenario')
    expected = _legal(check, 'bushido')
    seen, predicates = set(), []
    for predicate in expected.final_assertions:
        if (not isinstance(predicate, ComparePredicate) or '$' + predicate.fact.subject not in wanted
                or predicate.fact.kind not in (FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS)):
            raise ValueError('bushido template asserts only its copies power and toughness')
        stat = 'power' if predicate.fact.kind == FactKind.CHARACTERISTICS_POWER else 'toughness'
        boosted = predicate.fact.subject in ('blocked', 'blocking')
        before = getattr(original, stat) + (original.amount if boosted else 0)
        after = getattr(parameters, stat) + (parameters.amount if boosted else 0)
        key = (predicate.fact.subject, stat)
        if key in seen or predicate.operator != CompareOperator.EQUAL or predicate.expected != TypedValue('integer', before):
            raise ValueError('bushido template stat assertions differ from its contract')
        seen.add(key)
        predicates.append(replace(predicate, expected=TypedValue('integer', after)))
    if len(seen) != 2 * len(wanted):
        raise ValueError('bushido template requires both stats of all copies')
    return template, serialize_check(replace(expected, final_assertions=tuple(predicates))).decode()


def attacks_self_pump_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Derive the active, expired and idle copies' stats, without reading combat damage or props."""
    document = parse_document(template, 'input')
    fields = _block(_block(document.statements, ('definitions',)), ('card', '@' + subject))
    abilities = [_head(ability) for ability in _block(fields, ('abilities',))]
    prefix = ('trigger', *ATTACKS_SELF_PUMP.ability.split())
    if len(abilities) != 1 or abilities[0][:len(prefix)] != prefix or len(abilities[0]) != len(prefix) + 2:
        raise ValueError('attack pump template subject needs only its signed self-pump')
    original = AttacksSelfPumpParameters(*_placed_stats(document, '$source'), *abilities[0][-2:])
    placements = [row for row in _block(document.statements, ('state',))
                  if _head(row)[:2] == ('card', '@' + subject)]
    aliases = ['$source', '$expired', '$idle']
    if sorted(_head(row)[-1] for row in placements) != sorted(aliases) or any(
            [_head(field) for field in row.children or () if _head(field)[:1] == ('zone',)]
            != [('zone', '=', 'battlefield')] for row in placements):
        raise ValueError('attack pump template needs its source, expired and idle copies on the battlefield')
    actions = [_head(row) for row in _block(document.statements, ('actions',))]
    if actions != [('A', 'attack', '[', '$expired', ']', 'at', 'B'),
                   ('B', 'attack', '[', ']', 'at', 'A'),
                   ('A', 'attack', '[', '$source', ']', 'at', 'B', 'hold'),
                   ('A', 'pass', 'priority'), ('B', 'pass', 'priority')]:
        raise ValueError('attack pump template must attack across cleanup, then resolve one fresh trigger')
    expected = _legal(check, 'attacks-self-pump')
    seen, predicates = set(), []
    for predicate in expected.final_assertions:
        if not isinstance(predicate, ComparePredicate) or predicate.fact.subject not in {alias[1:] for alias in aliases}:
            raise ValueError('attack pump template asserts only its three copies stats')
        kind = predicate.fact.kind
        if kind not in (FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS):
            raise ValueError('attack pump template asserts only power and toughness')
        stat = 'power' if kind == FactKind.CHARACTERISTICS_POWER else 'toughness'
        boosted = predicate.fact.subject == 'source'
        before = getattr(original, stat) + (getattr(original, stat + '_change') if boosted else 0)
        after = getattr(parameters, stat) + (getattr(parameters, stat + '_change') if boosted else 0)
        key = (predicate.fact.subject, kind)
        if key in seen or predicate.operator != CompareOperator.EQUAL or predicate.expected != TypedValue('integer', before):
            raise ValueError('attack pump template stat assertions differ from its contract')
        seen.add(key)
        predicates.append(replace(predicate, expected=TypedValue('integer', after)))
    if len(seen) != 6:
        raise ValueError('attack pump template requires both stats of all three copies')
    return template, serialize_check(replace(expected, final_assertions=tuple(predicates))).decode()


BUSHIDO = shapes.Shape(
    'bushido', re.compile(r'Bushido ' + AMOUNT),
    'source_blocks_or_becomes_blocked self_pump_until_end_of_turn', 'bushido', bushido_parameters,
    derive=bushido_case, source_keywords=frozenset({'bushido'}), absorbed_keywords=frozenset({'bushido'}),
    event='source_blocks_or_becomes_blocked')

ATTACKS_SELF_PUMP = shapes.Shape(
    'attacks-self-pump',
    re.compile(r'Whenever ~ attacks, it gets (?P<power>' + shapes.SIGNED + r')/(?P<toughness>'
               + shapes.SIGNED + r') until end of turn\.'),
    'source_attacks self_pump_until_end_of_turn', 'attacks_self_pump', attacks_self_pump_parameters,
    derive=attacks_self_pump_case, event='source_attacks')


ENTERS_GAIN_LIFE = shapes.Shape(
    'enters-gain-life', re.compile(r'When ~ enters, you gain ' + AMOUNT + r' life\.'),
    'source_enters effect gain_life', 'enters_gain_life', gain_life_parameters, derive=gain_life_case,
    event='source_enters')
LAND_ENTERS_GAIN_LIFE = shapes.Shape(
    'land-enters-gain-life', re.compile(r'When (?:this land|~) enters, you gain ' + AMOUNT + r' life\.'),
    'source_enters effect gain_life', 'enters_gain_life', land_gain_life_parameters,
    kinds=frozenset({'land'}), derive=land_gain_life_case, event='source_enters')
ENTERS_DRAW = shapes.Shape(
    'enters-draw', re.compile(r'When ~ enters, draw a card\.'),
    'source_enters draw_cards', 'enters_draw', enters_draw_parameters, derive=enters_draw_case,
    event='source_enters')
ENTERS_EXPLORE = shapes.Shape(
    'enters-explore', re.compile(r'When ~ enters, it explores\.'),
    'source_enters explore', 'enters_explore', enters_explore_parameters, derive=enters_explore_case,
    source_keywords=frozenset({'explore'}), event='source_enters')
ENTERS_SCRY = shapes.Shape(
    'when-this-creature-enters-scry-n', re.compile(r'When ~ enters, scry ' + AMOUNT + r'\.'),
    'source_enters scry', 'enters_scry', enters_scry_parameters, derive=enters_scry_case,
    source_keywords=frozenset({'scry'}), event='source_enters')
DIES_DRAW = shapes.Shape(
    'dies-draw', re.compile(r'When ~ dies, draw a card\.'),
    'source_dies effect draw_cards', 'dies_draw', dies_draw_parameters, derive=dies_draw_case, event='source_dies')
ENTERS_PUMP_TARGET = shapes.Shape(
    'enters-pump-target',
    re.compile(r'When ~ enters, target creature gets \+(?P<power>[0-9]+)/\+(?P<toughness>[0-9]+) until end of turn\.'),
    'source_enters effect pump_until_end_of_turn', 'enters_pump_target', pump_target_parameters,
    derive=pump_target_case, event='source_enters')
ENTERS_DAMAGE = shapes.Shape(
    'enters-damage',
    re.compile(r'When ~ enters, it deals ' + AMOUNT + r' damage to (?P<recipient>'
               + '|'.join(re.escape(word) for word in RECIPIENTS) + r')\.'),
    'source_enters effect deal_damage', 'enters_damage', damage_parameters, derive=damage_case,
    variant=lambda parameters: parameters.recipient, event='source_enters')

SHAPES = {shape.name: shape for shape in (BUSHIDO, ATTACKS_SELF_PUMP, ENTERS_GAIN_LIFE, LAND_ENTERS_GAIN_LIFE, ENTERS_DRAW, ENTERS_EXPLORE, ENTERS_SCRY,
                                        DIES_DRAW, ENTERS_PUMP_TARGET, ENTERS_DAMAGE)}
shapes.extend(sys.modules[__name__])
