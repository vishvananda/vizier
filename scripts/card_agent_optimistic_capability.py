"""Plan open-grant capability packets for every unimplemented card in the corpus.

Packets group cards by feature across every set, not within one: a family such as lifelink prints one or two
cards in each of a hundred sets. Each Oracle identity is planned once, under its canonical set
(`canonical_pool`), and each card carries that set, whose case and records it updates. Editors build what their cards need, whether that's compiler, engine or
rules-text support, and an integrator merges and deduplicates their work. So
the planner only keeps obvious duplicates apart. Cards that need the same
shared rule, such as the legend rule or cumulative upkeep, are packed
together. A shared rule the feature registry does not reference with proof is
unbuilt: the planner gives it one foundation packet (`foundations`), whose
purpose is to build and register that rule, and holds the family's other
cards until the registration reaches the base. A family the registry holds
(`"hold"`) gets no packet, and its cards wait on the hold (`card_holds`).
Fresh whole-card class admission releases covered consumers to the template
path; settled packet history supplies no proof of a feature or consumer.
"""

import json
from dataclasses import dataclass, field
from pathlib import Path
import re
from functools import cached_property, lru_cache

import card_agent_contract as contract
import card_agent_foundation_authority as foundation_authority
import card_agent_foundation_family as foundation_family
import card_agent_foundation_template as foundation_template
import card_agent_profiles as profiles
import card_agent_proven_features as proven_features
import card_agent_serialized_admission as serialized
from card_agent_lane_admission import SOURCE as sources

coordinator = sources.coordinator
PRIORITY_POLICY = Path(__file__).resolve().parents[1] / 'policy/card-priority.json'


@dataclass(frozen=True)
class Priority:
    """The operator's planning override (`policy/card-priority.json`): cards and features ahead of plan order."""
    cards: frozenset = frozenset()
    features: frozenset = frozenset()
    # Replaces `card_agent_gap_discovery.DISCOVERY_MIN_CARDS` when set.
    min_cards: int | None = None


def priority_policy(path=None):
    """The owner's override from `policy/card-priority.json` (absent or empty: none).

    Plan order went set by set, so the last 38 unverified Fourth Edition cards, all Legends printings, would have
    waited behind every other Legends card. A listed card sorts to the front of its group, so listed cards share
    packets, and a packet holding one is selected before any other. A listed feature's foundation packet is
    selected before unlock weight orders the rest, and so is the foundation of every family a listed card waits
    on, registered or discovered: prioritising a card pulls its foundations forward, then its consumer packet,
    through the same foundation-then-consumers process. A listed feature or card also brings its discovered
    candidate into planning below `discovery_min_cards`. The file is `{"schema": 1, "cards": [{"oracle_id":
    ...}], "features": ["equip", ...], "discovery_min_cards": 8}`; every key but the schema is optional, and a
    file with only `cards` (the first form) still reads.
    """
    try:
        value = json.loads((path or PRIORITY_POLICY).read_text())
    except FileNotFoundError:
        return Priority()
    if (not isinstance(value, dict) or value.get('schema') != 1
            or not set(value) <= {'schema', 'comment', 'reason', 'cards', 'features', 'discovery_min_cards'}
            or not isinstance(value.get('cards', []), list)
            or any(not isinstance(card, dict) or not contract.ORACLE_ID.fullmatch(str(card.get('oracle_id')))
                   for card in value.get('cards', []))
            or not isinstance(value.get('features', []), list)
            or any(not isinstance(name, str) or re.fullmatch(r'[a-z0-9][a-z0-9-]*', name) is None
                   for name in value.get('features', []))
            or 'discovery_min_cards' in value and (type(value['discovery_min_cards']) is not int
                                                   or value['discovery_min_cards'] < 1)):
        raise ValueError('invalid card priority policy')
    return Priority(frozenset(card['oracle_id'] for card in value.get('cards', [])),
                    frozenset(value.get('features', [])), value.get('discovery_min_cards'))


def priority_cards(path=None):
    """The cards `policy/card-priority.json` lists."""
    return priority_policy(path).cards


def has_priority(job, priority):
    return any(card['oracle_id'] in priority for card in job['cards'])


def listed_features(possible, priority, policy):
    """The features the owner put first: those listed, and every unbuilt family a listed card waits on."""
    return priority.features | frozenset(name for job in possible for card in job['cards']
                                         if card['oracle_id'] in priority.cards
                                         for name in card_pioneers(card, policy))
PACKET_CARDS = 4
# The job-ID and capability-ID prefix of a packet the planner groups across the whole corpus. Not `all`, which is
# Alliances' set code, so `all-cap-...` would read as an Alliances packet.
CORPUS = 'corpus'
# A compiled-card consumer packet (an `-ev-` evidence packet): cards with no compiler blocker whose shared rules
# are all registered with proof. A Luna editor proves each card with its set case and a model reviews it.
HARVEST_CARDS = 8
# In-flight slots of a rolling campaign's bound reserved for compiled-card consumer packets; foundation and other
# capability packets take the rest. A side with nothing admissible lends its free slots to the other. Before
# 2026-09-23 the planner made no such packets and a zero unlock weight sorted 4,540 compiled cards behind every
# foundation. A constant, not an approval key: the campaign approval is digest-bound, and the old two-slot
# harvest allowance beyond the bound (HARVEST_IN_FLIGHT) was one too.
COMPILED_IN_FLIGHT = 3
MAX_BLOCKERS = 12
# A family foundation carries a few exemplar cards, not the family.
FOUNDATION_CARDS = 4
# In-flight packets hold their rule until it is published: a reviewed foundation waiting for its batch has not
# put the registration on the base yet.
IN_FLIGHT = ('queued', 'running', 'candidate', 'reviewing', 'reviewed', 'consolidating')
# A parked packet or failed review waits on an operator and still reserves its exemplars, so it keeps holding its
# rule until it is released. When the rule freed on parking, a runner defect that parked each transform-layout
# foundation within seconds had five foundations for it planned in 45 minutes (2026-09-26).
HOLDING = IN_FLIGHT + ('parked', 'review-failed')


