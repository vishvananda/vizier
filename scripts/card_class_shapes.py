"""Shape templates: whole-card rules-text patterns with typed parameters.

A keyword template covers a creature whose whole text is templated keywords. Most of the remaining compiling
cards print one short sentence instead, the same sentence across hundreds of cards with only the numbers, the
cost and a target word changing. A shape names that sentence as a pattern over the card's normalized text
(reminder text dropped, the card's name and "this creature" read as `~`), binds its parameters, and says which
local case-language ability its generic subject prints so the mutation check can remove it. The class matches
a card whose whole text is one shape and whose source keyword list is empty, and admission requires the class
compiler's decoded parameters to equal the ones the pattern bound: the compiled ability and the text are two
independent readings, as a keyword card's text and source keyword list are.

A shape names the card kinds it covers. The activated shapes are a creature's; `{T}: Add {M}` is a creature's or
a land's; `{T}: Add {M} or {M}` and `{T}: Add one mana of any color` also cover artifacts; the target pump and the any-target damage are an instant's or a sorcery's, cast from hand by the case;
`This land enters tapped` is a land's, played by the case. A land or a spell has no printed stats, so its
parameters carry none and its class compiler report says `null` for both.

A card whose text is several paragraphs, each a templated keyword list or one shape, is a composition
(`card_class_cases.composed_class`, design/card-template-composition.md): `paragraphs` reads the paragraphs the
class compiler numbers, and `paragraph_matches` the shapes one of them may be.
"""
from __future__ import annotations

from dataclasses import dataclass
import re
from typing import Callable

I64_MIN, I64_MAX = -(2**63), 2**63 - 1
COLORS = {'W': 'white', 'U': 'blue', 'B': 'black', 'R': 'red', 'G': 'green'}
# The mana kinds a stated pool can hold: the five colors and colorless, which pays {C} as well as generic.
KINDS = {**COLORS, 'C': 'colorless'}
POOL_ORDER = ('white', 'blue', 'black', 'red', 'green', 'colorless')
SYMBOL = re.compile(r'\{(?:[0-9]+|[WUBRGC])\}')
COST = r'(?P<cost>(?:\{(?:[0-9]+|[WUBRGC])\})+)'
# Any printed mana symbol, so a cost the pool cannot state (hybrid, Phyrexian, X) is seen and refused rather
# than read without it.
ANY_SYMBOL = re.compile(r'\{[^{}]*\}')
SIGNED = r'[+-][0-9]+'
# The case states the pool that pays the cost; printed activation costs are one to four symbols.
MAX_PIPS = 16
# The target-pump template's generic target is a 20/20 and the damage template's player has 20 life, so a
# change or an amount the case can still observe leaves each at 1 or more.
TEMPLATE_TARGET_TOUGHNESS = 20
TEMPLATE_PLAYER_LIFE = 20
SUPERTYPES = ('Basic', 'Legendary', 'Snow', 'World')


def _pips(cost: tuple[str, ...]) -> dict[str, int]:
    found: dict[str, int] = {}
    for symbol in cost:
        inner = symbol[1:-1]
        name = KINDS.get(inner, 'colorless')
        found[name] = found.get(name, 0) + (1 if inner in KINDS else int(inner))
    return found


def _validate_stats(power: int, toughness: int, name: str) -> None:
    if type(power) is not int or type(toughness) is not int:
        raise ValueError(f'invalid {name} subject')
    if not I64_MIN <= power <= I64_MAX or not 1 <= toughness <= I64_MAX:
        raise ValueError(f'{name} subject needs signed 64-bit stats and a positive toughness')


def _validate_cost(cost: tuple[str, ...], name: str) -> None:
    if (not isinstance(cost, tuple) or not cost
            or any(not isinstance(symbol, str) or SYMBOL.fullmatch(symbol) is None for symbol in cost)
            or sum(_pips(cost).values()) > MAX_PIPS):
        raise ValueError(f'{name} cost must be one to sixteen generic, colorless or single-color mana symbols')


def printed_cost(card: dict) -> tuple[str, ...]:
    """Every symbol of the card's printed mana cost, for the cost validation to accept or refuse whole."""
    return tuple(ANY_SYMBOL.findall(card.get('mana_cost') or ''))


