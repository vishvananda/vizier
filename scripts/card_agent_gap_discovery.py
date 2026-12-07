"""Discover the shared compiler gaps no registered family names, and plan them as families.

The capability planner (`card_agent_optimistic_capability`) sorts every pending card into one of three
buckets. A card that compiles and names only built rules joins a compiled-card consumer packet. A card naming a
registered family the base has not built waits for that family's foundation packet. Every other card has
compiler blockers no family names, and used to go four at a time into implementation packets in near
alphabetical order, so a rule such as equip, printed by six hundred pending cards, would have been built ad hoc
in three hundred packets.

Discovery clusters those blockers into candidate families: a keyword blocker (or a syntax blocker that starts
with a keyword the card prints, `equip {mana}`, or names it or its participle, `equipped creature gets
+{number}/+{number}.`) is its keyword's; a layout blocker is its layout's; a loyalty ability on a planeswalker
is the planeswalker card type's; any other syntax blocker is its generic ability clause, registered as literal text patterns only when the clause or its instances are found in the cards'
Oracle text by the registry's own matcher. A candidate whose matcher would also name cards that compile, or
too many cards without the gap, is imprecise and is only reported.

At plan time (`plan_policy`) every precise candidate naming at least `DISCOVERY_MIN_CARDS` pending cards, and
every one the operator's priority policy lists, joins the plan-time `FamilyPolicy` beside the accepted registry.
The planner then treats it exactly as a registered unbuilt family: one foundation packet, ordered by unlock
weight, whose job carries the proposed registry entry (`registration`) and whose editor lands that entry with
proof; its consumers wait for the registration to reach the base. Nothing here writes to the repository except
the `propose` command, which an operator runs to register a candidate by hand.
"""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, replace
import datetime
import hashlib
import json
from pathlib import Path
import re
import subprocess

import card_agent_foundation_opt_out as opt_out
import card_agent_optimistic_capability as capability
import card_agent_proven_features as proven_features

ROOT = Path(__file__).resolve().parents[1]
RULES = ROOT / 'research/snapshots/magic-comprehensive-rules-2026-08-07.txt'
# A candidate naming at least this many pending cards becomes a plan-time family. The operator's priority
# policy may lower or raise it (`discovery_min_cards`) and may list candidates below it by name.
DISCOVERY_MIN_CARDS = 8
# The literal instances one generic clause may register as text patterns (`equipped creature gets +1/+1.`).
MAX_INSTANCES = 8
# A matcher may name blocked cards that lack the gap (they print the text, their blocker is worded otherwise)
# up to this share of the cards it names with the gap; one compiling card is never acceptable.
MAX_STRAY_SHARE = 0.1
GAP_KINDS = ('unsupported_keyword', 'unsupported_syntax', 'unsupported_layout', 'unpayable_cost')
# The rule each class of cost symbol (`proven_features.COST_CLASSES`) is defined in.
COST_RULES = {'hybrid': '107.4e', 'generic-hybrid': '107.4e', 'phyrexian': '107.4f'}
PLACEHOLDERS = {r'\{number\}': r'(?:\d+|x)', r'\{mana\}': r'\{[^}]+\}'}
WORD = re.compile(r"[a-z0-9']+")
LAYOUT_RULES = {'transform': 'double-faced cards', 'modal_dfc': 'double-faced cards', 'meld': 'meld',
                'adventure': 'adventurer cards', 'prepare': 'preparation cards', 'mutate': 'mutate'}


def printed(card) -> list[str]:
    return [str(word).lower() for word in card['source'].get('keywords') or []]