def _text(card):
    return (card['source'].get('oracle_text') or '').lower()


def _type_line(card):
    return card['source'].get('type_line') or ''


FAMILIES = {
    'legend-rule': ('the legend rule for legendary permanents (CR 704.5j)',
                    lambda card: 'Legendary' in _type_line(card)),
    'world-rule': ('the world rule for world enchantments (CR 704.5k)',
                   lambda card: 'World' in _type_line(card)),
    'snow': ('snow permanents, snow-covered lands and snow mana (CR 205.4g, 107.4h)',
             lambda card: 'Snow' in _type_line(card) or '{s}' in _text(card)
             or re.search(r'\bsnow\b', _text(card)) is not None),
    'cumulative-upkeep': ('cumulative upkeep (CR 702.24)', lambda card: 'cumulative upkeep' in _text(card)),
    'next-upkeep-draw': ("a delayed card draw at the beginning of the next turn's upkeep",
                         lambda card: "at the beginning of the next turn's upkeep" in _text(card)),
    'rampage': ('rampage (CR 702.23)', lambda card: re.search(r'\brampage\b', _text(card)) is not None),
    'banding': ('banding and bands with other (CR 702.22)',
                lambda card: re.search(r'\bbanding\b|bands with other', _text(card)) is not None),
    'end-of-combat': ('delayed triggers at end of combat (CR 511)', lambda card: 'at end of combat' in _text(card)),
}

SPEC = ('Make every assigned card work end to end on the current engine. Cards listed with blockers do '
        'not compile yet: implement the missing Oracle compiler, typed IR, engine, runtime or rules-text '
        'support in its canonical owner under the granted roots, with focused tests beside that code. '
        'Then add one canonical .mtg/.check pair per card that proves its exact Oracle behavior. Other '
        'editors may build similar support in parallel; an integrator merges and deduplicates it.')


HARVEST_SPEC = ('Every assigned card already compiles on this base, and every shared rule it names is registered '
                'with foundation proof, so no engine work is expected. Prove each card\'s exact Oracle behavior '
                'with its set case: one canonical .mtg/.check pair per card, including the part of the text most '
                'likely to be wrong (a restriction, a duration, an "other", an optional choice). Compiling is not '
                'correctness: when a case shows the behavior is wrong, fix the compiler, typed IR, engine, runtime '
                'or rules text in its canonical owner under the granted roots, with a focused test beside that '
                'code. Change nothing else.')


def is_harvest(job):
    """A compiled-card consumer (evidence) packet or a template packet: nothing in it was blocked."""
    return 'template_generation' in job or '-ev-' in job['job_id']


def compiled(card, policy):
    """A card with no compiler blocker whose shared rules are all built: it needs only its proof."""
    return not card['blockers'] and not card_pioneers(card, policy)


@dataclass(frozen=True)
class FamilyPolicy:
    index: tuple
    descriptions: dict
    referenced: frozenset = frozenset()
    # The families the accepted registry declares "template": "keyword" or "shape": a foundation for one claims
    # its class template. Planning reads no other registry, so a base older than the field claims only for the
    # names `UNMIGRATED` classifies; its editors declare the rest and the gate holds them to it.
    templated: frozenset = frozenset()
    # Families planned from shared compiler gaps (`card_agent_gap_discovery`), not yet in the accepted
    # registry: {name: the unproven entry its foundation packet must register}. Their entries carry the
    # template classification discovery proposes, and those declared keyword or shape are `templated` too.
    registrations: dict = field(default_factory=dict)
    # The templated families whose template is a whole-text shape rather than a keyword.
    shaped: frozenset = frozenset()
    # {family: the serialized boundaries its foundation changes} (the registry's `boundaries`).
    boundaries: dict = field(default_factory=dict)
    # Unbuilt family -> the owner's reason not to plan it yet (the registry's `hold`).
    held: dict = field(default_factory=dict)

    @classmethod
    def from_entries(cls, entries):
        kinds = foundation_template.classification(entries, foundation_template.UNMIGRATED)
        return cls(proven_features.feature_index(entries), {entry['name']: entry['description'] for entry in entries},
                   frozenset(entry['name'] for entry in entries if entry['proof']),
                   frozenset(name for name, kind in kinds.items() if kind in foundation_template.TEMPLATED),
                   shaped=frozenset(name for name, kind in kinds.items() if kind == 'shape'),
                   boundaries={entry['name']: tuple(entry['boundaries']) for entry in entries
                               if entry.get('boundaries')},
                   held=proven_features.holds_of(entries))

    def with_registrations(self, entries):
        """This policy with unproven plan-time entries added; a name the policy already has is kept as it is."""
        known = {item[0] for item in self.index}
        added = [entry for entry in entries if entry['name'] not in known and entry['name'] not in FAMILIES]
        if not added:
            return self
        return FamilyPolicy(self.index + proven_features.feature_index(added),
                            {**self.descriptions, **{entry['name']: entry['description'] for entry in added}},
                            self.referenced,
                            self.templated | {entry['name'] for entry in added
                                              if entry.get('template') in foundation_template.TEMPLATED},
                            {**self.registrations, **{entry['name']: entry for entry in added}},
                            self.shaped | {entry['name'] for entry in added if entry.get('template') == 'shape'},
                            {**self.boundaries, **{entry['name']: tuple(entry['boundaries']) for entry in added
                                                   if entry.get('boundaries')}},
                            {**self.held, **proven_features.holds_of(added)})

    @cached_property
    def matcher(self):
        return proven_features.FeatureMatcher(self.index)

    @cached_property
    def named(self):
        """{card key: the registry families it names}: planning asks for each card's families many times."""
        return {}

    @cached_property
    def claims(self):
        """`blocker_families` answers by what they read: many cards share a clause and keywords."""
        return {}

    @cached_property
    def generic_patterns(self):
        """(family, text pattern with its numbers and mana generic) for the patterns that change, so a blocker's
        generic clause (`equipped creature gets +{number}/+{number}.`) is its instances' family.

        A pattern with no words once generic names no clause: snow's `{s}` became `{mana}`, which every blocker
        that prints a cost contains, so from 2026-09-25 the built snow family claimed 7,374 pool blockers and
        hid them from discovery and from unlock weights."""
        return tuple((name, generic) for name, _, patterns, *_ in self.index for pattern in patterns
                     if (generic := generic_clause(pattern)) != pattern
                     and GENERIC_WORD.search(generic.replace('{mana}', '').replace('{number}', '')))


