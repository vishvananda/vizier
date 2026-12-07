"""Bounded numeric subjects for the existing class-case generator.

Rampage changes exactly the subject's two typed stat expectations. A
player-damage template changes exactly the defending player's life, which the
subject's combat damage decides; a life-gain template changes exactly the
subject controller's life, which its lifelink decides. An activated-pump
template changes the mana pool that pays the real card's cost and the
subject's two stat expectations; a target-pump spell template changes the pool
and its target's two stat expectations; a damage spell template changes the
pool and the targeted player's life; a tap-mana template changes the one cost
its consumer asks for; an enters-tapped template changes nothing. The input
scenario and unrelated assertions remain owned by its executable foundation.
"""
from dataclasses import dataclass, replace
from functools import cache
import json
from pathlib import Path
import re

from mtg_compliance.check_format import deserialize_check, serialize_check
from mtg_compliance.messages import CompareOperator, ComparePredicate, ExpectedResult, FactKind, TypedValue
from mtg_compliance.syntax import parse_document

I64_MIN, I64_MAX = -(2**63), 2**63 - 1


def convoke_pool(mana_cost: str | None) -> dict[str, int]:
    """Pay every ordinary symbol but one with mana; the five-color helper pays the missing symbol."""
    symbols = re.findall(r'\{([^{}]+)\}', mana_cost or '')
    if not symbols or ''.join('{' + symbol + '}' for symbol in symbols) != mana_cost:
        raise ValueError('convoke class needs a nonzero ordinary mana cost')
    colors = {'W': 'white', 'U': 'blue', 'B': 'black', 'R': 'red', 'G': 'green'}
    pool = {color: 0 for color in colors.values()}
    generic = 0
    for symbol in symbols:
        if symbol in colors:
            pool[colors[symbol]] += 1
        elif symbol.isascii() and symbol.isdecimal() and int(symbol) <= I64_MAX:
            generic += int(symbol)
        else:
            raise ValueError('convoke class needs ordinary colored and generic symbols')
    if generic:
        pool['green'] += generic - 1
    else:
        missing = next((color for color, count in pool.items() if count), None)
        if missing is None:
            raise ValueError('convoke class cannot prove a zero-cost spell')
        pool[missing] -= 1
    if sum(pool.values()) > I64_MAX:
        raise ValueError('convoke class exceeds the bounded mana pool')
    return {color: count for color, count in pool.items() if count}


def convoke_case(template: str, check: str, subject: str, mana_cost: str | None) -> tuple[str, str]:
    """Keep the convoke scenario and assertions, deriving only the mana paid by the real card."""
    local = re.search(r'\bcard @' + re.escape(subject) + r' \{\s*name = [^\n]+;\s*mana_cost = \[generic 1\];', template)
    catalog = re.search(r'\bcard @' + re.escape(subject) + r' \{[^{}]*\bmana_cost = \[generic 3, colored white 1\];', template)
    if not (local or catalog):
        raise ValueError('convoke template subject needs its validated default cost')
    if len(re.findall(r'\bcard @' + re.escape(subject) + r' as \$[a-z]+', template)) != 1:
        raise ValueError('convoke template must place its subject once')
    if not re.search(r'\bA cast \$[a-z]+;', template):
        raise ValueError('convoke template must cast its subject')
    from card_class_shapes import pool_text
    replacement = 'mana A = ' + pool_text(convoke_pool(mana_cost)) + ';'
    expected_pool = r'\{\}' if local else r'\{ white: 1, green: 2 \}'
    changed, count = re.subn(r'\bmana A = ' + expected_pool + r';', replacement, template)
    if count != 1:
        raise ValueError('convoke template needs one empty fixture pool')
    return changed, check


@dataclass(frozen=True)
class RampageParameters:
    power: int
    toughness: int
    amount: int
    blockers: int

    def __post_init__(self):
        values = (self.power, self.toughness, self.amount, self.blockers)
        if (any(type(value) is not int for value in values)
                or not I64_MIN <= self.power <= I64_MAX
                or not 1 <= self.toughness <= I64_MAX
                or not 1 <= self.amount <= I64_MAX or self.blockers not in (1, 2, 3)):
            raise ValueError('invalid numeric Rampage subject')
        bonus = self.amount * (self.blockers - 1)
        if bonus > I64_MAX or max(self.power, self.toughness) + bonus > I64_MAX:
            raise ValueError('Rampage template exceeds checked integer arithmetic')

    def stats(self) -> dict[FactKind, int]:
        bonus = self.amount * (self.blockers - 1)
        return {FactKind.CHARACTERISTICS_POWER: self.power + bonus,
                FactKind.CHARACTERISTICS_TOUGHNESS: self.toughness + bonus}


def _head(statement):
    return tuple(token.value for token in statement.head)


def _block(statements, head):
    found = [statement for statement in statements if _head(statement) == head]
    if len(found) != 1 or found[0].children is None:
        raise ValueError('numeric template needs one ' + ' '.join(head) + ' block')
    return found[0].children


def _subject(template: str, subject: str, blockers: int) -> tuple[str, RampageParameters]:
    document = parse_document(template, 'input')
    definitions = _block(document.statements, ('definitions',))
    fields = _block(definitions, ('card', '@' + subject))
    stats = {}
    for name in ('power', 'toughness'):
        heads = [_head(field) for field in fields if _head(field)[:1] == (name,)]
        if len(heads) != 1 or len(heads[0]) != 3 or heads[0][1] != '=':
            raise ValueError('numeric template needs one constant ' + name)
        stats[name] = heads[0][2]
    abilities = _block(fields, ('abilities',))
    if len(abilities) != 1 or _head(abilities[0])[:2] != ('static', 'rampage') or len(abilities[0].head) != 3:
        raise ValueError('numeric template subject needs only intrinsic Rampage')
    original = RampageParameters(stats['power'], stats['toughness'], abilities[0].head[2].value, blockers)
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:2] == ('card', '@' + subject)]
    if len(placements) != 1 or len(placements[0].head) != 4 or _head(placements[0])[2] != 'as':
        raise ValueError('numeric template must place its subject once')
    alias = _head(placements[0])[3]
    if not isinstance(alias, str) or not alias.startswith('$'):
        raise ValueError('numeric template subject needs a runtime alias')
    actions = _block(document.statements, ('actions',))
    blocks = [_head(statement) for statement in actions if _head(statement)[1:2] == ('block',)]
    if len(blocks) != 1 or sum(blocks[0][i:i + 2] == ('->', alias) for i in range(len(blocks[0]) - 1)) != blockers:
        raise ValueError('numeric template blocker count differs from its contract')
    return alias[1:], original


def rampage_check(template: str, check: str, subject: str, parameters: RampageParameters) -> str:
    alias, original = _subject(template, subject, parameters.blockers)
    expected = deserialize_check(check.encode(), '<numeric foundation>')
    if expected.result != ExpectedResult.LEGAL:
        raise ValueError('numeric template must prove a legal outcome')
    before, after = original.stats(), parameters.stats()
    seen, predicates = set(), []
    for predicate in expected.final_assertions:
        if (isinstance(predicate, ComparePredicate) and predicate.fact.subject == alias
                and predicate.fact.kind in before):
            kind = predicate.fact.kind
            if (kind in seen or predicate.operator != CompareOperator.EQUAL
                    or predicate.expected != TypedValue('integer', before[kind])):
                raise ValueError('numeric template stat assertions differ from its contract')
            seen.add(kind)
            predicate = replace(predicate, expected=TypedValue('integer', after[kind]))
        predicates.append(predicate)
    if seen != set(before):
        raise ValueError('numeric template requires both subject stat assertions')
    return serialize_check(replace(expected, final_assertions=tuple(predicates))).decode()