def _validate_activation(power: int, toughness: int, cost: tuple[str, ...], once_each_turn: bool, name: str) -> None:
    if type(once_each_turn) is not bool:
        raise ValueError(f'invalid {name} subject')
    _validate_stats(power, toughness, name)
    _validate_cost(cost, name)


def pool(cost: tuple[str, ...], activations: int = 1) -> dict[str, int]:
    """The mana pool that pays `cost` `activations` times: colored mana by color, generic as colorless."""
    if type(activations) is not int or activations < 1:
        raise ValueError('a pool pays at least one activation')
    pips = _pips(cost)
    return {name: pips[name] * activations for name in POOL_ORDER if pips.get(name)}


def pool_text(pool: dict[str, int]) -> str:
    """A pool as the case language states it and a template's map placeholder renders it: `{ white: 1, colorless: 2 }`,
    or `{}` when nothing is paid."""
    if not pool:
        return '{}'
    return '{ ' + ', '.join(f'{name}: {amount}' for name, amount in pool.items()) + ' }'


@dataclass(frozen=True)
class PumpParameters:
    """`{cost}: ~ gets +P/+T until end of turn`, with the subject's printed stats."""
    power: int
    toughness: int
    power_change: int
    toughness_change: int
    cost: tuple[str, ...]
    once_each_turn: bool = False

    def __post_init__(self):
        _validate_activation(self.power, self.toughness, self.cost, self.once_each_turn, 'activated-pump')
        if type(self.power_change) is not int or type(self.toughness_change) is not int:
            raise ValueError('invalid activated-pump subject')
        pumped_power, pumped_toughness = self.power + self.power_change, self.toughness + self.toughness_change
        if not I64_MIN <= pumped_power <= I64_MAX or not 1 <= pumped_toughness <= I64_MAX:
            raise ValueError('activated-pump subject must keep a positive toughness within checked arithmetic')

    def pumped(self) -> tuple[int, int]:
        return self.power + self.power_change, self.toughness + self.toughness_change

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations)

    def compiled(self) -> dict:
        """The class compiler's `activated_pump` report for a card printing exactly these parameters."""
        return {'cost': list(self.cost), 'power': self.power_change, 'toughness': self.toughness_change,
                'once_each_turn': self.once_each_turn}


@dataclass(frozen=True)
class RegenerateParameters:
    """`{cost}: Regenerate ~`, with the subject's printed stats."""
    power: int
    toughness: int
    cost: tuple[str, ...]
    once_each_turn: bool = False

    def __post_init__(self):
        _validate_activation(self.power, self.toughness, self.cost, self.once_each_turn, 'activated-regenerate')

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations)

    def compiled(self) -> dict:
        return {'cost': list(self.cost), 'once_each_turn': self.once_each_turn}


@dataclass(frozen=True)
class TapTargetParameters:
    """`{cost}, {T}: Tap target creature`, with the subject's printed stats; the source always taps."""
    power: int
    toughness: int
    cost: tuple[str, ...]
    once_each_turn: bool = False

    def __post_init__(self):
        _validate_activation(self.power, self.toughness, self.cost, self.once_each_turn, 'activated-tap-target')

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations)

    def compiled(self) -> dict:
        return {'cost': list(self.cost), 'taps_source': True, 'once_each_turn': self.once_each_turn}


@dataclass(frozen=True)
class TapManaParameters:
    """`{T}: Add {M}` on a creature (with its printed stats) or a land (with none)."""
    mana: str
    power: int | None = None
    toughness: int | None = None

    def __post_init__(self):
        if self.mana not in KINDS:
            raise ValueError('activated-tap-mana adds one mana symbol')
        if (self.power is None) != (self.toughness is None):
            raise ValueError('invalid activated-tap-mana subject')
        if self.power is not None:
            _validate_stats(self.power, self.toughness, 'activated-tap-mana')

    def color(self) -> str:
        return KINDS[self.mana]

    def compiled(self) -> dict:
        return {'adds': [f'{{{self.mana}}}']}