def gap_key(blocker, card, built=frozenset()):
    """The cluster a compiler blocker belongs to: (kind, value), or None for a blocker that is no feature.

    A clause that only names a keyword whose rule is `built` (`creatures you control have flying.`) is its own
    clause's: the built rule is not what it lacks."""
    kind = blocker.get('gap_kind')
    clause = str(blocker.get('ability_clause') or '').strip().lower()
    if kind not in GAP_KINDS or not clause:
        return None
    if kind == 'unsupported_layout':
        return ('layout', clause)
    if kind == 'unpayable_cost':
        # A cost the engine cannot pay is its symbols' family's, never a clause's.
        symbol = next((item[len('cost:'):] for item in blocker.get('semantic_fragments', [])
                       if item.startswith('cost:') and item[len('cost:'):] in capability.COST_FRAGMENTS), None)
        return ('cost', symbol) if symbol else None
    if kind == 'unsupported_keyword':
        return ('keyword', clause)
    words = printed(card)
    lead = capability.leading_keyword(clause, words)
    if lead:
        return ('keyword', lead)
    if capability.loyalty_ability(clause, card['source']):
        return ('type', 'Planeswalker')
    word = capability.named_keyword(clause, [word for word in words if word not in built])
    return ('keyword', word) if word else ('text', clause)


def gap_keys(card, built=frozenset()) -> tuple:
    """Every cluster a card's blockers fall in, sorted."""
    return tuple(sorted({key for blocker in card['blockers'] if (key := gap_key(blocker, card, built)) is not None}))


def built_keywords(policy) -> frozenset:
    """The printed keywords whose families the registry references with proof."""
    return frozenset(word for name, words, *_ in policy.index if name in policy.referenced for word in words)


@dataclass(frozen=True)
class Candidate:
    key: tuple
    name: str
    description: str
    # The registry matcher: {'keywords' | 'text_patterns' | 'layouts' | 'card_types': [...]}, or None.
    matcher: dict | None
    # Pending cards with the gap, and those of them the matcher names (the family's own cards).
    cards: tuple
    matched: tuple
    # Pending cards the matcher names without the gap: blocked ones, then compiling ones.
    stray: int = 0
    stray_compiled: int = 0
    problem: str | None = None
    sets: tuple = ()
    # The proposed template classification (`classify`): keyword, shape or none with its reason.
    template: str = 'none'
    template_reason: str | None = None

    @property
    def precise(self) -> bool:
        return self.problem is None

    def entry(self, at: str) -> dict:
        """The registry entry this candidate proposes, unproven, in the registry's field order."""
        value = {'name': self.name, 'description': self.description, 'template': self.template}
        if self.template == 'none':
            value['template_reason'] = self.template_reason
        value.update(self.matcher)
        if self.template == 'shape':
            value['shape'] = self.name
        return {**value, 'proof': [], 'discovered': {'at': at, 'cards': len(self.matched)}}


def rules_index(path: Path | None = None) -> dict:
    """{lowercased heading: rule number} and {ability words}, from the Comprehensive Rules text (empty if absent)."""
    path = path or RULES
    try:
        text = path.read_text(encoding='utf-8')
    except OSError:
        return {'headings': {}, 'ability_words': frozenset(), 'lines': ()}
    headings = {}
    for number, title in re.findall(r'^(\d{3}(?:\.\d+)?)\. (.+?)\s*$', text, re.M):
        headings[title.lower()] = number   # the body repeats the contents; its line comes last
    words = re.search(r'^207\.2c .*?The ability words are (.+?)\.\s*$', text, re.M)
    ability = frozenset(re.sub(r'^and ', '', word.strip()) for word in words.group(1).split(',')) if words else frozenset()
    return {'headings': headings, 'ability_words': ability,
            'lines': tuple(re.findall(r'^(\d{3}\.\d+[a-z]?) (.+)$', text, re.M))}