def _player_life(statements, player: str) -> int:
    found = [statement for statement in statements if _head(statement) == ('player', player)]
    lives = [_head(field) for statement in found for field in statement.children or ()
             if _head(field)[:1] == ('life',)]
    if len(found) != 1 or len(lives) != 1 or len(lives[0]) != 3 or type(lives[0][2]) is not int:
        raise ValueError('player-damage template must state ' + player + "'s starting life once")
    return lives[0][2]


def player_damage_check(template: str, check: str, subject: str, power: int, player: str = 'B') -> str:
    """The template's check with the defending player's life lowered by the real card's power, not the generic's.

    The generic subject deals its power once to `player`, and the template asserts the resulting life. A real
    card substituted for it deals its own printed power, which must be positive (the case must distinguish a
    subject that deals no damage) and leave the player alive (a game that ends has no observation to compare).
    """
    def lowered(life: int, power: int) -> int:
        if not 1 <= power < life:
            raise ValueError("player-damage subject power must be positive and leave the player's life positive")
        return life - power
    return _life_check(template, check, subject, power, player, lowered, 'player-damage')


def life_gain_check(template: str, check: str, subject: str, power: int, player: str = 'A') -> str:
    """The template's check with the controller's life raised by the real card's power, not the generic's.

    The generic subject deals its power once with lifelink, and the template asserts its controller's resulting
    life. The real card's printed power must be positive: a subject that deals no damage gains nothing and would
    pass without lifelink.
    """
    def raised(life: int, power: int) -> int:
        if not 1 <= power <= I64_MAX - life:
            raise ValueError('life-gain subject power must be positive and keep the life total in range')
        return life + power
    return _life_check(template, check, subject, power, player, raised, 'life-gain')


def _life_check(template: str, check: str, subject: str, power: int, player: str, after, kind: str) -> str:
    """The check with `player`'s one life assertion moved from the generic subject's power to `power` by `after`."""
    document = parse_document(template, 'input')
    fields = _block(_block(document.statements, ('definitions',)), ('card', '@' + subject))
    heads = [_head(field) for field in fields if _head(field)[:1] == ('power',)]
    if len(heads) != 1 or len(heads[0]) != 3 or type(heads[0][2]) is not int:
        raise ValueError(kind + ' template needs one constant subject power')
    life = _player_life(_block(document.statements, ('state',)), player)
    if type(power) is not int:
        raise ValueError(kind + ' subject power must be a positive integer')
    return _rewritten_life(check, player, after(life, heads[0][2]), after(life, power), kind)


def _rewritten_life(check: str, player: str, generic: int, real: int, kind: str) -> str:
    """The check with `player`'s one life equality moved from `generic` to `real`."""
    expected = deserialize_check(check.encode(), f'<{kind} foundation>')
    if expected.result != ExpectedResult.LEGAL:
        raise ValueError(kind + ' template must prove a legal outcome')
    seen, predicates = 0, []
    for predicate in expected.final_assertions:
        if (isinstance(predicate, ComparePredicate) and predicate.fact.kind == FactKind.PLAYER_LIFE
                and predicate.fact.subject == player):
            if predicate.operator != CompareOperator.EQUAL or predicate.expected != TypedValue('integer', generic):
                raise ValueError(kind + " template life assertion differs from its generic subject's numbers")
            seen += 1
            predicate = replace(predicate, expected=TypedValue('integer', real))
        predicates.append(predicate)
    if seen != 1:
        raise ValueError(kind + " template must assert the player's life once")
    return serialize_check(replace(expected, final_assertions=tuple(predicates))).decode()


def _rewritten_stats(check: str, alias: str, mapping: dict, kind: str) -> str:
    """The check with `alias`'s power and toughness equalities mapped through `mapping`.

    `mapping` is {fact kind: {generic expected number: real expected number}}; an assertion outside it is a
    template whose numbers this derivation cannot follow, and both stats must be asserted.
    """
    expected = deserialize_check(check.encode(), f'<{kind} foundation>')
    if expected.result != ExpectedResult.LEGAL:
        raise ValueError(kind + ' template must prove a legal outcome')
    seen, predicates = set(), []
    for predicate in expected.final_assertions:
        if (isinstance(predicate, ComparePredicate) and predicate.fact.subject == alias
                and predicate.fact.kind in mapping):
            values = mapping[predicate.fact.kind]
            if predicate.operator != CompareOperator.EQUAL:
                raise ValueError(kind + ' template stat assertions must be equalities')
            if predicate.expected.kind != 'integer' or predicate.expected.value not in values:
                raise ValueError(kind + " template stat assertions must be the subject's printed or pumped number")
            seen.add(predicate.fact.kind)
            predicate = replace(predicate, expected=TypedValue('integer', values[predicate.expected.value]))
        predicates.append(predicate)
    if seen != set(mapping):
        raise ValueError(kind + ' template requires both subject stat assertions')
    return serialize_check(replace(expected, final_assertions=tuple(predicates))).decode()


ACTIVATION = ('activate',)
POOL = re.compile(r'^(?P<indent>[ \t]*)mana (?P<player>[A-Z]) = \{(?P<pool>[^}]*)\};[ \t]*$', re.M)
POOL_ENTRY = re.compile(r'^(white|blue|black|red|green|colorless): ([0-9]+)$')


def _mana_cost(statements) -> dict[str, int]:
    """The one `mana_cost` among `statements` (an ability's options, or a spell's fields) as the pool paying it once."""
    from card_class_shapes import POOL_ORDER
    costs = [_head(field) for field in statements if _head(field)[:2] == ('mana_cost', '=')]
    if len(costs) != 1 or costs[0][2:3] != ('[',) or costs[0][-1] != ']':
        raise ValueError('pump template needs one mana_cost list on its subject ability')
    found: dict[str, int] = {}
    if len(costs[0]) == 4:
        raise ValueError('pump template subject must pay mana for its pump')
    for part in ' '.join(str(token) for token in costs[0][3:-1]).split(','):
        words = part.split()
        if len(words) == 3 and words[0] == 'colored' and words[1] in POOL_ORDER[:-1] and words[2].isdigit():
            found[words[1]] = found.get(words[1], 0) + int(words[2])
        elif len(words) == 2 and words[0] == 'generic' and words[1].isdigit():
            found['colorless'] = found.get('colorless', 0) + int(words[1])
        else:
            raise ValueError('pump template cost must be colored and generic mana only')
    if not found:
        raise ValueError('pump template subject must pay mana for its pump')
    return {name: found[name] for name in POOL_ORDER if found.get(name)}


def _pool(text: str) -> tuple[re.Match, dict[str, int]]:
    pools = [pool for pool in POOL.finditer(text) if pool['player'] == 'A']
    if len(pools) != 1:
        raise ValueError("pump template must state player A's mana pool once")
    found = {}
    for entry in pools[0]['pool'].split(','):
        match = POOL_ENTRY.fullmatch(entry.strip())
        if match is None or match[1] in found:
            raise ValueError('pump template pool must list each mana kind once')
        found[match[1]] = int(match[2])
    return pools[0], found