@dataclass(frozen=True)
class TapManaChoiceParameters:
    """One mana of either of two distinct printed colors, in printed order."""
    first: str
    second: str
    power: int | None = None
    toughness: int | None = None

    def __post_init__(self):
        if self.first not in COLORS or self.second not in COLORS or self.first == self.second:
            raise ValueError('tap-mana-choice requires two distinct colors')
        if (self.power is None) != (self.toughness is None):
            raise ValueError('invalid tap-mana-choice subject')
        if self.power is not None:
            _validate_stats(self.power, self.toughness, 'tap-mana-choice')

    def colors(self) -> tuple[str, str]:
        return COLORS[self.first], COLORS[self.second]

    def compiled(self) -> dict:
        return {'choices': [f'{{{self.first}}}', f'{{{self.second}}}']}


@dataclass(frozen=True)
class TapManaDamageParameters:
    """One chosen colored mana followed by damage, bounded by five activations at 20 life."""
    choices: tuple[str, ...]
    amount: int

    def __post_init__(self):
        if (len(self.choices) not in (2, 5) or len(set(self.choices)) != len(self.choices)
                or any(color not in COLORS for color in self.choices)
                or type(self.amount) is not int or not 1 <= self.amount <= 3):
            raise ValueError('tap-mana-damage needs two or five colors and five survivable damage payments')

    def compiled(self) -> dict:
        return {'choices': [f'{{{color}}}' for color in self.choices], 'amount': self.amount}


@dataclass(frozen=True)
class TapManaAnyColorParameters:
    """Any of the five colors, with optional printed creature stats."""
    power: int | None = None
    toughness: int | None = None

    def __post_init__(self):
        if (self.power is None) != (self.toughness is None):
            raise ValueError('invalid tap-mana-any-color subject')
        if self.power is not None:
            _validate_stats(self.power, self.toughness, 'tap-mana-any-color')

    def compiled(self) -> dict:
        return {}


@dataclass(frozen=True)
class SpellPumpParameters:
    """`Target creature gets +P/+T until end of turn` on an instant or sorcery with a stated mana cost."""
    power_change: int
    toughness_change: int
    cost: tuple[str, ...]

    def __post_init__(self):
        if type(self.power_change) is not int or type(self.toughness_change) is not int:
            raise ValueError('invalid spell-pump-target subject')
        if (not I64_MIN <= self.power_change <= I64_MAX - TEMPLATE_TARGET_TOUGHNESS
                or not 1 - TEMPLATE_TARGET_TOUGHNESS <= self.toughness_change <= I64_MAX - TEMPLATE_TARGET_TOUGHNESS):
            raise ValueError("spell-pump-target change must keep the template's 20/20 target alive within checked "
                             'arithmetic')
        _validate_cost(self.cost, 'spell-pump-target')

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations)

    def compiled(self) -> dict:
        return {'power': self.power_change, 'toughness': self.toughness_change}


@dataclass(frozen=True)
class SpellPumpControlledParameters(SpellPumpParameters):
    """Positive boosts leaving the cleanup template's defender alive and its witnesses in range."""

    def __post_init__(self):
        super().__post_init__()
        if not 0 <= self.power_change < 80 or not 0 <= self.toughness_change <= I64_MAX - 30:
            raise ValueError('controlled-pump changes must keep witnesses and the defender alive')
        if self.power_change == self.toughness_change == 0:
            raise ValueError('controlled-pump needs an observable change')


@dataclass(frozen=True)
class SpellPumpTrampleParameters(SpellPumpParameters):
    """A boost whose blocked 2/20 witness deals excess damage without ending the game."""

    def __post_init__(self):
        super().__post_init__()
        if not 1 <= self.power_change < 19 or self.toughness_change < 0:
            raise ValueError('trample-pump needs positive excess damage and a surviving defender')


def spell_pump_trample_parameters(card: dict, match: re.Match) -> SpellPumpTrampleParameters:
    return SpellPumpTrampleParameters(int(match['power']), int(match['toughness']), printed_cost(card))


def spell_pump_controlled_parameters(card: dict, match: re.Match) -> SpellPumpControlledParameters:
    return SpellPumpControlledParameters(int(match['power']), int(match['toughness']), printed_cost(card))