def keyword_rule(word: str, rules: dict) -> str | None:
    """The rule a keyword, keyword action, ability word or predefined token is defined in."""
    if word in rules['headings']:
        return rules['headings'][word]
    if word in rules['ability_words']:
        return '207.2c'
    bounded = re.compile(r'\b' + re.escape(word) + r'\b', re.I)
    for number, line in rules['lines']:
        if number.startswith('111.10') and re.match(r'an? ' + re.escape(word) + r' token', line, re.I):
            return number
    for number, line in rules['lines']:
        if number.startswith(('701.', '702.')) and bounded.search(line):
            return number.rstrip('abcdefghijklmnopqrstuvwxyz')
    return None


def describe(key, rules) -> str:
    kind, value = key
    if kind == 'keyword':
        rule = keyword_rule(value, rules)
        return f'{value} (CR {rule})' if rule else value
    if kind == 'layout':
        heading = LAYOUT_RULES.get(value, f'{value} cards')
        rule = rules['headings'].get(heading)
        return f'the {value} card layout' + (f' (CR {rule})' if rule else '')
    if kind == 'layout+keyword':
        return describe(('layout', value), rules) + ' and ' + describe(('keyword', value), rules)
    if kind == 'cost':
        return f'{value} mana symbols in mana costs (CR {COST_RULES[value]})'

    if kind == 'type':
        rule = rules['headings'].get(value.lower() + 's')
        loyalty = rules['headings'].get('loyalty abilities')
        return (f'{value.lower()} cards' + (f' (CR {rule})' if rule else '')
                + (' and their loyalty abilities' + (f' (CR {loyalty})' if loyalty else '')
                   if value == 'Planeswalker' else ''))
    return f'the ability "{value}"'


def slug(text: str) -> str:
    text = text.replace('{number}', 'n').replace('{mana}', 'mana').replace('{card}', 'card')
    return re.sub(r'-+', '-', re.sub(r'[^a-z0-9]+', '-', text.lower())).strip('-') or 'gap'


def base_name(key) -> tuple[str, bool]:
    """A kebab-case family name for a cluster, and whether it had to be shortened."""
    kind, value = key
    if kind in ('layout', 'layout+keyword'):
        return 'layout-' + slug(value), False
    if kind == 'type':
        return slug(value) + '-card-type', False
    if kind == 'cost':
        return slug(value) + '-mana', False
    name = slug(value)
    if kind == 'text' and len(name) > 48:
        return name[:48].rsplit('-', 1)[0], True
    return name, False


def names(keys, registered) -> dict:
    """A stable name for each cluster: its slug, with a digest of the cluster when the slug was shortened, a
    registered family has it, or another cluster of the same kind or a keyword, layout or type cluster has it
    (`investigate.` is a clause, `investigate` the keyword), so a name never depends on the pool's counts."""
    plain = {key: base_name(key) for key in keys}
    seen = Counter((key[0] == 'text', name) for key, (name, _) in plain.items())
    result = {}
    for key, (name, shortened) in plain.items():
        if (shortened or seen[(key[0] == 'text', name)] > 1 or key[0] == 'text' and seen[(False, name)]
                or name in registered or name in capability.FAMILIES):
            name = name + '-' + hashlib.sha256(json.dumps(key).encode()).hexdigest()[:6]
        result[key] = name
    return result