def _activation_subject(template: str, subject: str, parameters, ability: str, operands,
                        taps_source: bool = False) -> tuple[str, tuple[int, int], tuple, bool, int]:
    """(alias, generic (power, toughness), the ability's operands, once-each-turn option, activations).

    The generic subject prints only `activated ABILITY` whose operands are `operands` integers or satisfy it
    when it is a predicate, taps itself as `taps_source` says, is placed once, and pays from player A's stated
    pool, which must be its cost paid once per activation of that ability.
    """
    document = parse_document(template, 'input')
    fields = _block(_block(document.statements, ('definitions',)), ('card', '@' + subject))
    stats = {}
    for name in ('power', 'toughness'):
        heads = [_head(field) for field in fields if _head(field)[:1] == (name,)]
        if len(heads) != 1 or len(heads[0]) != 3 or heads[0][1] != '=' or type(heads[0][2]) is not int:
            raise ValueError('pump template needs one constant ' + name)
        stats[name] = heads[0][2]
    abilities = _block(fields, ('abilities',))
    found = _head(abilities[0])[2:] if abilities else ()
    if (len(abilities) != 1 or _head(abilities[0])[:2] != ('activated', ability)
            or (len(found) != operands or any(type(value) is not int for value in found)
                if type(operands) is int else not operands(found))):
        raise ValueError(f'template subject needs only the {ability} ability with its expected operands')
    operands = found
    taps = [_head(field) for field in abilities[0].children or () if _head(field)[:1] == ('taps_source',)]
    if taps_source != (len(taps) == 1 and taps[0][1:] in (('=', True), ('=', 'true'))):
        raise ValueError('template subject must tap itself exactly when the shape pays {T}')
    options = [_head(field) for field in abilities[0].children or () if _head(field)[:1] == ('once_each_turn',)]
    if len(options) > 1 or (options and options[0][1:] not in (('=', True), ('=', 'true'))):
        raise ValueError('pump template once_each_turn option must be true when present')
    once = bool(options)
    if once and not parameters.once_each_turn:
        raise ValueError('a once-each-turn template needs a once-each-turn card')
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:2] == ('card', '@' + subject)]
    if len(placements) != 1 or len(placements[0].head) != 4 or _head(placements[0])[2] != 'as':
        raise ValueError('pump template must place its subject once')
    alias = _head(placements[0])[3]
    if not isinstance(alias, str) or not alias.startswith('$'):
        raise ValueError('pump template subject needs a runtime alias')
    actions = _block(document.statements, ('actions',))
    activations = sum(_head(action)[:6] == ('A', 'activate', alias, 'ability', 'printed', 1) for action in actions)
    if activations < 1:
        raise ValueError("pump template must activate its subject's printed ability")
    _, pool = _pool(template)
    generic = _mana_cost(abilities[0].children or ())
    if pool != {name: amount * activations for name, amount in generic.items()}:
        raise ValueError('template pool must be its subject cost paid once per activation')
    return alias[1:], (stats['power'], stats['toughness']), operands, once, activations


def _paid(template: str, parameters, activations: int) -> str:
    """The template with player A's pool paying the real card's cost once per activation."""
    from card_class_shapes import pool_text
    pool, _ = _pool(template)
    return template[:pool.start()] + f'{pool["indent"]}mana A = {pool_text(parameters.pool(activations))};' + template[pool.end():]


def pump_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card's cost in the pool and its printed stats, with or without its change.

    The generic subject's stat assertions are each either its printed number or its pumped number; the real
    card's take the same side with its own numbers. The template's nonzero generic changes keep the two apart.
    An `illegal` template (a rejected second activation) has no assertions and keeps its check.
    """
    from card_class_shapes import ACTIVATED_PUMP
    alias, (power, toughness), (power_change, toughness_change), _, activations = _activation_subject(
        template, subject, parameters, ACTIVATED_PUMP.ability, 2)
    if 0 in (power_change, toughness_change):
        raise ValueError('pump template needs nonzero generic changes so each stat assertion is unambiguous')
    mtg = _paid(template, parameters, activations)
    if deserialize_check(check.encode(), '<pump foundation>').result != ExpectedResult.LEGAL:
        return mtg, check
    mapping = {FactKind.CHARACTERISTICS_POWER: {power: parameters.power,
                                                power + power_change: parameters.power + parameters.power_change},
               FactKind.CHARACTERISTICS_TOUGHNESS: {
                   toughness: parameters.toughness,
                   toughness + toughness_change: parameters.toughness + parameters.toughness_change}}
    return mtg, _rewritten_stats(check, alias, mapping, 'pump')


def morph_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Keep masked identity and the pending stack; derive the reveal's payment and printed stats."""
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    ability = _only_ability(fields, ('activated', 'morph'), 'morph')
    stats = {name: next(_head(field)[2] for field in fields if _head(field)[:1] == (name,))
             for name in ('power', 'toughness')}
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    face_down = len(actions) == 1
    alias = _placement(document, subject, 'hand')
    expected_actions = ([('A', 'activate', '$still_down', 'ability', 'printed', 1)] if face_down else
                        [('A', 'activate', '$turned_up', 'ability', 'printed', 1),
                         ('A', 'cast', "Tormod's Crypt", 'as', '$probe', 'hold'),
                         ('A', 'activate', '$turned_up', 'ability', 'printed', 1, 'hold')])
    old_probe = ('A', 'cast', '@probe', 'as', '$probe', 'targeting', '$turned_up', 'hold')
    valid_actions = actions == expected_actions
    if not face_down and len(actions) == 3 and actions[1] == old_probe:
        valid_actions = actions[0] == expected_actions[0] and actions[2] == expected_actions[2]
    if alias != ('still_down' if face_down else 'turned_up') or not valid_actions:
        raise ValueError('morph template needs a cast, optionally followed by a reveal over the pending probe')
    _, stated = _pool(template)
    expected = {} if face_down else _mana_cost(ability.children or ())
    expected['colorless'] = expected.get('colorless', 0) + 3
    if stated != expected:
        raise ValueError('morph template pool must pay the cast and any reveal')
    if deserialize_check(check.encode(), '<morph foundation>').result != ExpectedResult.LEGAL:
        raise ValueError('morph template must prove a legal outcome')
    mtg = _paid(template, parameters, 1 if face_down else 2)
    if face_down:
        return mtg, check
    mapping = {FactKind.CHARACTERISTICS_POWER: {stats['power']: parameters.power},
               FactKind.CHARACTERISTICS_TOUGHNESS: {stats['toughness']: parameters.toughness}}
    return mtg, _rewritten_stats(check, 'turned_up', mapping, 'morph')


def cycling_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Pay the bound cycling cost; preserve the discard and one-card draw assertions."""
    document = parse_document(template, 'input')
    ability = _only_ability(_fields(document, subject), ('activated', 'cycling'), 'cycling')
    alias = _placement(document, subject, 'hand')
    if _only_action(document, ('A', 'activate', '$' + alias, 'ability', 'printed'), 'cycling') != (1,):
        raise ValueError('cycling template must activate its first printed ability')
    _, stated = _pool(template)
    if stated != _mana_cost(ability.children or ()):
        raise ValueError('cycling template pool must pay its subject cost once')
    _no_stats(check, 'cycling')
    if deserialize_check(check.encode(), '<cycling foundation>').result != ExpectedResult.LEGAL:
        raise ValueError('cycling template must prove a legal outcome')
    return _paid(template, parameters, 1), check


def regenerate_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card's cost in the pool; the check, which reads no stat, is the template's."""
    from card_class_shapes import ACTIVATED_REGENERATE
    _, _, _, _, activations = _activation_subject(template, subject, parameters, ACTIVATED_REGENERATE.ability, 0)
    _no_stats(check, 'regenerate')
    return _paid(template, parameters, activations), check