@dataclass(frozen=True)
class SpellDrawParameters:
    """One resolution: an optional pump or damage followed by one controller draw."""
    cost: tuple[str, ...]
    power: int | None = None
    toughness: int | None = None
    damage: int | None = None

    def __post_init__(self):
        _validate_cost(self.cost, 'spell-draw')
        if (self.power is None) != (self.toughness is None):
            raise ValueError('spell-draw needs both pump changes')
        if self.power is not None:
            if self.damage is not None:
                raise ValueError('spell-draw admits only one primary effect')
            SpellPumpParameters(self.power, self.toughness, self.cost)
        if self.damage is not None:
            SpellDamageParameters(self.damage, self.cost)

    def variant(self) -> str:
        return 'pump' if self.power is not None else 'damage' if self.damage is not None else 'untargeted'

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations * (1 if self.variant() == 'untargeted' else 2))

    def compiled(self) -> dict:
        return {'count': 1, 'power': self.power, 'toughness': self.toughness, 'damage': self.damage}


def spell_draw_parameters(card: dict, match: re.Match) -> SpellDrawParameters:
    def number(name):
        value = match.groupdict().get(name)
        return int(value) if value is not None else None
    return SpellDrawParameters(printed_cost(card), number('power'), number('toughness'), number('damage'))


@dataclass(frozen=True)
class SpellDamageParameters:
    """`~ deals N damage to any target` on an instant or sorcery with a stated mana cost."""
    amount: int
    cost: tuple[str, ...]

    def __post_init__(self):
        if type(self.amount) is not int or not 1 <= self.amount < TEMPLATE_PLAYER_LIFE:
            raise ValueError("spell-damage-any-target amount must leave the template's 20-life player alive")
        _validate_cost(self.cost, 'spell-damage-any-target')

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations)

    def compiled(self) -> dict:
        return {'amount': self.amount}


@dataclass(frozen=True)
class EntersTappedParameters:
    """`This land enters tapped`: the shape has no parameters, so the compiled report is an empty record."""

    def compiled(self) -> dict:
        return {}


def pump_parameters(card: dict, match: re.Match) -> PumpParameters:
    return PumpParameters(int(card['power']), int(card['toughness']), int(match['power']), int(match['toughness']),
                          tuple(SYMBOL.findall(match['cost'])), match['once'] is not None)


def regenerate_parameters(card: dict, match: re.Match) -> RegenerateParameters:
    return RegenerateParameters(int(card['power']), int(card['toughness']), tuple(SYMBOL.findall(match['cost'])))


def tap_target_parameters(card: dict, match: re.Match) -> TapTargetParameters:
    return TapTargetParameters(int(card['power']), int(card['toughness']), tuple(SYMBOL.findall(match['cost'])))


def tap_mana_parameters(card: dict, match: re.Match) -> TapManaParameters:
    if kind_of(card) == 'creature':
        return TapManaParameters(match['mana'], int(card['power']), int(card['toughness']))
    return TapManaParameters(match['mana'])


def tap_mana_choice_parameters(card: dict, match: re.Match) -> TapManaChoiceParameters:
    if kind_of(card) == 'creature':
        return TapManaChoiceParameters(match['first'], match['second'], int(card['power']), int(card['toughness']))
    return TapManaChoiceParameters(match['first'], match['second'])


def tap_mana_any_color_parameters(card: dict, match: re.Match) -> TapManaAnyColorParameters:
    if kind_of(card) == 'creature':
        return TapManaAnyColorParameters(int(card['power']), int(card['toughness']))
    return TapManaAnyColorParameters()


def spell_pump_parameters(card: dict, match: re.Match) -> SpellPumpParameters:
    return SpellPumpParameters(int(match['power']), int(match['toughness']), printed_cost(card))


def spell_damage_parameters(card: dict, match: re.Match) -> SpellDamageParameters:
    return SpellDamageParameters(int(match['amount']), printed_cost(card))


def enters_tapped_parameters(card: dict, match: re.Match) -> EntersTappedParameters:
    return EntersTappedParameters()