class Pool:
    """The pending cards once, with what the matchers need precomputed."""

    def __init__(self, pool):
        self.cards = [card for _, card in pool]
        self.sets = {card['oracle_id']: code for code, card in pool}
        self.texts = [proven_features.REMINDER.sub(' ', card['source'].get('oracle_text') or '').lower()
                      for card in self.cards]
        self.keywords, self.layouts, self.types = defaultdict(set), defaultdict(set), defaultdict(set)
        self.costs = defaultdict(set)
        for index, card in enumerate(self.cards):
            for word in printed(card):
                self.keywords[word].add(index)
            layout = capability.card_layout(card)
            if layout:
                self.layouts[layout].add(index)
            for word in proven_features.card_type_words(card['source']):
                self.types[word].add(index)
            for symbol in proven_features.cost_classes(card['source']):
                self.costs[symbol].add(index)
        self.blocked = [bool(card['blockers']) for card in self.cards]
        self.words = defaultdict(set)
        for index, text in enumerate(self.texts):
            for word in set(WORD.findall(text)):
                self.words[word].add(index)
        self._keyword_only = {}

    def keyword_only(self, index):
        """Whether a keyword class template could cover the card, as `card_agent_foundation_opt_out.coverable`
        decides: a single-faced creature with whole-number stats whose whole text is its keywords."""
        if index not in self._keyword_only:
            import card_class_cases as classes
            card = self.cards[index]
            source = card['source']
            self._keyword_only[index] = bool(
                not capability.card_layout(card) and ' // ' not in card['name']
                and 'Creature' in (source.get('type_line') or '')
                and all(re.fullmatch(r'-?\d+', str(source.get(key) or '')) for key in ('power', 'toughness'))
                and classes.printed_keywords(source))
        return self._keyword_only[index]

    def whole_text(self, index):
        """The card's rules text as a generic clause, the form a blocker's clause takes."""
        return capability.generic_clause(capability.rules_text(self.cards[index]).lower())

    def named(self, matcher) -> set:
        found = set()
        for key, table in (('keywords', self.keywords), ('layouts', self.layouts), ('card_types', self.types),
                           ('cost_symbols', self.costs)):
            found.update(*(table.get(word, set()) for word in matcher.get(key, ())))
        found.update(*(self.containing(pattern) for pattern in matcher.get('text_patterns', ())))
        return found

    def containing(self, pattern):
        """The cards whose text contains `pattern`, looked up by its rarest whole word first."""
        inner = [match.group(0) for match in WORD.finditer(pattern)
                 if match.start() > 0 and match.end() < len(pattern)]
        scope = min((self.words.get(word, set()) for word in inner), key=len) if inner else range(len(self.texts))
        return {index for index in scope if pattern in self.texts[index]}


def clusters(pool: Pool, policy) -> dict:
    """{cluster: {card index}} over blockers no registered or built-in family claims."""
    found = defaultdict(set)
    built = built_keywords(policy)
    for index, card in enumerate(pool.cards):
        for blocker in card['blockers']:
            key = gap_key(blocker, card, built)
            if key is not None and not capability.blocker_families(blocker, policy, card):
                found[key].add(index)
    # A keyword action named like a layout (transform) is that layout's: one feature, one family.
    for key in [key for key in found if key[0] == 'keyword' and ('layout', key[1]) in found]:
        found[('layout+keyword', key[1])] = found.pop(key) | found.pop(('layout', key[1]))
    return found


def text_matchers(clause, members, pool):
    """Literal text patterns for a generic clause, most general first: the clause itself when it has no
    placeholder, else its longest literal run of three words or more (`equipped creature gets +`), else the
    instances its cards print (at most `MAX_INSTANCES`). [(matcher, None)] or [(None, why)]."""
    if not re.search(r'\{(?:number|mana|card)\}', clause):
        return [({'text_patterns': [clause]}, None)]
    found = []
    run = max(re.split(r'\{(?:number|mana|card)\}', clause), key=len)
    if len(run.split()) >= 3 and len(run.strip()) >= 12:
        found.append(({'text_patterns': [run]}, None))
    if '{card}' in clause:
        return found or [(None, 'unmatchable: the clause names the card itself')]
    instances, problem = instance_matcher(clause, members, pool)
    return found + [(instances, problem)]


def instance_matcher(clause, members, pool):
    expression = re.escape(clause)
    for placeholder, form in PLACEHOLDERS.items():   # re.escape turns `{number}` into `\{number\}`
        expression = expression.replace(placeholder, form)
    compiled = re.compile(expression)
    instances = sorted({match.group(0) for index in members for match in [compiled.search(pool.texts[index])]
                        if match})
    if not instances:
        return None, 'unmatchable: no card prints an instance of the clause'
    if len(instances) > MAX_INSTANCES:
        return None, f'unmatchable: {len(instances)} printed instances (at most {MAX_INSTANCES})'
    return {'text_patterns': instances}, None