def attacks_each_combat_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template unchanged: a creature whose only ability is the attack requirement, on the battlefield since
    before the turn, and one attack declaration that omits it, which the check must reject.

    The real card takes the generic subject's place with its own stats; nothing in the case reads them.
    """
    from card_class_shapes import ATTACKS_EACH_COMBAT
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    ability = _only_ability(fields, ('static', ATTACKS_EACH_COMBAT.ability), 'attacks-each-combat')
    if len(_head(ability)) != 2 or ability.children:
        raise ValueError('attacks-each-combat template subject needs only `static attacks_each_combat_if_able`')
    if [_head(field) for field in fields if _head(field)[:1] == ('types',)] != [('types', '=', '[', 'creature', ']')]:
        raise ValueError('attacks-each-combat template subject must be a creature')
    _placement(document, subject, 'battlefield')
    if _only_action(document, ('A', 'attack', '[', ']', 'at', 'B', 'hold'), 'attacks-each-combat') != ():
        raise ValueError('attacks-each-combat template must declare one attack omitting its subject and do nothing else')
    expected = deserialize_check(check.encode(), '<attacks-each-combat foundation>')
    if expected.result != ExpectedResult.ILLEGAL or expected.final_assertions:
        raise ValueError('attacks-each-combat template must reject the omission and assert nothing else')
    return template, check


def cant_be_blocked_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template unchanged: a creature whose only ability is the block prohibition attacks alone, one
    blocker blocks it, and the check must reject the block.

    The real card takes the generic subject's place with its own stats; nothing in the case reads them.
    """
    from card_class_shapes import CANT_BE_BLOCKED
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    ability = _only_ability(fields, ('static', CANT_BE_BLOCKED.ability), 'cant-be-blocked')
    if len(_head(ability)) != 2 or ability.children:
        raise ValueError('cant-be-blocked template subject needs only `static cant_be_blocked`')
    if [_head(field) for field in fields if _head(field)[:1] == ('types',)] != [('types', '=', '[', 'creature', ']')]:
        raise ValueError('cant-be-blocked template subject must be a creature')
    alias = '$' + _placement(document, subject, 'battlefield')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    if (len(actions) != 2 or actions[0] != ('A', 'attack', '[', alias, ']', 'at', 'B', 'hold')
            or actions[1][:3] != ('B', 'block', '[') or actions[1][4:] != ('->', alias, ']')):
        raise ValueError('cant-be-blocked template must attack with its subject alone, block it once and do nothing else')
    expected = deserialize_check(check.encode(), '<cant-be-blocked foundation>')
    if expected.result != ExpectedResult.ILLEGAL or expected.final_assertions:
        raise ValueError('cant-be-blocked template must reject the block and assert nothing else')
    return template, check


def cant_block_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Reject the subject's block without reading either creature's stats or combat outcome."""
    from card_class_shapes import CANT_BLOCK
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    ability = _only_ability(fields, ('static', CANT_BLOCK.ability), 'cant-block')
    if len(_head(ability)) != 2 or ability.children:
        raise ValueError('cant-block template subject needs only `static cant_block`')
    if [_head(field) for field in fields if _head(field)[:1] == ('types',)] != [('types', '=', '[', 'creature', ']')]:
        raise ValueError('cant-block template subject must be a creature')
    alias = '$' + _placement(document, subject, 'battlefield')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    if (len(actions) != 2 or actions[0][:3] != ('A', 'attack', '[')
            or actions[0][4:] != (']', 'at', 'B', 'hold')
            or actions[1] != ('B', 'block', '[', alias, '->', actions[0][3], ']')):
        raise ValueError('cant-block template must attack once, block with its subject and do nothing else')
    expected = deserialize_check(check.encode(), '<cant-block foundation>')
    if expected.result != ExpectedResult.ILLEGAL or expected.final_assertions:
        raise ValueError('cant-block template must reject the block and assert nothing else')
    return template, check


@cache
def _catalog_ground_creature(name: str) -> bool:
    path = Path(__file__).resolve().parents[1] / "fixtures/cards/supported-playtest.jsonl"
    rows = [row for row in map(json.loads, path.read_text(encoding="utf-8").splitlines())
            if row.get("name") == name]
    return (len(rows) == 1 and "Creature" in rows[0].get("type_line", "").split()
            and not rows[0].get("oracle_text"))


def block_only_flying_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Reject the subject's block without reading either creature's stats or combat outcome."""
    from card_class_shapes import BLOCK_ONLY_FLYING
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    ability = _only_ability(fields, ('static', BLOCK_ONLY_FLYING.ability), 'block-only-flying')
    if len(_head(ability)) != 2 or ability.children:
        raise ValueError('block-only-flying template subject needs only `static can_block_only_flying`')
    if [_head(field) for field in fields if _head(field)[:1] == ('types',)] != [('types', '=', '[', 'creature', ']')]:
        raise ValueError('block-only-flying template subject must be a creature')
    alias = '$' + _placement(document, subject, 'battlefield')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    if (len(actions) != 2 or actions[0][:3] != ('A', 'attack', '[')
            or actions[0][4:] != (']', 'at', 'B', 'hold')
            or actions[1] != ('B', 'block', '[', alias, '->', actions[0][3], ']')):
        raise ValueError('block-only-flying template must attack once, block with its subject and do nothing else')
    placements = [_head(statement) for statement in _block(document.statements, ('state',))
                  if _head(statement)[2:4] == ('as', actions[0][3])]
    if len(placements) != 1:
        raise ValueError('block-only-flying template needs one ground attacker')
    attacker_name = placements[0][1]
    if attacker_name.startswith('@'):
        attacker = _fields(document, attacker_name[1:])
        if (any(_head(field)[:1] in (('abilities',), ('oracle_text',)) for field in attacker)
                or [_head(field) for field in attacker if _head(field)[:1] == ('types',)]
                != [('types', '=', '[', 'creature', ']')]):
            raise ValueError('block-only-flying template needs an unrestricted ground attacker')
    elif not _catalog_ground_creature(attacker_name):
        raise ValueError('block-only-flying template needs an unrestricted catalog ground attacker')
    expected = deserialize_check(check.encode(), '<block-only-flying foundation>')
    if expected.result != ExpectedResult.ILLEGAL or expected.final_assertions:
        raise ValueError('block-only-flying template must reject the block and assert nothing else')
    return template, check


def _no_stats(check: str, name: str):
    expected = deserialize_check(check.encode(), f'<{name} foundation>')
    if expected.result != ExpectedResult.LEGAL:
        raise ValueError(f'{name} template must prove a legal outcome')
    if any(isinstance(predicate, ComparePredicate)
           and predicate.fact.kind in (FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS)
           for predicate in expected.final_assertions):
        raise ValueError(f'{name} template must not read power or toughness')