@dataclass(frozen=True)
class AttacksEachCombatParameters:
    """`~ attacks each combat if able`: the shape has no parameters, so the compiled report is an empty record."""

    def compiled(self) -> dict:
        return {}


def attacks_each_combat_parameters(card: dict, match: re.Match) -> AttacksEachCombatParameters:
    return AttacksEachCombatParameters()


@dataclass(frozen=True)
class CantBeBlockedParameters:
    """`~ can't be blocked`: the shape has no parameters, so the compiled report is an empty record."""

    def compiled(self) -> dict:
        return {}


def cant_be_blocked_parameters(card: dict, match: re.Match) -> CantBeBlockedParameters:
    return CantBeBlockedParameters()


@dataclass(frozen=True)
class CantBlockParameters:
    """The intrinsic blocking restriction has no numeric parameters."""

    def compiled(self) -> dict:
        return {}


def cant_block_parameters(card: dict, match: re.Match) -> CantBlockParameters:
    return CantBlockParameters()


@dataclass(frozen=True)
class BlockOnlyFlyingParameters:
    """The flying-only blocking restriction has no numeric parameters."""

    def compiled(self) -> dict:
        return {}


def block_only_flying_parameters(card: dict, match: re.Match) -> BlockOnlyFlyingParameters:
    return BlockOnlyFlyingParameters()


@dataclass(frozen=True)
class CyclingParameters:
    """The ordinary mana cost paid to discard this card from hand and draw one."""
    cost: tuple[str, ...]

    def __post_init__(self):
        _validate_cost(self.cost, 'cycling')

    def pool(self, activations: int = 1) -> dict[str, int]:
        return pool(self.cost, activations)

    def compiled(self) -> dict:
        return {'cost': list(self.cost)}


def cycling_parameters(card: dict, match: re.Match) -> CyclingParameters:
    return CyclingParameters(tuple(SYMBOL.findall(match['cost'])))


@dataclass(frozen=True)
class MorphParameters:
    """A face-down cast at three, optionally followed by the printed face-up payment."""
    power: int
    toughness: int
    cost: tuple[str, ...]

    def __post_init__(self):
        _validate_stats(self.power, self.toughness, 'morph')
        _validate_cost(self.cost, 'morph')

    def pool(self, activations: int = 2) -> dict[str, int]:
        if activations not in (1, 2):
            raise ValueError('morph template needs a cast and at most one face-up action')
        return pool(('{3}', *(self.cost if activations == 2 else ())))

    def compiled(self) -> dict:
        return {'cost': list(self.cost)}


def morph_parameters(card: dict, match: re.Match) -> MorphParameters:
    return MorphParameters(int(card['power']), int(card['toughness']), tuple(SYMBOL.findall(match['cost'])))


@dataclass(frozen=True)
class Shape:
    name: str
    pattern: re.Pattern
    # The local case-language ability the template's generic subject prints, after its `activated` or
    # `trigger` keyword; the mutant removes that statement.
    ability: str
    # The class compiler's report field carrying the compiled parameters.
    field: str
    parameters: Callable[[dict, re.Match], object]
    # The keyword actions the source's keyword list may name for this text (Scryfall lists `Regenerate` and,
    # for the reminder text, `Heal`); anything else in that list is a keyword ability the text does not print.
    source_keywords: frozenset[str] = frozenset()
    # The card kinds (`kind_of`) whose whole text this shape may be.
    kinds: frozenset[str] = frozenset({'creature'})
    # What the mutant prints in the ability's place when the subject cannot exist without one: a spell with no
    # program is an engine fault, not a failing case, so a spell mutant keeps an inert effect instead.
    inert: str | None = None
    # The derivation of a matched card's case from a template and its check, `(template, check, subject,
    # parameters) -> (mtg, check)`; None for the shapes `card_class_numeric` derives.
    derive: Callable[[str, str, str, object], tuple[str, str]] | None = None
    # The registry `variant` a card's parameters select, when the shape's templates differ by a bound word
    # (the recipient of damage): a template row with a variant serves only cards binding it.
    variant: Callable[[object], str | None] = lambda parameters: None
    # The event a triggered shape's ability waits for (`source_enters`); None for the others. Two triggered
    # units on one event are refused: no template scripts their order on the stack.
    event: str | None = None
    # The source keywords the class compiler compiles into this unit instead of listing them as keywords
    # (`Equip` becomes an activated ability), so the compiled keyword list omits them while the source's
    # names them; `card_class_cases.compiled_coverage` sets them aside when it compares the two.
    absorbed_keywords: frozenset[str] = frozenset()