def matchers_for(key, members, pool):
    kind, value = key
    if kind == 'layout':
        return [({'layouts': [value]}, None)]
    if kind == 'layout+keyword':
        return [({'keywords': [value], 'layouts': [value]}, None)]
    if kind == 'type':
        return [({'card_types': [value]}, None)]
    if kind == 'cost':
        return [({'cost_symbols': list(capability.COST_FRAGMENTS[value])}, None)]
    if kind == 'keyword':
        if any(value in printed(pool.cards[index]) for index in members):
            return [({'keywords': [value]}, None)]
        return [({'text_patterns': [value]}, None)]
    return text_matchers(value, members, pool)


def evaluate(key, members, name, pool, rules) -> Candidate:
    """The candidate for a cluster with the first of its matchers that is precise, else the last one tried."""
    for matcher, problem in matchers_for(key, members, pool):
        candidate = judge(key, members, name, pool, rules, matcher, problem)
        if candidate.precise:
            break
    return candidate


def judge(key, members, name, pool, rules, matcher, problem) -> Candidate:
    """The candidate for a cluster under one matcher. The family's own cards are those the matcher names that
    have a blocker it claims (`capability.blocker_families`): the cluster's, and cards failing on a variant of
    the clause the matcher also covers. Any other card it names is a stray."""
    cards = tuple(sorted(pool.cards[index]['oracle_id'] for index in members))
    sets = tuple(sorted({pool.sets[pool.cards[index]['oracle_id']] for index in members}))
    if matcher is None:
        return Candidate(key, name, describe(key, rules), None, cards, (), problem=problem, sets=sets)
    alone = capability.FamilyPolicy(proven_features.feature_index([{'name': name, **matcher}]), {})
    named = pool.named(matcher)
    hit = {index for index in named if index in members or any(
        name in capability.blocker_families(blocker, alone, pool.cards[index])
        for blocker in pool.cards[index]['blockers'])}
    stray = named - hit
    compiled = sum(1 for index in stray if not pool.blocked[index])
    if not hit:
        problem = 'unmatchable: the matcher names none of the cards with the gap'
    elif compiled:
        problem = f'imprecise: the matcher also names {compiled} compiling card{"s" if compiled > 1 else ""}'
    elif len(stray) > MAX_STRAY_SHARE * len(hit):
        problem = f'imprecise: the matcher also names {len(stray)} blocked cards without the gap'
    template, reason = classify(key, matcher, hit, pool)
    return Candidate(key, name, describe(key, rules), matcher, cards,
                     tuple(sorted(pool.cards[index]['oracle_id'] for index in hit)), len(stray), compiled,
                     problem, sets, template, reason)


def classify(key, matcher, hit, pool):
    """The template classification a candidate proposes, by the criteria the foundation review weighs a
    `none` against (`card_agent_foundation_opt_out`): a keyword that at least `MINIMUM` of its cards print as
    their whole text on a creature is `keyword`; a clause that is the whole text of at least `MINIMUM` of its
    cards, more than `SHARE` of them, is a new whole-text `shape`; anything else is `none`, with the reason."""
    kind, value = key
    if kind == 'keyword' and 'keywords' in matcher:
        covered = sum(1 for index in hit if pool.keyword_only(index))
        if covered >= opt_out.MINIMUM:
            return 'keyword', None
        return 'none', (f'{covered} of its {len(hit)} pending cards are creatures that print only keywords, fewer '
                        f'than {opt_out.MINIMUM}: no keyword class template would verify its cards')
    if kind == 'text':
        whole = sum(1 for index in hit if pool.whole_text(index) == value)
        if whole >= opt_out.MINIMUM and whole > opt_out.SHARE * len(hit):
            return 'shape', None
        return 'none', (f'a clause within larger abilities: {whole} of its {len(hit)} pending cards print it as '
                        'their whole text, too few for a whole-text shape')
    if kind == 'type':
        return 'none', f'{value.lower()} abilities differ card by card; no class template expresses a card type'
    if kind == 'cost':
        return 'none', f'{value} mana is paid as a spell is cast; no class template checks how a cost is paid'
    return 'none', f'the {value} layout frames other abilities; no class template expresses a card layout'