def tap_target_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card's mana in the pool; its {T} and the target's tap are the template's."""
    from card_class_shapes import ACTIVATED_TAP_TARGET

    def taps_target_creature(operands) -> bool:
        return (tuple(operands[:1]) == ('target',) and operands[1:2] in ((True,), ('true',))
                and tuple(operands[2:]) == ('card_types', '[', 'creature', ']'))
    _, _, _, _, activations = _activation_subject(template, subject, parameters, ACTIVATED_TAP_TARGET.ability,
                                                  taps_target_creature, taps_source=True)
    _no_stats(check, 'tap-target')
    return _paid(template, parameters, activations), check


def _fields(document, subject: str):
    return _block(_block(document.statements, ('definitions',)), ('card', '@' + subject))


def _only_ability(fields, head: tuple, kind: str):
    """The subject's one ability statement, whose head begins with `head`."""
    abilities = _block(fields, ('abilities',))
    if len(abilities) != 1 or _head(abilities[0])[:len(head)] != head:
        raise ValueError(f'{kind} template subject needs only the {" ".join(head)} ability')
    return abilities[0]


def _placement(document, subject: str, zone: str) -> str:
    """The alias (without `$`) of the subject's one placement in state, which must be in `zone`."""
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:2] == ('card', '@' + subject)]
    if len(placements) != 1 or len(placements[0].head) != 4 or _head(placements[0])[2] != 'as':
        raise ValueError('template must place its subject once')
    alias = _head(placements[0])[3]
    zones = [_head(field) for field in placements[0].children or () if _head(field)[:1] == ('zone',)]
    if not isinstance(alias, str) or not alias.startswith('$') or zones != [('zone', '=', zone)]:
        raise ValueError(f'template must place its subject once, as a runtime alias, in the {zone}')
    return alias[1:]


def _only_action(document, head: tuple, kind: str) -> tuple:
    """The rest of the template's one action, whose head begins with `head`."""
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    if len(actions) != 1 or actions[0][:len(head)] != head:
        raise ValueError(f'{kind} template must {" ".join(head[1:])} and do nothing else')
    return actions[0][len(head):]


@cache
def _catalog_fixed_stats(name: str) -> tuple[int, int] | None:
    path = Path(__file__).resolve().parents[1] / "fixtures/cards/supported-playtest.jsonl"
    rows = [row for row in map(json.loads, path.read_text(encoding="utf-8").splitlines())
            if row.get("name") == name]
    if len(rows) != 1 or "Creature" not in rows[0].get("type_line", "").split():
        return None
    text = rows[0].get("oracle_text")
    if text != "" and (name, text) not in (("Pouncing Cheetah", "Flash"), ("Ornithopter", "Flying")):
        return None
    try:
        return int(rows[0]["power"]), int(rows[0]["toughness"])
    except (KeyError, TypeError, ValueError):
        return None


def _printed_stats(document, alias: str) -> tuple[int, int]:
    """The constant current stats of the creature placed as `$alias`."""
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:1] == ('card',) and _head(statement)[2:4] == ('as', '$' + alias)]
    if len(placements) != 1:
        raise ValueError(f'template must place ${alias} once')
    placement = placements[0]
    source = _head(placement)[1]
    if str(source).startswith('@'):
        fields = _fields(document, source[1:])
        stats = []
        for name in ('power', 'toughness'):
            heads = [_head(field) for field in fields if _head(field)[:1] == (name,)]
            if len(heads) != 1 or len(heads[0]) != 3 or type(heads[0][2]) is not int:
                raise ValueError(f'template target needs one constant {name}')
            stats.append(heads[0][2])
    else:
        stats = _catalog_fixed_stats(source)
        if stats is None:
            raise ValueError('template catalog target needs fixed vanilla creature stats')
    counters = [_head(field) for field in placement.children or () if _head(field)[:1] == ('counters',)]
    if not counters:
        return stats[0], stats[1]
    if (len(counters) != 1 or len(counters[0]) != 7
            or counters[0][:5] != ('counters', '=', '{', '+1/+1', ':')
            or type(counters[0][5]) is not int or counters[0][5] < 0 or counters[0][6] != '}'):
        raise ValueError('template target supports only a constant +1/+1 counter count')
    return stats[0] + counters[0][5], stats[1] + counters[0][5]


def spell_draw_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Pay for one draw spell, or a resolving cantrip and a cantrip whose sole target leaves.

    The primary effect supplies targeting context only: no prop's stats, damage or survival is asserted.
    Library order, controller identity and the exact draw count remain the template's assertions.
    """
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    abilities = _block(fields, ('abilities',))
    heads = [_head(ability) for ability in abilities]
    variant = parameters.variant()
    expected = ('spell', 'controller_draw', 1)
    if variant == 'pump':
        expected = ('spell', 'cantrip', 'pump_until_end_of_turn', 1, 1)
    elif variant == 'damage':
        expected = ('spell', 'cantrip', 'deal_damage', 'target', 1)
    if heads != [expected]:
        raise ValueError('spell-draw template must print its one draw and the selected targeting context')
    _, stated = _pool(template)
    count = 1 if variant == 'untargeted' else 2
    if stated != {name: amount * count for name, amount in _mana_cost(fields).items()}:
        raise ValueError('spell-draw template pool must pay for every cast of its subject')
    _no_stats(check, 'spell-draw')
    return _paid(template, parameters, 1), check


def spell_pump_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card's cost in the pool and its target's stats moved by the real card's change.

    The generic spell prints only `spell pump_until_end_of_turn P T` with nonzero P and T, is placed once in
    hand and cast once at a creature the state places from a definition with constant stats; the check asserts
    that creature's printed numbers plus P and T, and the generated case asserts them plus the real card's.
    """
    from card_class_shapes import SPELL_PUMP_TARGET
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    changes = _head(_only_ability(fields, ('spell', SPELL_PUMP_TARGET.ability), 'spell-pump'))[2:]
    if len(changes) != 2 or any(type(value) is not int for value in changes) or 0 in changes:
        raise ValueError('spell-pump template needs nonzero generic changes so each stat assertion is unambiguous')
    rest = _only_action(document, ('A', 'cast', '$' + _placement(document, subject, 'hand')), 'spell-pump')
    if len(rest) != 2 or rest[0] != 'targeting' or not str(rest[1]).startswith('$'):
        raise ValueError('spell-pump template must cast its subject targeting one placed creature')
    power, toughness = _printed_stats(document, rest[1][1:])
    if toughness + parameters.toughness_change < 1:
        raise ValueError("spell-pump card would kill the template's target, whose stats the case asserts")
    _, pool = _pool(template)
    if pool != _mana_cost(fields):
        raise ValueError('template pool must be its subject cost paid once')
    mapping = {FactKind.CHARACTERISTICS_POWER: {power + changes[0]: power + parameters.power_change},
               FactKind.CHARACTERISTICS_TOUGHNESS: {toughness + changes[1]: toughness + parameters.toughness_change}}
    return _paid(template, parameters, 1), _rewritten_stats(check, rest[1][1:], mapping, 'spell-pump')