@dataclass(frozen=True)
class Match:
    """The one shape a card's whole text is, with the parameters its pattern bound."""
    shape: Shape
    parameters: object


ACTIVATED_PUMP = Shape(
    'activated-pump',
    re.compile(COST + r': ~ gets (?P<power>' + SIGNED + r')/(?P<toughness>' + SIGNED + r') until end of turn\.'
               r'(?P<once> Activate only once each turn\.)?'),
    'self_pump_until_end_of_turn', 'activated_pump', pump_parameters)
ACTIVATED_REGENERATE = Shape(
    'activated-regenerate', re.compile(COST + r': Regenerate ~\.'),
    'self_regenerate', 'activated_regenerate', regenerate_parameters, frozenset({'regenerate', 'heal'}))

ACTIVATED_TAP_TARGET = Shape(
    'activated-tap-target', re.compile(COST + r', \{T\}: Tap target creature\.'),
    'set_tapped', 'activated_tap_target', tap_target_parameters)
# The generic subject prints `mana add COLOR`; `add` is the operation the mutant loses.
ACTIVATED_TAP_MANA = Shape(
    'activated-tap-mana', re.compile(r'\{T\}: Add \{(?P<mana>[WUBRGC])\}\.'),
    'add', 'activated_tap_mana', tap_mana_parameters, kinds=frozenset({'creature', 'land'}))
ACTIVATED_TAP_MANA_ANY_COLOR = Shape(
    'activated-tap-mana-any-color', re.compile(r'\{T\}: Add one mana of any color\.'),
    'add', 'activated_tap_mana_any_color', tap_mana_any_color_parameters,
    kinds=frozenset({'creature', 'land', 'artifact'}))
ACTIVATED_TAP_MANA_CHOICE = Shape(
    'activated-tap-mana-choice', re.compile(r'\{T\}: Add \{(?P<first>[WUBRG])\} or \{(?P<second>[WUBRG])\}\.'),
    'add', 'activated_tap_mana_choice', tap_mana_choice_parameters,
    kinds=frozenset({'creature', 'land', 'artifact'}))
def tap_mana_damage_parameters(card: dict, match: re.Match) -> TapManaDamageParameters:
    choices = tuple(COLORS) if match['any'] else (match['first'], match['second'])
    return TapManaDamageParameters(choices, int(match['amount']))


ACTIVATED_TAP_MANA_DAMAGE = Shape(
    'activated-tap-mana-damage',
    re.compile(r'\{T\}: Add (?:\{(?P<first>[WUBRG])\} or \{(?P<second>[WUBRG])\}|(?P<any>one mana of any color))\. '
               r'(?:This land|~) deals (?P<amount>[1-9][0-9]*) damage to you\.'),
    'add', 'activated_tap_mana_damage', tap_mana_damage_parameters, kinds=frozenset({'land'}))
INERT_SPELL = 'spell gain_life 0;'
SPELL_DRAW = Shape(
    'draw-a-card', re.compile(r'Draw a card\.'),
    'controller_draw', 'spell_draw', spell_draw_parameters,
    kinds=frozenset({'spell'}), inert='spell add_mana colorless 1;')
SPELL_PUMP_DRAW = Shape(
    'spell-pump-draw',
    re.compile(r'Target creature gets (?P<power>' + SIGNED + r')/(?P<toughness>' + SIGNED
               + r') until end of turn\.[ \n]Draw a card\.'),
    'cantrip', 'spell_pump_draw', spell_draw_parameters,
    kinds=frozenset({'spell'}), inert='spell pump_until_end_of_turn 1 1;')
SPELL_DAMAGE_DRAW = Shape(
    'spell-damage-draw', re.compile(r'~ deals (?P<damage>[1-9][0-9]*) damage to any target\.[ \n]Draw a card\.'),
    'cantrip', 'spell_damage_draw', spell_draw_parameters,
    kinds=frozenset({'spell'}), inert='spell deal_damage target 1;')