def card_layout(card):
    """A planned card's Scryfall layout when the compiler refused it: a job's card source carries no layout."""
    return next((str(blocker.get('ability_clause') or '').strip().lower() for blocker in card.get('blockers') or ()
                 if blocker.get('gap_kind') == 'unsupported_layout'), None)


def card_families(card, policy=None):
    """Stable review/implementation groups, independent of claimed proof status."""
    named = sorted(name for name, (_, test) in FAMILIES.items() if test(card))
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    layout = card_layout(card)
    source = card['source']
    key = (card.get('oracle_id'), source.get('oracle_text'), tuple(source.get('keywords') or ()),
           source.get('type_line'), layout)
    if key not in policy.named:
        policy.named[key] = policy.matcher.named({**source, 'layout': layout} if layout else source)
    return sorted(set(named) | policy.named[key])


def job_families(job, policy=None):
    if 'template_generation' in job:
        return []  # Fresh whole-card admission already established these foundations.
    return sorted({name for card in job['cards'] for name in card_families(card, policy)}
                  | set(foundation_family.families(job)))


def job_pioneers(job, policy=None):
    """The families a packet waits on or builds: shared rules the base may still lack.

    Grouping keeps every family, so flyers still share packets. Serializing on a feature the registry already
    cites foundation cases for built nothing twice; it held every packet with a flyer behind the one in flight,
    and flying is the commonest family in the audited sets. A registered reference is scheduling evidence
    only: it releases no card, which still needs fresh whole-card admission or review.
    """
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    return [name for name in job_families(job, policy) if name not in policy.referenced]


def card_pioneers(card, policy):
    return frozenset(name for name in card_families(card, policy) if name not in policy.referenced)


def card_holds(card, policy):
    """The held families a card waits on, each with its reason; empty when nothing holds it.

    A held family is not planned yet (the registry's `hold`), so a card that needs one is in no packet: not its
    family's foundation, which is never planned, not an exemplar of another family's, and not a consumer.
    """
    return {name: policy.held[name] for name in sorted(card_pioneers(card, policy)) if name in policy.held}


# The mana symbol classes (`proven_features.COST_CLASSES`) an unpayable-cost blocker's `cost:` fragment names.
COST_FRAGMENTS = {'hybrid': ('hybrid', 'generic-hybrid'), 'generic-hybrid': ('generic-hybrid',),
                  'phyrexian': ('phyrexian',)}
LOYALTY = re.compile(r'^(?:[+\u2212-]?(?:\{number\}|x|\d+)|0):')


def loyalty_ability(clause, source):
    """Whether a blocker's clause is a planeswalker's loyalty ability (`+{number}: ...`)."""
    return (LOYALTY.match(clause) is not None
            and 'Planeswalker' in proven_features.card_type_words(source))


def leading_keyword(clause, keywords):
    """The longest of `keywords` the clause is or starts with, as a whole word: `equip {mana}` is equip's."""
    found = [word for word in keywords if clause == word or clause.startswith((word + ' ', word + '\u2014'))]
    return max(found, key=lambda word: (len(word), word)) if found else None


@lru_cache(maxsize=4096)
def _keyword_words(word):
    """A keyword as a whole word or its participle: equip, equipped; enchant, enchanted; kicker, kicked."""
    forms = {word, word + 'ed', word + word[-1] + 'ed'} | ({word[:-2] + 'ed'} if word.endswith('er') else set())
    return re.compile(r'\b(?:' + '|'.join(sorted(map(re.escape, forms))) + r')\b')


def named_keyword(clause, keywords):
    """The longest of `keywords` the clause names as a word or participle (`equipped creature gets +1/+1.`)."""
    found = [word for word in keywords if _keyword_words(word).search(clause)]
    return max(found, key=lambda word: (len(word), word)) if found else None


# A generic pattern names a clause only by its words: placeholders alone match every clause that prints a cost.
GENERIC_WORD = re.compile(r'[a-z]{2}', re.IGNORECASE)


def generic_clause(text):
    """Text with its mana symbols and numbers made generic, as the compiler words a blocker's clause."""
    return re.sub(r'\d+', '{number}', re.sub(r'\{[^}]+\}', '{mana}', text))


def blocker_families(blocker, policy, card=None):
    """The families a compiler blocker is about: `unsupported_keyword: deathtouch` is the deathtouch family's.

    With its `card`, a clause that starts with a keyword the card prints is that keyword's (`equip {mana}`), and
    one naming it or its participle is too when the keyword's family is unbuilt (`equipped creature gets +1/+1.`
    is equip's; a gap about flying is not the built flying rule's). A layout blocker is its layout's, and a
    loyalty ability is the planeswalker type's. A clause containing a text pattern with its numbers and mana
    made generic is that pattern's family.
    """
    clause = str(blocker.get('ability_clause') or '')
    source = card['source'] if card else {}
    printed = [str(word).lower() for word in source.get('keywords') or []]
    fragments = tuple(blocker.get('semantic_fragments', []))
    key = (blocker.get('gap_kind'), clause, fragments, tuple(printed),
           bool(card) and 'Planeswalker' in proven_features.card_type_words(source))
    if key not in policy.claims:
        policy.claims[key] = frozenset(_blocker_families(blocker, policy, clause, source, printed))
    return policy.claims[key]