def spell_pump_trample_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Derive payment, boosted stats and excess combat damage, retaining cleanup's keyword probe."""
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    changes = _head(_only_ability(fields, ('spell', 'pump_until_end_of_turn'), 'trample-pump'))[2:]
    if (len(changes) != 4 or changes[2:] != ('with', 'trample')
            or any(type(value) is not int or value <= 0 for value in changes[:2])):
        raise ValueError('trample-pump template needs positive changes with trample')
    alias = _placement(document, subject, 'hand')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    cast = ('A', 'cast', '$' + alias, 'targeting', '$target')
    combat = [cast, ('A', 'attack', '[', '$target', ']', 'at', 'B', 'hold'),
              ('B', 'block', '[', '$blocker', '->', '$target', ']'),
              ('A', 'assign', 'combat_damage', 'from', '$target', '=', '[', '$blocker', ':', 2,
               ',', 'B', ':', changes[0], ']'),
              ('B', 'attack', '[', ']', 'at', 'A'), ('B', 'cast', '@probe', 'as', '$probe')]
    second_combat = [cast, ('A', 'attack', '[', '$target', ']', 'at', 'B', 'hold'),
                     ('B', 'block', '[', '$blocker', '->', '$target', ']'),
                     ('A', 'assign', 'combat_damage', 'from', '$target', '=', '[', '$blocker', ':', 2,
                      ',', 'B', ':', changes[0], ']'),
                     ('B', 'attack', '[', ']', 'at', 'A'),
                     ('A', 'attack', '[', '$target', ']', 'at', 'B', 'hold'),
                     ('B', 'block', '[', '$second', '->', '$target', ']'),
                     ('A', 'cast', 'Unsummon', 'as', '$bounce', 'targeting', '$second')]
    if actions not in ([cast], combat, second_combat):
        raise ValueError('trample-pump template must cast once or test combat and cleanup')
    expires = actions in (combat, second_combat)
    power, toughness = _printed_stats(document, 'target')
    if actions == combat and ((power, toughness) != (2, 20) or _printed_stats(document, 'blocker') != (0, 2)):
        raise ValueError('trample-pump cleanup needs its 2/20 target and 0/2 blocker')
    if actions == second_combat and ((power, toughness) != (2, 2)
                                     or _printed_stats(document, 'blocker') != (0, 2)
                                     or _printed_stats(document, 'second') != (1, 1)):
        raise ValueError('trample-pump second combat needs its 2/2 target, 0/2 and 1/1 blockers')
    if not expires and (power, toughness) not in ((2, 20), (2, 2)):
        raise ValueError('trample-pump snapshot needs its established 2-power target')
    _, original_pool = _pool(template)
    if original_pool != _mana_cost(fields):
        raise ValueError('trample-pump template pool must pay its subject cost once')
    expected = deserialize_check(check.encode(), '<trample-pump foundation>')
    allowed = {('target', FactKind.CHARACTERISTICS_POWER), ('target', FactKind.CHARACTERISTICS_TOUGHNESS)}
    if expires:
        allowed |= {('B', FactKind.PLAYER_LIFE), (None, FactKind.TURN_NUMBER),
                    (None, FactKind.TURN_ACTIVE_PLAYER), ('target', FactKind.OBJECT_DAMAGE)}
    if any(not isinstance(p, ComparePredicate) or (p.fact.subject, p.fact.kind) not in allowed
           for p in expected.final_assertions):
        raise ValueError('trample-pump template asserts an unrelated outcome')
    mapping = {kind: {base + (0 if expires else generic): base + (0 if expires else real)}
               for kind, base, generic, real in (
                   (FactKind.CHARACTERISTICS_POWER, power, changes[0], parameters.power_change),
                   (FactKind.CHARACTERISTICS_TOUGHNESS, toughness, changes[1], parameters.toughness_change))}
    rewritten = _rewritten_stats(check, 'target', mapping, 'trample-pump')
    mtg = _paid(template, parameters, 1)
    if expires:
        # The legacy probe also deals one to B; the second-combat witness does not.
        life = 19 if actions == combat else 20
        rewritten = _rewritten_life(rewritten, 'B', life - changes[0], life - parameters.power_change,
                                    'trample-pump')
        mtg = mtg.replace(f'[$blocker: 2, B: {changes[0]}]', f'[$blocker: 2, B: {parameters.power_change}]')
    return mtg, rewritten


def spell_pump_controlled_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Derive only the spell's payment, boosted witnesses and boost-dependent combat damage.

    The snapshot case distinguishes control from ownership and late entry; the cleanup case keeps all
    printed stats and derives the defending player's life, so removing the spell still fails its check.
    """
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    changes = _head(_only_ability(fields, ('spell', 'pump_until_end_of_turn'), 'controlled-pump'))[2:]
    if (len(changes) != 4 or changes[2:] != ('each', 'controlled_creature')
            or any(type(value) is not int or value <= 0 for value in changes[:2])):
        raise ValueError('controlled-pump template needs two positive changes and each controlled_creature')
    alias = _placement(document, subject, 'hand')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    snapshot = [('A', 'cast', '$' + alias), ('A', 'cast', '@late', 'as', '$late')]
    catalog_snapshot = [('A', 'cast', '$' + alias), ('A', 'cast', '$late')]
    cleanup = snapshot + [('A', 'attack', '[', '$ally', ']', 'at', 'B'),
                          ('B', 'attack', '[', ']', 'at', 'A')]
    catalog_cleanup = catalog_snapshot + [('A', 'attack', '[', '$ally', ']', 'at', 'B'),
                                        ('B', 'attack', '[', ']', 'at', 'A')]
    if actions not in (snapshot, cleanup, catalog_snapshot, catalog_cleanup):
        raise ValueError('controlled-pump template must cast, introduce a late creature and optionally cross cleanup')
    expires = actions in (cleanup, catalog_cleanup)
    _, original_pool = _pool(template)
    if original_pool != _mana_cost(fields):
        raise ValueError('controlled-pump template pool must pay its subject cost once')
    expected = deserialize_check(check.encode(), '<controlled-pump foundation>')
    if expected.result != ExpectedResult.LEGAL:
        raise ValueError('controlled-pump template must prove a legal outcome')
    # Both affected witnesses deliberately have different printed stats. The other two stay unchanged.
    allowed = {(name, kind) for name in ('ally', 'borrowed', 'opponent', 'late')
               for kind in (FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS)}
    if expires:
        # The life and turn predicates are checked below, independently of the stat rewrite.
        allowed |= {('B', FactKind.PLAYER_LIFE), (None, FactKind.TURN_NUMBER),
                    (None, FactKind.TURN_ACTIVE_PLAYER)}
    for predicate in expected.final_assertions:
        if not isinstance(predicate, ComparePredicate) or (predicate.fact.subject, predicate.fact.kind) not in allowed:
            raise ValueError('controlled-pump template asserts an unrelated outcome')
    rewritten = check
    for name in ('ally', 'borrowed', 'opponent', 'late'):
        # The late witness is placed by the cast action rather than the initial state.
        if name == 'late' and actions in (snapshot, cleanup):
            late = _fields(document, 'late')
            stats = tuple(next(_head(f)[2] for f in late if _head(f)[:1] == (key,))
                          for key in ('power', 'toughness'))
        else:
            stats = _printed_stats(document, name)
        affected = name in ('ally', 'borrowed') and not expires
        mapping = {}
        for i, kind in enumerate((FactKind.CHARACTERISTICS_POWER, FactKind.CHARACTERISTICS_TOUGHNESS)):
            before = stats[i] + (changes[i] if affected else 0)
            after = stats[i] + ((parameters.power_change, parameters.toughness_change)[i] if affected else 0)
            if not I64_MIN <= after <= I64_MAX or (i == 1 and after < 1):
                raise ValueError('controlled-pump witness stats exceed checked arithmetic')
            mapping[kind] = {before: after}
        rewritten = _rewritten_stats(rewritten, name, mapping, 'controlled-pump')
    if expires:
        rewritten = _rewritten_life(rewritten, 'B', 80 - changes[0], 80 - parameters.power_change,
                                 'controlled-pump')
    return _paid(template, parameters, 1), rewritten


def spell_damage_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with the real card's cost in the pool and player B's life lowered by the real card's amount.

    The generic spell prints only `spell deal_damage target N`, is placed once in hand and cast once at player
    B, whose starting life the state states; the check asserts that life minus N, the generated case minus the
    real card's amount, which must leave B alive.
    """
    from card_class_shapes import SPELL_DAMAGE_ANY_TARGET
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    head = _head(_only_ability(fields, ('spell', SPELL_DAMAGE_ANY_TARGET.ability, 'target'), 'spell-damage'))
    if len(head) != 4 or type(head[3]) is not int or head[3] < 1:
        raise ValueError('spell-damage template subject needs one positive constant amount')
    if _only_action(document, ('A', 'cast', '$' + _placement(document, subject, 'hand')), 'spell-damage') != ('targeting', 'B'):
        raise ValueError('spell-damage template must cast its subject targeting player B')
    life = _player_life(_block(document.statements, ('state',)), 'B')
    if not 1 <= parameters.amount < life:
        raise ValueError("spell-damage card would kill the template's player, whose life the case asserts")
    _, pool = _pool(template)
    if pool != _mana_cost(fields):
        raise ValueError('template pool must be its subject cost paid once')
    return _paid(template, parameters, 1), _rewritten_life(check, 'B', life - head[3], life - parameters.amount,
                                                          'spell-damage')