SPELL_PUMP_CONTROLLED = Shape(
    'spell-pump-controlled',
    re.compile(r'Creatures you control get (?P<power>\+[0-9]+)/(?P<toughness>\+[0-9]+) until end of turn\.'),
    'pump_until_end_of_turn', 'spell_pump_controlled', spell_pump_controlled_parameters, kinds=frozenset({'spell'}),
    inert=INERT_SPELL)
SPELL_PUMP_TARGET = Shape(
    'spell-pump-target',
    re.compile(r'Target creature gets (?P<power>' + SIGNED + r')/(?P<toughness>' + SIGNED + r') until end of turn\.'),
    'pump_until_end_of_turn', 'spell_pump_target', spell_pump_parameters, kinds=frozenset({'spell'}),
    inert=INERT_SPELL)
SPELL_PUMP_TRAMPLE = Shape(
    'spell-pump-trample',
    re.compile(r'Target creature gets (?P<power>\+[0-9]+)/(?P<toughness>\+[0-9]+) '
               r'and gains trample until end of turn\.'),
    'pump_until_end_of_turn', 'spell_pump_trample', spell_pump_trample_parameters,
    kinds=frozenset({'spell'}), inert=INERT_SPELL)
SPELL_DAMAGE_ANY_TARGET = Shape(
    'spell-damage-any-target', re.compile(r'~ deals (?P<amount>[1-9][0-9]*) damage to any target\.'),
    'deal_damage', 'spell_damage_any_target', spell_damage_parameters, kinds=frozenset({'spell'}), inert=INERT_SPELL)
LAND_ENTERS_TAPPED = Shape(
    'land-enters-tapped', re.compile(r'This land enters tapped\.'),
    'enters_tapped', 'enters_tapped', enters_tapped_parameters, kinds=frozenset({'land'}))
# The generic subject prints `static attacks_each_combat_if_able`; the template's attack omits it, which the
# requirement makes illegal, so the mutant without the statement passes the omission and fails the check.
ATTACKS_EACH_COMBAT = Shape(
    'attacks-each-combat', re.compile(r'~ attacks each combat if able\.'),
    'attacks_each_combat_if_able', 'attacks_each_combat', attacks_each_combat_parameters)
# The generic subject prints `static cant_be_blocked`; the template blocks it, which the prohibition makes
# illegal, so the mutant without the statement is blocked legally and fails the check.
CANT_BE_BLOCKED = Shape(
    'cant-be-blocked', re.compile(r"~ can't be blocked\."),
    'cant_be_blocked', 'cant_be_blocked', cant_be_blocked_parameters)
CANT_BLOCK = Shape(
    'cant-block', re.compile(r"~ can't block\."),
    'cant_block', 'cant_block', cant_block_parameters)
BLOCK_ONLY_FLYING = Shape(
    'this-creature-can-block-only-creatures-with-4bec72', re.compile(r'~ can block only creatures with flying\.'),
    'can_block_only_flying', 'block_only_flying', block_only_flying_parameters)
CYCLING = Shape(
    'cycling', re.compile(r'Cycling ' + COST), 'cycling', 'cycling', cycling_parameters,
    source_keywords=frozenset({'cycling'}), kinds=frozenset({'creature', 'land', 'spell'}),
    absorbed_keywords=frozenset({'cycling'}))
MORPH = Shape(
    'morph', re.compile(r'Morph ' + COST), 'morph', 'morph', morph_parameters,
    source_keywords=frozenset({'morph'}), absorbed_keywords=frozenset({'morph'}))