def _blocker_families(blocker, policy, clause, source, printed):
    words = [clause] + [item.split(':', 1)[1] for item in blocker.get('semantic_fragments', [])
                        if item.startswith('keyword:')]
    lead = leading_keyword(clause.lower(), printed)
    probe = {'keywords': words + ([lead] if lead else []), 'oracle_text': clause}
    if blocker.get('gap_kind') == 'unsupported_layout':
        probe['layout'] = clause.strip().lower()
    if source and loyalty_ability(clause, source):
        probe['type_line'] = source.get('type_line')
    found = set(policy.matcher.named(probe))
    # The compiler's unpayable-cost blocker (`cost:hybrid`, `cost:phyrexian`) is its cost symbols' family's.
    for item in blocker.get('semantic_fragments', []):
        if item.startswith('cost:'):
            for symbol in COST_FRAGMENTS.get(item[len('cost:'):], ()):
                found.update(policy.matcher.costs.get(symbol, ()))
    lowered = clause.lower()
    found.update(name for name, generic in policy.generic_patterns if generic in lowered)
    word = named_keyword(lowered, printed) if printed else None
    if word:
        found.update(name for name in policy.matcher.keywords.get(word, ()) if name not in policy.referenced)
    probe = {'source': {'oracle_text': clause, 'type_line': ''}}
    return found | {name for name, (_, test) in FAMILIES.items() if test(probe)}


COLOR_WORDS = re.compile(r'\b(white|blue|black|red|green)\b')
LAND_WORDS = re.compile(r'\b(plains|islands?|swamps?|mountains?|forests?)\b')
# The job contract admits eight cards to an implementation job; a larger cycle is cut into even parts.
SIBLING_CARDS = 8


def rules_text(card):
    """The card's Oracle text without reminder text: Short Sword's rules are as short as Bonesplitter's."""
    return re.sub(r'\s+', ' ', re.sub(r'\([^)]*\)', '', card['source'].get('oracle_text') or '')).strip()


def generic_text(card):
    """The card's rules text with its name, colors, basic land words and colored mana made generic; None if textless."""
    source = card['source']
    text = source.get('oracle_text') or ''
    if not text.strip():
        return None
    name = source.get('name') or card['name']
    text = re.sub(r'\([^)]*\)', '', text.replace(name, '~').replace(name.split(',')[0], '~').lower())
    text = LAND_WORDS.sub('LAND', COLOR_WORDS.sub('COLOR', re.sub(r'\{[wubrg]\}', '{M}', text)))
    return re.sub(r'\s+', ' ', re.sub(r'\ban\b', 'a', text)).strip()


def sibling_key(card):
    """Cards that are one card printed several times over: a cycle differs only in its name, color and land type.

    The five Mana Batteries, the Circles of Protection, ten fetch lands: one change implements them all and one
    reviewer should see them together. Sorting alone put them side by side and then cut every four, wherever
    the cut fell. A card with no text is nobody's sibling; its cases are generated.
    """
    text = generic_text(card)
    if text is None:
        return None
    types = (card['source'].get('type_line') or '').lower().split('\u2014')[0].strip()
    return LAND_WORDS.sub('LAND', COLOR_WORDS.sub('COLOR', types)) + '|' + text


def effect_shape(card):
    """What a compiled card's rules do, with its numbers generic as well, so cards whose cases prove the same
    kind of effect share a packet. Sorting compiled cards by type line put Goblin War Wagon, Myr Moonvessel and
    two Scarecrows beside three "+N/-N when it attacks or blocks" creatures (2026-09-23); with this key the
    creatures that pump alike, the ones that add mana on dying, the ones that choose a color as they enter each
    fill packets together, and a textless card sorts first."""
    text = generic_text(card)
    return '' if text is None else re.sub(r'\d+', 'N', text)