# Each consumer is a permanent requiring one mana of the producer's kind.
# Ravager also needs five generic mana, supplied independently by the fixture.
MANA_CONSUMERS = {
    "white": ("Suntail Hawk", 0),
    "blue": ("Flying Men", 0),
    "black": ("Typhoid Rats", 0),
    "red": ("Raging Goblin", 0),
    "green": ("Elvish Mystic", 0),
    "colorless": ("Eldrazi Ravager", 5),
}


CONSUMER_COST = re.compile(r'^(?P<indent>[ \t]*)mana_cost = \[colored (?P<color>white|blue|black|red|green) 1\];[ \t]*$',
                           re.M)


def tap_mana_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template with its one consumer cost asking for the real card's color; the tap and the cast are the template's.

    The generic subject prints only `mana add COLOR` with the tap as its whole cost and is placed once on the
    battlefield; the template's one definition cost is one mana of that color, so only the subject's tap pays
    it, and the generated case asks for the real card's color instead. The check reads no stats.
    """
    from card_class_shapes import ACTIVATED_TAP_MANA, POOL_ORDER
    document = parse_document(template, 'input')
    ability = _only_ability(_fields(document, subject), ('mana', ACTIVATED_TAP_MANA.ability), 'tap-mana')
    head = _head(ability)
    if len(head) != 3 or head[2] not in POOL_ORDER[:-1] or ability.children:
        raise ValueError('tap-mana template subject needs only `mana add COLOR` with the tap as its cost')
    _placement(document, subject, 'battlefield')
    costs = list(CONSUMER_COST.finditer(template))
    _no_stats(check, 'tap-mana')
    if len(costs) == 1 and costs[0]['color'] == head[2]:
        found = costs[0]
        cost = 'colorless' if parameters.color() == 'colorless' else 'colored ' + parameters.color()
        return (template[:found.start()] + f"{found['indent']}mana_cost = [{cost} 1];"
                + template[found.end():], check)
    default_name, default_extra = MANA_CONSUMERS[head[2]]
    placement = f'A cast "{default_name}" as $consumer;'
    pool, stated = _pool(template)
    if template.count(placement) != 1 or stated != {'colorless': default_extra}:
        raise ValueError('tap-mana template needs its matching catalog consumer and supplemental pool')
    name, extra = MANA_CONSUMERS[parameters.color()]
    template = template.replace(placement, f'A cast "{name}" as $consumer;')
    return template[:pool.start()] + f"{pool['indent']}mana A = {{ colorless: {extra} }};" + template[pool.end():], check


def tap_mana_any_color_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Keep the five-color witness unchanged; creature stats never enter the outcome."""
    from card_class_shapes import COLORS
    document = parse_document(template, 'input')
    ability = _only_ability(_fields(document, subject), ('mana', 'add'), 'tap-mana-any-color')
    if _head(ability) != ('mana', 'add', 'any_color') or ability.children:
        raise ValueError('tap-mana-any-color needs only `mana add any_color` with the tap as its cost')
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:2] == ('card', '@' + subject)]
    colors = tuple(COLORS.values())
    if len(placements) != len(colors):
        raise ValueError('tap-mana-any-color needs five sources')
    for placement, color in zip(placements, colors):
        if _head(placement) != ('card', '@' + subject, 'as', '$' + color + '_source'):
            raise ValueError('tap-mana-any-color needs a distinct source for each color')
        fields = [_head(field) for field in placement.children or ()]
        if (('zone', '=', 'battlefield') not in fields
                or ('controlled_since', '=', 'before_current_turn') not in fields):
            raise ValueError('tap-mana-any-color sources must be on the battlefield controlled since before this turn')
    if _mana_cost(_fields(document, 'consumer')) != {color: 1 for color in colors}:
        raise ValueError('tap-mana-any-color needs one matching consumer cost for each color')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    # Produce every color before presenting the consumer spell, so payment enumerates no unused
    # five-way sources. This keeps the witness small without changing any choice or payment.
    wanted = [('A', 'activate', '$' + color + '_source', 'ability', 'printed', 1, 'producing', color)
              for color in colors]
    wanted.append(('A', 'cast', '@consumer', 'as', '$consumer'))
    if actions != wanted:
        raise ValueError('tap-mana-any-color must explicitly produce and spend each color once')
    pools = list(POOL.finditer(template))
    if len(pools) != 1 or pools[0]['player'] != 'A' or pools[0]['pool'].strip():
        raise ValueError('tap-mana-any-color must start with an empty pool')
    _no_stats(check, 'tap-mana-any-color')
    return template, check