SHAPES = {shape.name: shape for shape in (ACTIVATED_PUMP, ACTIVATED_REGENERATE, ACTIVATED_TAP_TARGET,
                                          ACTIVATED_TAP_MANA, ACTIVATED_TAP_MANA_ANY_COLOR, ACTIVATED_TAP_MANA_CHOICE, ACTIVATED_TAP_MANA_DAMAGE,
                                          SPELL_DRAW, SPELL_PUMP_DRAW, SPELL_DAMAGE_DRAW,
                                          SPELL_PUMP_CONTROLLED, SPELL_PUMP_TARGET, SPELL_PUMP_TRAMPLE, SPELL_DAMAGE_ANY_TARGET,
                                          LAND_ENTERS_TAPPED, ATTACKS_EACH_COMBAT, CANT_BE_BLOCKED, CANT_BLOCK, BLOCK_ONLY_FLYING, CYCLING, MORPH)}


def kind_of(card: dict) -> str | None:
    """The card kind a shape may cover: a creature (artifact, enchantment or not), a land (artifact or not), a spell (an
    instant or a sorcery, alone), an equipment (an Artifact with the Equipment subtype, alone), or an artifact; None for any
    other type line, for a creature without whole-number stats and for any other kind with stats."""
    left, _, right = (card.get('type_line') or '').partition('\u2014')
    types = sorted(word for word in left.split() if word not in SUPERTYPES)
    stats = [str(card.get(key) or '') for key in ('power', 'toughness')]
    if types in (['Creature'], ['Artifact', 'Creature'], ['Creature', 'Enchantment']):
        return 'creature' if all(re.fullmatch(r'-?\d+', value) for value in stats) else None
    if any(stats):
        return None
    if types in (['Land'], ['Artifact', 'Land']):
        return 'land'
    if types in (['Instant'], ['Sorcery']):
        return 'spell'
    if types == ['Artifact'] and 'Equipment' in right.split():
        return 'equipment'
    if types == ['Artifact']:
        return 'artifact'
    return None


def extend(*modules) -> None:
    """Add other modules' shapes (their `SHAPES`) to this table; a name is defined once.

    A shape module imports this one for `Shape`, and this module imports it below so `match` sees every
    shape whichever is imported first: a module still initializing has no `SHAPES` yet and registers
    itself at its end, and a shape already registered is skipped.
    """
    for module in modules:
        for name, shape in (getattr(module, 'SHAPES', None) or {}).items():
            if name != shape.name or (name in SHAPES and SHAPES[name] is not shape):
                raise ValueError(f'shape {name} is defined twice')
            SHAPES[name] = shape


def normalized(card: dict) -> str:
    """The card's text with reminder text dropped and its self-references read as `~`; line breaks stay."""
    text = re.sub(r'\([^)]*\)', '', card.get('oracle_text') or '')
    text = '\n'.join(re.sub(r'[ \t]+', ' ', line).strip() for line in text.splitlines()).strip()
    name = card.get('name') or ''
    if name:
        text = text.replace(name, '~')
    return re.sub(r'\b[Tt]his creature\b', '~', text)


def paragraphs(card: dict) -> list[str]:
    """The normalized text's nonempty lines: the class compiler's source clauses, in the order its display
    positions (the case language's `ability printed N`, one-based) number them. A keyword line takes a
    position like any other."""
    return [line for line in normalized(card).split('\n') if line]


def paragraph_matches(card: dict, text: str) -> list[Match | None]:
    """Each shape of the card's kind whose pattern the paragraph `text` fullmatches, with its parameters, or
    None in its place when they are out of bounds."""
    kind = kind_of(card)
    found = []
    for shape in SHAPES.values():
        if kind not in shape.kinds:
            continue
        bound = shape.pattern.fullmatch(text)
        if bound is not None:
            try:
                found.append(Match(shape, shape.parameters(card, bound)))
            except ValueError:
                found.append(None)
    return found


def match(card: dict) -> Match | None:
    """The one shape the card's whole text is, with its parameters, or None (also when they are out of bounds)."""
    text = normalized(card)
    kind = kind_of(card)
    for shape in SHAPES.values():
        if kind not in shape.kinds:
            continue
        found = shape.pattern.fullmatch(text)
        if found is not None:
            try:
                return Match(shape, shape.parameters(card, found))
            except ValueError:
                return None
    return None


# The shape modules that plug in here: the triggered families (card_class_triggers) and Equipment
# (card_class_equipment).
import card_class_equipment as _equipment  # noqa: E402
import card_class_triggers as _triggers  # noqa: E402

extend(_triggers, _equipment)