def rank(candidate):
    return (-len(candidate.cards), candidate.key)


def discover(pool, policy, *, rules=None, minimum=1, wanted=frozenset(), cards=frozenset(), limit=None):
    """Ranked candidates over the pool's blockers no family claims: most cards with the gap first.

    Only clusters with at least `minimum` cards are evaluated, and those named in `wanted` or holding one of
    `cards` (the operator's priority); `limit` bounds the evaluated clusters of a report. Deterministic for a
    pool and policy: ties break on the cluster itself, and no name depends on a count.
    """
    pool = pool if isinstance(pool, Pool) else Pool(pool)
    rules = rules if rules is not None else rules_index()
    found = clusters(pool, policy)
    built = built_keywords(policy)
    registered = {entry[0] for entry in policy.index}

    def listed(key, named):
        return named[key] in wanted or any(pool.cards[index]['oracle_id'] in cards for index in found[key])

    named = names(found, registered)
    chosen = [key for key in sorted(found, key=lambda key: (-len(found[key]), key))
              if len(found[key]) >= minimum or listed(key, named)]
    if limit is not None:
        chosen = chosen[:limit] + [key for key in chosen[limit:] if listed(key, named)]
    candidates = [evaluate(key, found[key], named[key], pool, rules) for key in chosen]
    # A keyword whose printed word also marks cards without the gap (every Aura prints enchant) is split
    # back into the clauses its cards failed on, which may each be precise.
    split = {candidate.key for candidate in candidates if candidate.key[0] == 'keyword' and not candidate.precise}
    extra = defaultdict(set)
    for key in sorted(split):
        for index in found[key]:
            card = pool.cards[index]
            for blocker in card['blockers']:
                if (blocker.get('gap_kind') == 'unsupported_syntax' and gap_key(blocker, card, built) == key
                        and not capability.blocker_families(blocker, policy, card)):
                    extra[('text', str(blocker['ability_clause']).strip().lower())].add(index)
    if extra:
        found.update({key: members | found.get(key, set()) for key, members in extra.items()})
        named = names(found, registered)
        known = {candidate.key for candidate in candidates}
        # A report evaluates only the clauses that could rank among the clusters it shows.
        floor = max(minimum, len(found[chosen[limit - 1]]) if limit and len(chosen) >= limit else 0)
        candidates += [evaluate(key, found[key], named[key], pool, rules) for key in sorted(extra)
                       if key not in known and (len(found[key]) >= floor or listed(key, named))]
    return subsumed(merged(candidates, found, pool, rules))


def merged(candidates, found, pool, rules):
    """One candidate per matcher: clauses whose literal run is the same (`equipped creature gets +` in
    `... +{number}/+{number}.` and `... and has trample.`) are one family, under the shortest clause."""
    groups = defaultdict(list)
    for candidate in candidates:
        groups[json.dumps(candidate.matcher, sort_keys=True) if candidate.precise else candidate.key].append(candidate)
    result = []
    for group in groups.values():
        if len(group) == 1:
            result.extend(group)
            continue
        first = min(group, key=lambda candidate: (len(candidate.key[1]), candidate.key))
        members = set().union(*(found[candidate.key] for candidate in group))
        result.append(judge(first.key, members, first.name, pool, rules, first.matcher, None))
    return sorted(result, key=rank)