def packed(members, size):
    """Cut an ordered list into packets of `size`, never through a cycle; a cycle larger than that goes alone."""
    units, where = [], {}
    for card in members:
        key = sibling_key(card)
        if key is not None and key in where:
            units[where[key]].append(card)
            continue
        if key is not None:
            where[key] = len(units)
        units.append([card])
    packets, current = [], []
    for unit in units:
        if len(unit) > size:
            if current:
                packets.append(current)
                current = []
            parts = -(-len(unit) // SIBLING_CARDS)
            width = -(-len(unit) // parts)
            packets.extend(unit[i:i + width] for i in range(0, len(unit), width))
            continue
        if len(current) + len(unit) > size:
            packets.append(current)
            current = []
        current = current + unit
    if current:
        packets.append(current)
    return packets


def _cluster(card):
    """Cards whose blockers name the same operations tend to need one change."""
    return tuple(sorted({f for b in card['blockers'] for f in b.get('semantic_fragments', [])
                         if not f.startswith(('selection:', 'scope:'))}))


def describe_family(name, policy=None):
    """A review family's wording from the accepted registry or built-in rule."""
    if name in FAMILIES:
        return FAMILIES[name][0]
    return (policy.descriptions if policy else proven_features.described())[name]


def spec(families, policy=None):
    if not families:
        return SPEC
    shared = '; '.join(describe_family(name, policy) for name in families)
    return (SPEC + ' These cards also rely on ' + shared + '. If the base lacks it, build it once '
            'as shared engine support, not per card.')


def card_grant(cards):
    """Each card's case pair and support shard under its own set, and the playtest evidence of every set touched."""
    exact, required = set(), set()
    for code, members in contract.cards_by_set({'cards': cards}).items():
        grant = coordinator.parsed_path_grant(code, members)
        exact.update(grant['exact'])
        required.update(grant['required'])
    return {'exact': sorted(exact), 'required': sorted(required), 'max_changed_files': len(exact)}


def identify(value, kind):
    """Name a corpus-wide packet by its content: `corpus-KIND-TOKEN`, whatever sets its cards come from."""
    token = sources.digest(value)[:32]
    value['job_id'] = f'{CORPUS}-{kind}-{token}'
    value['capability_id'] = f'{CORPUS}.{kind}.{token}'
    value['claims']['source_domains'] = [f'compliance.{CORPUS}.{token}']
    return value


def packet(base, cards, *, harvest=False, policy=None):
    grant = card_grant(cards)
    value = {
        'contract': contract.JOB_CONTRACT,
        'schema_version': 1,
        'job_id': '',
        'base_ref': base,
        'set_code': contract.card_set(cards[0]),
        'job_kind': 'parsed-consumer',
        'route': 'A',
        'delivery_scope': 'card-local',
        'cards': cards,
        'examples': [],
        'capability_id': '',
        'contract_spec': (HARVEST_SPEC if harvest
                          else spec(sorted({f for card in cards for f in card_families(card, policy)}), policy)),
        'claims': {'semantic': [], 'source_domains': [], 'serialized_boundaries': []},
        'path_grant': {**grant, 'roots': list(contract.OPEN_GRANT_ROOTS),
                       'max_changed_files': contract.OPEN_GRANT_MAX_FILES},
        'evidence': {'compiler_tests': [], 'foundation_cases': [], 'set_cases': [c['case_id'] for c in cards],
                     'roundtrip_tests': [], 'runtime_tests': [], 'performance_workloads': []},
        'dependencies': [],
    }
    # A pioneer may build a shared rule its family still lacks, so the foundation editor takes it. Consumers keep
    # the Luna default, which a job records by omission.
    if not harvest and job_pioneers(value, policy):
        value['execution_profile'] = profiles.editor_role(value['job_kind'], pioneer=True)
    return identify(value, 'ev' if harvest else 'cap')


FOUNDATION_SPEC = (
    'Build {rules} once, as shared support in its canonical typed owner: a game-neutral procedure in the shared '
    'engine vizier-engine (Magic supplies its hook and vocabulary in vizier-magic), a game-neutral effect as a '
    'shared EffectPrimitive variant in vizier-content-text that Magic reaches as EffectSpec::Primitive with its '
    'hash tags kept, and otherwise Oracle compiler recognition and lowering, typed IR, the Magic engine or '
    'runtime, rules text; for every card that prints it, with focused tests beside that code. Prove it with new '
    'foundation cases: .mtg/.check pairs under compliance/cases/foundation/ '
    'whose foundation. IDs exercise the rule on generic subjects, including the variants its printed wording '
    'covers and a near miss. Then register it: in policy/proven-features.json add or extend the entry named '
    '{names} so its proof lists those foundation case IDs, and give every entry you add or split its '
    '"template": "keyword", "shape" or "none" (with a one-line template_reason saying why no class template '
    'expresses it). check runs every registered proof case and audit refuses the packet until the registry '
    'references {each} with proof. The assigned cards are exemplars: '
    'make each work end to end with one canonical .mtg/.check pair and link the new foundation cases to it '
    'with foundation-cases. Build nothing beyond the rule and its exemplars; the family\'s other cards follow '
    'in consumer packets once this registration reaches main.')
# A family the planner discovered (`card_agent_gap_discovery`) is not in the registry yet: its job carries
# the entry (`registration`) and the gate holds the landed entry to it.
DISCOVERY_SPEC = (
    ' The planner discovered {names} from a compiler gap {counts} pending cards share; the registry does not '
    'have {it_them} yet. Register {it_them} by adding exactly this entry to the feature list, every field as '
    'written, adding only its proof cases and, if you add a template, its template fields: {entries}. Its '
    'template classification is the planner\'s proposal: declare another kind when the family calls for it (a '
    '"none" with its one-line template_reason and no shape field, which the review weighs against the pending '
    'cards). The gate refuses a landed entry that differs from it in anything else.')
TEMPLATE_SPEC = (
    ' {names} {is_are} a keyword a class template can express, so the registration also adds its template: '
    'make the entry substitutable with a foundation case whose one generic subject a real card can replace, '
    'with its subject role, bounds and compatible_keywords, so a creature whose only text is this keyword is '
    'verified by generated cases without a model. template-check and check run the template as written, '
    'without the keyword on its generic subject (it must fail) and with each covered exemplar in its place.')
# A shape template's registration (card_class_shapes, card_class_triggers): the shape, its template and the
# class compiler's decoder.
SHAPE_TEMPLATE_SPEC = (
    ' {names} {is_are} a whole-text shape a class template can express, so the registration also adds its '
    'template: define the shape under the entry\'s name in scripts/card_class_shapes.py (a triggered one in '
    'scripts/card_class_triggers.py, an Equipment one in scripts/card_class_equipment.py) with its pattern and '
    'parameters and the class compiler\'s decoder for the '
    'compiled ability, and make the entry substitutable with a foundation case whose generic source subject a '
    'real card can replace, so a card whose whole text is the shape is verified by generated cases without a '
    'model. A shape a creature prints is also composed from the start: declare "composition": "executed" in '
    'each of its template rows\' subject_contract, so a creature printing it beside templated keywords and other '
    'shapes is verified the same way. template-check and check run the template as written, with its mutant (it '
    'must fail), with each covered exemplar in its place, and each pair the pending composed cards need: your '
    'template with the card\'s other unit on its generic subject must pass and fail without its own ability, '
    'and every other composing template must do the same with your shape. A pair that fails because the other '
    'unit decides the case is an exclusion: name it in that row\'s excluded_keywords or excluded_shapes and say '
    'in the entry\'s comment which assertion it protects.')


# A foundation that claims typed-ir must name exact serialization roundtrip tests (contract
# `validate_serialization_evidence`). Its editor writes the new rule's own tests under the open grant, as it
# writes its compiler tests; the declared guard is the existing whole-artifact roundtrip, which every typed-IR
# change must keep byte-exact. Without it no typed-ir family could be planned: on 2026-10-06 the saga and
# planeswalker holds lifted and every campaign tick failed building their foundations.
TYPED_IR_ROUNDTRIP_GUARD = ('vizier-content-magic-compiler::artifact_tests::tests::'
                            'artifact_round_trip_is_byte_deterministic_without_source_parsing')


def registration(cards, families, policy):
    """The discovered entries a foundation for `families` must register, with its exemplars; None if none."""
    entries = [policy.registrations[name] for name in families if name in policy.registrations]
    if not entries:
        return None
    return {'entries': entries, 'exemplars': [card['oracle_id'] for card in cards]}


def discovery_spec(value):
    entries = value['entries']
    return DISCOVERY_SPEC.format(
        names=', '.join(f'"{entry["name"]}"' for entry in entries),
        counts=' and '.join(str(entry['discovered']['cards']) for entry in entries),
        it_them='it' if len(entries) == 1 else 'them',
        entries=' '.join(json.dumps(entry, sort_keys=False, ensure_ascii=False) for entry in entries))


def foundation_packet(base, cards, families, policy=None):
    """One family foundation: build, prove and register `families`, shown on a few exemplar `cards`."""
    grant = card_grant(cards)
    registry = foundation_family.REGISTRY
    quoted = ', '.join(f'"{name}"' for name in families)
    # The accepted base's registry decides which families claim their class template. A discovered family's
    # proposed classification asks for the template without claiming it, so its editor may still declare none.
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    templated = [foundation_template.CLAIM + name for name in families
                 if name in policy.templated and name not in policy.registrations]
    discovered = registration(cards, families, policy)
    template_specs = ''.join(spec.format(names=', '.join(f'"{name}"' for name in names),
                                         is_are='is' if len(names) == 1 else 'are')
                             for spec, names in ((TEMPLATE_SPEC, [name for name in families if name in policy.templated
                                                                  and name not in policy.shaped]),
                                                 (SHAPE_TEMPLATE_SPEC, [name for name in families
                                                                        if name in policy.shaped]))
                             if names)
    # A class template may need a new subject contract or numeric derivation in the class generator.
    template_paths = list(foundation_template.PATHS) if template_specs else []
    # A family whose rule changes a serialized boundary claims it. The grant holds the format files for it, and
    # for any foundation whose editor holds open boundary authority (`serialized.open_authority`): that editor
    # changes a boundary no family registered yet in its own turn rather than parking needs_foundation.
    boundaries = sorted({boundary for name in families for boundary in policy.boundaries.get(name, ())})
    editor = profiles.editor_role('typed-foundation')
    open_authority = profiles.large_model_editor(editor)
    format_paths = (sorted(foundation_authority.FORMAT_PATHS
                           | (foundation_authority.OPEN_FORMAT_PATHS if open_authority else frozenset()))
                    if boundaries or open_authority else [])
    value = {
        'contract': contract.JOB_CONTRACT,
        'schema_version': 1,
        'job_id': '',
        'base_ref': base,
        'set_code': contract.card_set(cards[0]),
        'job_kind': 'typed-foundation',
        'route': 'B',
        'delivery_scope': 'engine-local',
        'cards': cards,
        'examples': [],
        'capability_id': '',
        'contract_spec': FOUNDATION_SPEC.format(
            rules='; '.join(describe_family(name, policy) for name in families), names=quoted,
            each='it' if len(families) == 1 else 'each of them') + template_specs
            + (discovery_spec(discovered) if discovered else ''),
        'claims': {'semantic': [foundation_family.CLAIM + name for name in families] + templated,
                   'source_domains': [], 'serialized_boundaries': boundaries},
        # Registering is an exit condition, so the registry is a required path of the grant.
        'path_grant': {'exact': sorted({*grant['exact'], registry, *template_paths, *format_paths}),
                       'required': sorted({*grant['required'], registry}),
                       'roots': list(contract.OPEN_GRANT_ROOTS), 'max_changed_files': contract.OPEN_GRANT_MAX_FILES},
        'evidence': {'compiler_tests': [], 'foundation_cases': [], 'set_cases': [c['case_id'] for c in cards],
                     'roundtrip_tests': [TYPED_IR_ROUNDTRIP_GUARD] if 'typed-ir' in boundaries else [],
                     'runtime_tests': [], 'performance_workloads': []},
        'dependencies': [],
        'execution_profile': editor,
    }
    if discovered:
        value['registration'] = discovered
    return identify(value, 'fnd')


def candidates(code, audited, by_id, excluded, *, admitted=frozenset()):
    """Unadmitted parsed or unsupported cards of one set, in catalog order, each carrying that set."""
    cards = []
    for row in audited.values():
        if row['status'] in {'parsed', 'unsupported'} and row['oracle_id'] not in excluded:
            if row['oracle_id'] in admitted:
                continue
            card = coordinator.card_packet(code, row, by_id[row['oracle_id']])
            card['blockers'] = card['blockers'][:MAX_BLOCKERS]
            cards.append(card)
    return cards


def release_order(frames):
    """The frames' set codes by release date, the set code breaking a tie; the first that prints a card is its
    canonical set."""
    return sorted(frames, key=lambda code: (frames[code].get('released_at') or '9999-12-31', code))


def canonical_pool(frames, admitted=frozenset()):
    """Every set's candidates as (set code, card) pairs, each Oracle identity once, under its canonical set.

    A reprint is a candidate in every imported set that prints it, and each set's pool used to plan it again; only
    selection kept two packets from taking it. Its canonical set is the earliest-released set among those, the
    set code breaking a tie: the printing the supported pack keeps as a reprint's representative
    (`supported_cards.assemble_publication`), so a newly imported set never moves a card. Pairs are in catalog
    order: sets by release, then each set's audit order. `admitted` cards go to the class template path.
    """
    chosen = {}
    for code in release_order(frames):
        frame = frames[code]
        for card in candidates(code, frame['audited'], frame['sources'], set(frame['excluded']), admitted=admitted):
            chosen.setdefault(card['oracle_id'], (code, card))
    return list(chosen.values())


def foundations(base, cards, policy=None):
    """One foundation packet for each unbuilt family among `cards`, (set code, card) pairs in catalog order.

    See `foundation_plans` for the exemplars it chooses.
    """
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    return [foundation_packet(base, [cards[index][1] for index in chosen], families, policy)
            for families, chosen in foundation_plans(cards, policy)]


def foundation_plans(cards, policy):
    """[(sorted families, exemplar indices into `cards`)], one per foundation packet `foundations` plans.

    Its exemplars are the simplest cards that need the rule: first those whose only unbuilt family is this one,
    then by fewest other compiler blockers, then by shortest rules text without reminder text, catalog order
    last. They may come from
    any set, since each card carries its own; the extra ones have no other blocker at all. A card
    that also needs another unbuilt family is no exemplar: it waits for both rules as a consumer. When every card
    of a family needs another one, the family waits for a foundation of that other family, unless none of them
    has a clean exemplar either; then the simplest such card builds its whole unbuilt set in one packet, so two
    rules that are only ever printed together cannot wait on each other forever.

    A held family gets no foundation, and a card that needs one is no exemplar for any family: it waits on the
    hold (`card_holds`), so a family printed only beside a held one waits too.
    """
    unbuilt = [card_pioneers(card, policy) for _, card in cards]
    members = {}
    for index, names in enumerate(unbuilt):
        if names & policy.held.keys():
            continue
        for name in names:
            members.setdefault(name, []).append(index)
    clean = {name for name, found in members.items() if any(unbuilt[index] == {name} for index in found)}

    def rank(index, name):
        card = cards[index][1]
        other = sum(1 for blocker in card['blockers'] if name not in blocker_families(blocker, policy, card))
        return (len(unbuilt[index]), other, len(rules_text(card)), index)
    planned, seen = [], set()
    for name in sorted(members):
        eligible = members[name] if name in clean else [
            index for index in members[name] if not (unbuilt[index] - {name}) & clean]
        if not eligible:
            continue
        ranked = sorted(eligible, key=lambda index: rank(index, name))
        families = unbuilt[ranked[0]]
        if families in seen:
            continue
        seen.add(families)
        chosen = ranked[:1] + [index for index in ranked[1:] if unbuilt[index] == families
                               and rank(index, name)[1] == 0][:FOUNDATION_CARDS - 1]
        planned.append((sorted(families), chosen))
    return planned


def jobs(base, pool, *, policy=None):
    """The corpus's unadmitted parsed or unsupported cards, (set code, card) pairs, grouped by review family.

    Groups span every set: a family whose cards are spread one or two per set still fills packets. `pool` holds
    each Oracle identity once (`canonical_pool`). A card that needs a held family is in no packet; it waits on
    the hold (`card_holds`).
    """
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    # Current whole-card coverage contracts are class templates. Their admitted consumers go to that generator.
    # A card that compiles and names only registered rules joins a compiled-card consumer packet of eight; the
    # rest need implementation, and a card naming an unbuilt rule waits for its foundation.
    priority = priority_cards()
    planned, groups = [], {}
    for _, card in pool:
        if card_holds(card, policy):
            continue
        # A compiled card needs only its own case, so compiled cards share one corpus-wide group sorted by
        # feature: splitting them by feature signature left most compiled cards in packets of one. Blocked
        # cards still group by the rules their implementation touches.
        ready = compiled(card, policy)
        groups.setdefault((not ready, () if ready else tuple(card_families(card, policy))), []).append(card)
    shared = shared_gaps([card for _, card in pool], policy)
    # Blocked groups, and the cards in each, go largest shared gap first: without it the cards no family
    # names came out near alphabetically, equipment at packet 116 and planeswalkers at 4,594.
    order = {key: min(shared[c['oracle_id']] for c in members) for key, members in groups.items()}
    for key in sorted(groups, key=lambda key: (key[0], order[key] if key[0] else (), key)):
        harvest = not key[0]
        members = sorted(groups[key], key=lambda c: (
            c['oracle_id'] not in priority, bool(c['blockers']), () if harvest else shared[c['oracle_id']],
            tuple(card_families(c, policy)) if harvest else (), effect_shape(c) if harvest else '', _cluster(c),
            coordinator.parsed_signature(c['source']), c['name'], c['oracle_id']))
        planned.extend(packet(base, cards_, harvest=harvest, policy=policy)
                       for cards_ in packed(members, HARVEST_CARDS if harvest else PACKET_CARDS))
    return planned


def shared_gaps(cards, policy):
    """{Oracle ID: sort key} putting the card whose commonest gap cluster (`gap_discovery.gap_key`) the most
    pool cards share first, the cluster itself next, so its cards pack together; a card with no gap sorts last."""
    from card_agent_gap_discovery import built_keywords, gap_keys
    built = built_keywords(policy)
    keys = {card['oracle_id']: gap_keys(card, built) for card in cards}
    counts = {}
    for found in keys.values():
        for key in found:
            counts[key] = counts.get(key, 0) + 1
    return {identity: min(((-counts[key], key) for key in found), default=(0, ())) for identity, found in keys.items()}


def unlock_weights(possible, policy=None):
    """How many waiting cards each packet's unbuilt rules hold back, across the whole pool.

    A foundation weighs as many distinct cards as its rules gate in every candidate packet, so the rule whose
    registration would release the most cards is built first. A packet that waits on no such rule weighs
    nothing. A card counts once, though a foundation's exemplars also sit in their family's consumer packets.
    """
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    return _weights(possible, [job_pioneers(job, policy) for job in possible], policy)


def _weights(possible, pioneers, policy):
    gated = {}
    for job, names in zip(possible, pioneers):
        for name in names:
            gated.setdefault(name, set()).update(card['oracle_id'] for card in job['cards']
                                                 if name in card_pioneers(card, policy))
    return [len(set().union(*(gated[name] for name in names))) for names in pioneers]


def slot_bound(value):
    """Validate a cohort's reserved slots: how many compiled-card and other packets it may add before lending."""
    if (not isinstance(value, dict) or set(value) != {'compiled', 'other', 'free'}
            or any(type(value[key]) is not int or value[key] < 0 for key in value)
            or not 1 <= value['free'] <= 64 or max(value['compiled'], value['other']) > value['free']):
        raise ValueError('cohort slots need compiled, other and free packet counts')
    return value


def lane_room(value):
    """Validate the staging room per integration lane a cohort was planned against (card_agent_optimistic.room)."""
    from card_agent_optimistic import LANES
    if (not isinstance(value, dict) or set(value) != set(LANES)
            or any(type(value[key]) is not int or value[key] < 0 for key in value)):
        raise ValueError('cohort lane room needs model and cases-only packet counts')
    return value


def select(target, possible, max_cards, max_packets=4, *, harvest_only=False, policy=None, slots=None,
           admissions=(), lanes=None):
    """Choose admissible packets, largest unlock first, one foundation per unbuilt rule.

    A card whose family is unbuilt waits for that family's foundation packet and then for its registration to
    reach the base; only then does it join an ordinary consumer packet. Packets still in flight from before
    foundation packets existed hold their families the same way. A parked or review-failed packet holds its
    families until an operator releases it (`HOLDING`).

    `slots` splits a rolling campaign's free in-flight room: up to `compiled` compiled-card consumer packets
    and `other` foundation or capability packets, taken alternately so neither kind spends the cohort's card
    allowance first. Room one kind cannot use is then lent to the other.

    `lanes` is staging's room per integration lane (card_agent_optimistic.room). A packet whose lane has no
    room left is not admissible, whatever its rank and whatever slots lend: intake admits the cohort as one
    transaction, so one such packet would hold the whole cohort at `staging-capacity`.
    """
    policy = policy or FamilyPolicy.from_entries(proven_features.features())
    from card_agent_optimistic import lane as lane_of
    from card_agent_optimistic_release import retired
    if lanes is not None:
        lane_room(lanes)
    gone = retired(target)
    rows = [(r['id'], r['status'], json.loads(r['job'])) for r in target.execute('SELECT id,status,job FROM packets')]
    held = [job for identity, status, job in rows if status in HOLDING and identity not in gone]
    # A discovered family whose foundation is in flight or parked stays a family until its registration reaches
    # the base, though the pool without its exemplars may no longer discover it.
    policy = policy.with_registrations([entry for job in held
                                        for entry in (job.get('registration') or {}).get('entries', ())])
    prior_cards, holding = set(), set()
    for identity, _, job in rows:
        if identity not in gone:   # an owner retired it (card_agent_optimistic_release); its cards are free again
            prior_cards.update(c['oracle_id'] for c in job['cards'])
    for job in held:
        holding.update(job_pioneers(job, policy))
    chosen, state = [], {'cards': 0, 'lanes': dict.fromkeys(lanes or (), 0)}
    # Preserve ordering for retained evidence packets. Grouping and settlement
    # are scheduling facts; only fresh whole-card proof can release consumers.
    priority = priority_policy()
    listed = listed_features(possible, priority, policy)
    # Across the whole corpus, catalog order would put a rule gating hundreds of cards in a late set behind
    # small work in early ones. The foundation for the largest unlock goes first; packets that wait on nothing
    # keep catalog order and fill the slots the one-foundation rule leaves. The owner's cards, and the
    # foundations of the features the owner listed or those cards wait on, go before all of them.
    locks = [set(job_pioneers(job, policy)) for job in possible]
    weights = _weights(possible, locks, policy)
    ordered = sorted(range(len(possible)), key=lambda index: (
        not (has_priority(possible[index], priority.cards)
             or set(foundation_family.families(possible[index])) & listed),
        not is_harvest(possible[index]), -weights[index], index))

    def admissible(index):
        job, locked = possible[index], locks[index]
        identities = {c['oracle_id'] for c in job['cards']}
        # A retired assignment keeps its identity: an identical packet waits for the next base.
        return not (index in taken or job['job_id'] in gone or harvest_only and not is_harvest(job)
                    # The canary fence admits no packet with dependencies, and a serialized boundary claim
                    # only under a large-model foundation profile or an operator approval
                    # (card_agent_optimistic_cutover.reservation). Choosing one it refuses failed the whole
                    # cohort every tick: from 14:47 on 2026-09-26 the heaviest foundation was hybrid-mana's,
                    # which claims snapshot-codec and state-schema, and nothing was admitted. A packet the
                    # fence would refuse waits for its approval; the next one takes its slot.
                    or job.get('dependencies') or not serialized.admits(job, admissions)
                    or identities & prior_cards
                    or state['cards'] + len(identities) > max_cards
                    or lanes is not None and state['lanes'][lane_of(job)] >= lanes[lane_of(job)]
                    or locked and not foundation_family.applies(job) or locked & holding
                    # A packet planned before its family was held stays out.
                    or locked & policy.held.keys())

    def take(index):
        taken.add(index)
        chosen.append(possible[index])
        state['cards'] += len(possible[index]['cards'])
        if lanes is not None:
            state['lanes'][lane_of(possible[index])] += 1
        prior_cards.update(c['oracle_id'] for c in possible[index]['cards'])
        holding.update(locks[index])
    taken = set()
    if slots is not None:
        slot_bound(slots)
        max_packets = min(max_packets, slots['free'])
        kinds = {True: [i for i in ordered if is_harvest(possible[i])],
                 False: [i for i in ordered if not is_harvest(possible[i])]}
        caps, counts = {True: slots['compiled'], False: slots['other']}, {True: 0, False: 0}
        progress = True
        while progress and len(chosen) < max_packets:
            progress = False
            for kind in (True, False):
                if counts[kind] >= caps[kind] or len(chosen) >= max_packets:
                    continue
                index = next((i for i in kinds[kind] if admissible(i)), None)
                if index is not None:
                    take(index)
                    counts[kind] += 1
                    progress = True
    for index in ordered:
        if len(chosen) >= max_packets:
            break
        if admissible(index):
            take(index)
    return chosen


def foundation_duplicates(target, family=None):
    """{family: [{'id', 'status'}]} for each family two or more unreleased foundation packets build.

    Read-only: it shows duplicates for an operator to resolve and releases nothing. `family` (`transform` or
    `feature:transform`) limits it to one.
    """
    from card_agent_optimistic_release import retired
    gone = retired(target)
    family = family and family.removeprefix(foundation_family.CLAIM)
    found = {}
    for row in target.execute('SELECT id,status,job FROM packets ORDER BY id'):
        if row['status'] == 'released' or row['id'] in gone:
            continue
        for name in foundation_family.families(json.loads(row['job'])):
            if family in (None, name):
                found.setdefault(name, []).append({'id': row['id'], 'status': row['status']})
    return {name: packets for name, packets in sorted(found.items()) if len(packets) > 1}
