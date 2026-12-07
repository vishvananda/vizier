"""Shape templates for Equipment: the plain bonus Equipment whose whole text is its static bonus and its Equip cost.

The equip family (CR 702.6) landed on 2026-09-27 with 597 pending cards, none a creature printing only
keywords, so its registry entry declared `"template": "none"`. Among the cards that registration alone
unlocked, the commonest whole text by far is two paragraphs:

    Equipped creature gets +N/+N.
    Equip {N}

That is a shape here (`card_class_shapes`): its pattern binds the bonus and the equip cost, and a card with
a granted keyword ("and has flying"), a second sentence or a colored equip cost that the pattern does not
read is outside it. The subject is a new card kind, `equipment` (`kind_of`): a card whose types are exactly
Artifact with the Equipment subtype and no stats. Its characteristics case asserts it on the battlefield
without power or toughness, as the generic characteristics case already does for any permanent.

**The generic subject's abilities.** The template's generic Equipment prints the case language's two
statements, in this order, so the static is the face's first ability and Equip its second:

    static modify_power_toughness P T where attached_creature;
    activated equip_target_creature { mana_cost = [generic N]; }

The mutant replaces the static with a +0/+0 bonus (`Shape.inert`), so the Equip it activates as the face's
second ability is still there and the creature the template equips keeps its printed stats, which fails the
check on the outcome and not on a missing ability; the equip activation itself is proven by the family's
own foundation cases.

**The generated case.** The template places its generic Equipment and a generic creature with constant stats
on A's battlefield, pays the equip cost from a stated pool equal to that cost, activates the Equipment's
second printed ability targeting the creature, and asserts the creature's stats plus the bonus. The derivation
rewrites the pool to the real card's equip cost and moves the two stat assertions to the creature's printed
stats plus the real card's bonus. The Equipment prints its static first and Equip second on every card the
pattern reads, so `ability printed 2` addresses the real card's Equip as it addresses the generic's, and the
unit's face position is 1 (`card_class_cases.printed_position` leaves it).

**The compiled reading.** The class compiler reports the two compiled abilities of an Equipment kind card as
one `equip-pump` unit at index 1 (`class_coverage.rs`, `vizier_content_magic::decode_equip_pump`), with the cost
symbols and the bonus. The compiler compiles Equip as an activated ability, not a keyword, and whether its
report also lists `Equip` among the keywords depends on the clause's reminder text (`compiler_equip::
normalized_keywords` strips the keyword only when the bare `Equip {N}` clause parses), while the source
always lists it: `Shape.absorbed_keywords` names the source keyword the compiled unit absorbs, and
`card_class_cases.compiled_coverage` compares both keyword lists without it. The unit itself, cost and bonus,
is the reading that must agree.
"""
from __future__ import annotations

from dataclasses import dataclass
import re

from mtg_compliance.check_format import deserialize_check
from mtg_compliance.messages import ExpectedResult, FactKind
from mtg_compliance.syntax import parse_document

import card_class_shapes as shapes
from card_class_numeric import (_block, _fields, _head, _mana_cost, _only_action, _placement, _pool,
                                _printed_stats, _rewritten_stats)

I64_MIN, I64_MAX = shapes.I64_MIN, shapes.I64_MAX
# The printed stats of the template's generic creature, which the real card's bonus must keep alive.
TEMPLATE_HOST_TOUGHNESS = 2
# The case-language statements the generic Equipment prints, in face order.
BONUS_ABILITY = 'modify_power_toughness'
EQUIP_ABILITY = 'equip_target_creature'


@dataclass(frozen=True)
class EquipPumpParameters:
    """`Equipped creature gets +P/+T. / Equip {cost}` on an Equipment with no stats."""
    power_change: int
    toughness_change: int
    cost: tuple[str, ...]

    def __post_init__(self):
        if type(self.power_change) is not int or type(self.toughness_change) is not int:
            raise ValueError('invalid equip-pump subject')
        if (not I64_MIN <= self.power_change <= I64_MAX - TEMPLATE_HOST_TOUGHNESS
                or not 1 - TEMPLATE_HOST_TOUGHNESS <= self.toughness_change <= I64_MAX - TEMPLATE_HOST_TOUGHNESS):
            raise ValueError("equip-pump bonus must keep the template's equipped creature alive within checked "
                             'arithmetic')
        shapes._validate_cost(self.cost, 'equip-pump')

    def pool(self, activations: int = 1) -> dict[str, int]:
        return shapes.pool(self.cost, activations)

    def compiled(self) -> dict:
        """The class compiler's `equip_pump` report for a card printing exactly these parameters."""
        return {'cost': list(self.cost), 'power': self.power_change, 'toughness': self.toughness_change}