def tap_mana_choice_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Derive both matching consumer costs and explicit production choices, preserving the assertions.

    Creature stats do not affect mana production or payment. The generic creature sources must already be
    controlled since before this turn so their tap costs work without haste, just as a land's or artifact's do.
    """
    from card_class_shapes import COLORS
    document = parse_document(template, 'input')
    ability = _only_ability(_fields(document, subject), ('mana', 'add'), 'tap-mana-choice')
    head = _head(ability)
    if (len(head) != 5 or head[3] != 'or' or head[2] not in COLORS.values()
            or head[4] not in COLORS.values() or head[2] == head[4] or ability.children):
        raise ValueError('tap-mana-choice subject needs only `mana add COLOR or COLOR` with the tap as its cost')
    placements = [statement for statement in _block(document.statements, ('state',))
                  if _head(statement)[:2] == ('card', '@' + subject)]
    if len(placements) != 2:
        raise ValueError('tap-mana-choice must place two sources')
    aliases = []
    for placement in placements:
        placed = _head(placement)
        if (len(placed) != 4 or placed[2] != 'as' or not isinstance(placed[3], str)
                or not placed[3].startswith('$') or [_head(field) for field in placement.children or ()
                  if _head(field)[:1] == ('zone',)] != [('zone', '=', 'battlefield')]):
            raise ValueError('tap-mana-choice sources must be on the battlefield')
        aliases.append(placed[3])
    if len(set(aliases)) != 2:
        raise ValueError('tap-mana-choice sources need distinct aliases')
    if any('creature' in _head(field)[2:] for field in _fields(document, subject)
           if _head(field)[:2] == ('types', '=')):
        for placement in placements:
            if [_head(field) for field in placement.children or ()
                    if _head(field)[:1] == ('controlled_since',)] != [
                        ('controlled_since', '=', 'before_current_turn')]:
                raise ValueError('tap-mana-choice creatures must be controlled since before the current turn')
    actions = [_head(action) for action in _block(document.statements, ('actions',))]
    costs = list(CONSUMER_COST.finditer(template))
    before, after = (head[2], head[4]), parameters.colors()
    if len(costs) != 2 or tuple(cost['color'] for cost in costs) != before:
        raise ValueError('tap-mana-choice needs one consumer cost for each printed color')
    if len(actions) != 4:
        raise ValueError('tap-mana-choice must activate and cast once per color')
    for index, (alias, color) in enumerate(zip(aliases, before)):
        if actions[index * 2] != ('A', 'activate', alias, 'ability', 'printed', 1, 'producing', color):
            raise ValueError('tap-mana-choice must explicitly produce each printed color')
        consumer = 'first_consumer' if index == 0 else 'second_consumer'
        if actions[index * 2 + 1] != ('A', 'cast', '@' + consumer, 'as', '$' + consumer):
            raise ValueError('tap-mana-choice must cast each matching consumer')
        if _mana_cost(_fields(document, consumer)) != {color: 1}:
            raise ValueError('tap-mana-choice consumer must cost its matching color')
    pools = list(POOL.finditer(template))
    if len(pools) != 1 or pools[0]['player'] != 'A' or pools[0]['pool'].strip():
        raise ValueError('tap-mana-choice must start with an empty pool')
    _no_stats(check, 'tap-mana-choice')
    # Replace only cost and production slots. Simultaneous substitution handles reversed or overlapping colors.
    replacements = [(cost.start(), cost.end(), f"{cost['indent']}mana_cost = [colored {color} 1];")
                    for cost, color in zip(costs, after)]
    for alias, old, new in zip(aliases, before, after):
        pattern = r'(\bactivate ' + re.escape(alias) + r' ability printed 1 producing )' + old + r'\b'
        found = re.search(pattern, template)
        if found is None:
            raise ValueError('tap-mana-choice production slot is absent')
        replacements.append((found.start(), found.end(), found[1] + new))
    for start, end, value in sorted(replacements, reverse=True):
        template = template[:start] + value + template[end:]
    return template, check


def tap_mana_damage_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """Derive five explicit color witnesses and life loss, leaving unrelated outcomes unasserted."""
    from card_class_shapes import COLORS
    document = parse_document(template, 'input')
    ability = _only_ability(_fields(document, subject), ('mana', 'add'), 'tap-mana-damage')
    if (_head(ability) != ('mana', 'add', 'any_color')
            or [_head(field) for field in ability.children or ()] != [
                ('taps_source', '=', 'true'), ('controller_damage', '=', 1)]):
        raise ValueError('tap-mana-damage needs tap-only any-color mana and one controller damage')
    state = _block(document.statements, ('state',))
    colors = tuple(COLORS.values())
    placements = [statement for statement in state if _head(statement)[:2] == ('card', '@' + subject)]
    wanted = []
    if len(placements) != 5:
        raise ValueError('tap-mana-damage needs five sources')
    for placement, color in zip(placements, colors):
        if (_head(placement) != ('card', '@' + subject, 'as', '$' + color + '_source')
                or [_head(field) for field in placement.children or ()] != [
                    ('owner', '=', 'B'), ('controller', '=', 'A'), ('zone', '=', 'battlefield'),
                    ('tapped', '=', 'false')]):
            raise ValueError('tap-mana-damage sources must be untapped, controlled by A and owned by B')
        if _mana_cost(_fields(document, color + '_consumer')) != {color: 1}:
            raise ValueError('tap-mana-damage needs one matching consumer per color')
        wanted.extend([('A', 'activate', '$' + color + '_source', 'ability', 'printed', 1, 'producing', color),
                       ('A', 'cast', '@' + color + '_consumer', 'as', '$' + color + '_consumer')])
    if [_head(action) for action in _block(document.statements, ('actions',))] != wanted:
        raise ValueError('tap-mana-damage must activate and spend every color')
    pools = list(POOL.finditer(template))
    if len(pools) != 1 or pools[0]['player'] != 'A' or pools[0]['pool'].strip():
        raise ValueError('tap-mana-damage needs an empty initial pool')
    _no_stats(check, 'tap-mana-damage')
    if _player_life(state, 'A') != 20 or _player_life(state, 'B') != 20:
        raise ValueError('tap-mana-damage needs two 20-life players')
    check = _rewritten_life(check, 'A', 15, 20 - 5 * parameters.amount, 'tap-mana-damage')
    # Require the owner comparison too; it distinguishes controller from owner damage.
    check = _rewritten_life(check, 'B', 20, 20, 'tap-mana-damage')
    costs = list(CONSUMER_COST.finditer(template))
    if len(costs) != 5 or tuple(cost['color'] for cost in costs) != colors:
        raise ValueError('tap-mana-damage needs exactly five consumer costs')
    replacements = []
    for index, (cost, old) in enumerate(zip(costs, colors)):
        new = COLORS[parameters.choices[index % len(parameters.choices)]]
        replacements.append((cost.start(), cost.end(), f"{cost['indent']}mana_cost = [colored {new} 1];"))
        production = re.search(r'(activate \$' + old + r'_source ability printed 1 producing )' + old, template)
        replacements.append((production.start(), production.end(), production[1] + new))
    for start, end, value in sorted(replacements, reverse=True):
        template = template[:start] + value + template[end:]
    return template, check


def enters_tapped_case(template: str, check: str, subject: str, parameters) -> tuple[str, str]:
    """The template unchanged: a land whose only ability is the tapped-entry replacement, played from hand.

    The check must assert the land tapped, which is what the replacement decides, and read no stats.
    """
    from card_class_shapes import LAND_ENTERS_TAPPED
    document = parse_document(template, 'input')
    fields = _fields(document, subject)
    ability = _only_ability(fields, ('static', LAND_ENTERS_TAPPED.ability), 'enters-tapped')
    if len(_head(ability)) != 2 or ability.children:
        raise ValueError('enters-tapped template subject needs only `static enters_tapped`')
    if [_head(field) for field in fields if _head(field)[:1] == ('types',)] != [('types', '=', '[', 'land', ']')]:
        raise ValueError('enters-tapped template subject must be a land')
    alias = _placement(document, subject, 'hand')
    if _only_action(document, ('A', 'play', '$' + alias), 'enters-tapped') != ():
        raise ValueError('enters-tapped template must play its subject and do nothing else')
    _no_stats(check, 'enters-tapped')
    expected = deserialize_check(check.encode(), '<enters-tapped foundation>')
    if not any(isinstance(predicate, ComparePredicate) and predicate.fact.subject == alias
               and predicate.fact.kind == FactKind.OBJECT_TAPPED and predicate.operator == CompareOperator.EQUAL
               and predicate.expected == TypedValue('boolean', True) for predicate in expected.final_assertions):
        raise ValueError('enters-tapped template must assert its subject tapped')
    return template, check