def subsumed(candidates):
    """Refuse a clause family whose every card a larger precise family already names (`when this creature
    enters, scry {number}.` is scry's): its cards wait on that family, and its clause may compile with it."""
    kept, result = [], []
    for candidate in candidates:
        if candidate.precise and candidate.key[0] == 'text':
            owner = next((other for other in kept if set(candidate.matched) <= set(other.matched)), None)
            if owner is not None:
                candidate = replace(candidate, problem=f'subsumed: {owner.name} names all its cards')
        if candidate.precise:
            kept.append(candidate)
        result.append(candidate)
    return result


def planned(candidates, minimum, wanted=frozenset(), cards=frozenset()):
    """The precise candidates the planner registers at plan time: large enough, or listed by the operator."""
    return [candidate for candidate in candidates if candidate.precise and (
        len(candidate.matched) >= minimum or candidate.name in wanted or set(candidate.matched) & cards)]


def base_day(repo, base) -> str:
    """The base commit's day, the `discovered.at` of a plan-time entry: the same on every plan of that base."""
    return subprocess.run(['git', '-C', str(repo), 'show', '-s', '--format=%cs', base], capture_output=True,
                          text=True, check=True, timeout=30).stdout.strip()


def plan_policy(policy, pool, *, at, priority=None, rules=None):
    """The plan-time family policy: the accepted registry plus every discovered family (see module doc).

    `at` is the day the entries record, or a function returning it, called only when something is discovered.
    `priority` is the operator policy (`capability.priority_policy`): its `discovery_min_cards` replaces
    `DISCOVERY_MIN_CARDS`, and a feature or card it lists brings in its candidate at any size.
    """
    priority = priority or capability.Priority()
    minimum = priority.min_cards or DISCOVERY_MIN_CARDS
    candidates = discover(pool, policy, rules=rules, minimum=minimum, wanted=priority.features,
                          cards=priority.cards)
    chosen = planned(candidates, minimum, priority.features, priority.cards)
    if not chosen:
        return policy
    at = at() if callable(at) else at
    return policy.with_registrations([candidate.entry(at) for candidate in chosen])


def exemplars(pool, policy, candidates, planned_too=()):
    """{candidate name: (exemplar names, clean card count)} as `foundations` would choose them, with every
    precise candidate among `candidates` and the plan-time families `planned_too` registered for planning."""
    chosen = [candidate for candidate in candidates if candidate.precise]
    if not chosen:
        return {}
    planning = policy.with_registrations([candidate.entry('1970-01-01') for candidate in [*planned_too, *chosen]])
    cards = list(pool)
    result = {}
    for families, indices in capability.foundation_plans(cards, planning):
        for name in families:
            result.setdefault(name, ([cards[index][1]['name'] for index in indices], 0))
    wanted = {candidate.name for candidate in chosen}
    clean = Counter()
    for _, card in cards:
        missing = capability.card_pioneers(card, planning)
        if len(missing) == 1 and (name := next(iter(missing))) in wanted and all(
                name in capability.blocker_families(blocker, planning, card) for blocker in card['blockers']):
            clean[name] += 1
    return {name: (result.get(name, ([], 0))[0], clean[name]) for name in wanted}


def row(candidate, extra=None) -> dict:
    kind = '+'.join(sorted(candidate.matcher)) if candidate.matcher else None
    value = {'name': candidate.name, 'cluster': list(candidate.key), 'description': candidate.description,
             'matcher': candidate.matcher, 'matcher_kind': kind, 'cards': len(candidate.cards),
             'matched': len(candidate.matched), 'stray': candidate.stray, 'stray_compiled': candidate.stray_compiled,
             'sets': len(candidate.sets), 'problem': candidate.problem}
    if extra is not None:
        value['exemplars'], value['clean'] = extra.get(candidate.name, ([], None))
    return value