def equip_pump_parameters(card: dict, match: re.Match) -> EquipPumpParameters:
    return EquipPumpParameters(int(match['power']), int(match['toughness']), tuple(shapes.SYMBOL.findall(match['cost'])))


def _generic_bonus(fields) -> tuple[tuple[int, int], dict[str, int]]:
    """The generic Equipment's bonus and equip cost, from exactly its static bonus and then its Equip."""
    abilities = _block(fields, ('abilities',))
    heads = [_head(ability) for ability in abilities]
    if (len(abilities) != 2 or heads[0][:2] != ('static', BONUS_ABILITY) or heads[1][:2] != ('activated', EQUIP_ABILITY)
            or abilities[0].children is not None):
        raise ValueError(f'equip-pump template subject needs only a static {BONUS_ABILITY} and then an activated '
                         f'{EQUIP_ABILITY}')
    bonus = heads[0][2:]
    if (len(bonus) != 4 or any(type(value) is not int for value in bonus[:2]) or bonus[2:] != ('where', 'attached_creature')
            or 0 in bonus[:2]):
        raise ValueError('equip-pump template needs a nonzero generic bonus where attached_creature so each stat '
                         'assertion is unambiguous')
    return (bonus[0], bonus[1]), _mana_cost(abilities[1].children or ())


def equip_pump_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card's equip cost in the pool and the equipped creature's stats moved by the
    real card's bonus.

    The generic Equipment prints its static bonus and then its Equip, is placed once on the battlefield and
    equips, as the template's one action, a creature the state places from a definition with constant stats;
    the check asserts that creature's printed numbers plus the generic bonus, and the generated case asserts
    them plus the real card's.
    """
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    (power_change, toughness_change), generic_cost = _generic_bonus(fields)
    alias = _placement(document, subject, 'battlefield')
    rest = _only_action(document, ('A', 'activate', '$' + alias, 'ability', 'printed'), 'equip-pump')
    if len(rest) != 3 or rest[0] != 2 or rest[1] != 'targeting' or not str(rest[2]).startswith('$'):
        raise ValueError("equip-pump template must activate its subject's second printed ability targeting one "
                         'placed creature')
    host = rest[2][1:]
    power, toughness = _printed_stats(document, host)
    if toughness + parameters.toughness_change < 1:
        raise ValueError("equip-pump card would kill the template's equipped creature, whose stats the case asserts")
    pool, stated = _pool(template)
    if stated != generic_cost:
        raise ValueError("equip-pump template pool must be its subject's equip cost paid once")
    if deserialize_check(check.encode(), '<equip-pump foundation>').result != ExpectedResult.LEGAL:
        raise ValueError('equip-pump template must prove a legal outcome')
    mtg = template[:pool.start()] + f'{pool["indent"]}mana A = {shapes.pool_text(parameters.pool())};' + template[pool.end():]
    mapping = {FactKind.CHARACTERISTICS_POWER: {power + power_change: power + parameters.power_change},
               FactKind.CHARACTERISTICS_TOUGHNESS: {toughness + toughness_change: toughness + parameters.toughness_change}}
    return mtg, _rewritten_stats(check, host, mapping, 'equip-pump')


# The compiler builds Equip from the keyword's generic cost alone (`compiler_equip::parse_clause`), so the
# pattern reads that cost and no other: the two readings agree on which cards are the shape.
EQUIP_COST = r'(?P<cost>\{[0-9]+\})'
EQUIP_PUMP = shapes.Shape(
    'equip-pump',
    re.compile(r'Equipped creature gets (?P<power>' + shapes.SIGNED + r')/(?P<toughness>' + shapes.SIGNED + r')\.\n'
               r'Equip ' + EQUIP_COST),
    BONUS_ABILITY, 'equip_pump', equip_pump_parameters, source_keywords=frozenset({'equip'}),
    kinds=frozenset({'equipment'}), inert=f'static {BONUS_ABILITY} 0 0 where attached_creature;',
    derive=equip_pump_case, absorbed_keywords=frozenset({'equip'}))

SHAPES = {shape.name: shape for shape in (EQUIP_PUMP,)}