def load(root: Path):
    """The planner's pool and accepted registry at this checkout's HEAD, as the dashboard reads them."""
    from card_agent_optimistic_intake import packets
    head = subprocess.run(['git', '-C', str(root), 'rev-parse', 'HEAD'], capture_output=True, text=True,
                          check=True, timeout=10).stdout.strip()
    sets = sorted(path.name for path in (root / 'fixtures/card-support').iterdir()
                  if (path / 'collection.json').is_file()
                  and (root / 'fixtures/cards/sets' / path.name / 'audit.json').is_file()
                  and (root / 'fixtures/cards/sets' / path.name / 'candidates.jsonl').is_file())
    _, frames, _, encoded = packets.sources.catalog_sources(
        root, head, root / 'research/snapshots/default-cards.jsonl.gz', sets, excluded_oracles=[],
        feature_policy=True)
    policy = capability.FamilyPolicy.from_entries(proven_features.decode(json.loads(encoded)))
    return capability.canonical_pool(frames), policy


def insert_entries(path: Path, entries) -> None:
    """Append entries to the registry's feature list in the file's own layout, leaving every other byte."""
    text = path.read_text(encoding='utf-8')
    tail = re.search(r'\n  \]\n\}\n?$', text)
    if tail is None:
        raise ValueError(f'{path} does not end with its feature list')
    blocks = ['\n'.join('    ' + line for line in json.dumps(entry, indent=2, ensure_ascii=False).splitlines())
              for entry in entries]
    updated = text[:tail.start()] + ''.join(',\n' + block for block in blocks) + text[tail.start():]
    proven_features.decode(json.loads(updated))
    path.write_text(updated, encoding='utf-8')


def propose(candidates, path: Path, at: str, minimum: int) -> list[dict]:
    """Register the precise candidates naming at least `minimum` cards, unproven, in the registry at `path`."""
    entries = [candidate.entry(at) for candidate in candidates if candidate.precise
               and len(candidate.matched) >= minimum]
    if entries:
        insert_entries(path, entries)
    return entries


def main(arguments=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('command', choices=('report', 'propose'))
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--top', type=int, default=50)
    parser.add_argument('--json', type=Path, help='also write the ranked candidates as JSON here')
    parser.add_argument('--min-cards', type=int, default=DISCOVERY_MIN_CARDS)
    parser.add_argument('--policy', type=Path, help='the registry propose writes (default: the checkout\'s)')
    value = parser.parse_args(arguments)
    pool, policy = load(value.root.resolve())
    if value.command == 'propose':
        candidates = discover(pool, policy, minimum=value.min_cards)
        entries = propose(candidates, value.policy or value.root / proven_features.POLICY.relative_to(ROOT),
                          datetime.date.today().isoformat(), value.min_cards)
        for entry in entries:
            print(f"registered {entry['name']} ({entry['discovered']['cards']} cards)")
        print(f'{len(entries)} entries added, unproven; each needs its foundation packet.')
        return 0
    pairs, pool = list(pool), Pool(pool)
    candidates = discover(pool, policy, limit=value.top)[:value.top]
    # Clean cards and exemplars as the planner sees them: every plan-time family registered beside these.
    extra = exemplars(pairs, policy, candidates,
                      planned(discover(pool, policy, minimum=value.min_cards), value.min_cards))
    rows = [row(candidate, extra) for candidate in candidates]
    if value.json:
        value.json.write_text(json.dumps(rows, indent=2) + '\n', encoding='utf-8')
    print(f"{'#':>3} {'name':<40} {'matcher':<16} {'cards':>5} {'named':>5} {'clean':>5}  exemplars / problem")
    for number, item in enumerate(rows, start=1):
        detail = item['problem'] or ', '.join(item['exemplars'][:3])
        print(f"{number:>3} {item['name'][:40]:<40} {item['matcher_kind'] or '-':<16} {item['cards']:>5} "
              f"{item['matched']:>5} {item['clean'] if item['clean'] is not None else '-':>5}  {detail}")
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
