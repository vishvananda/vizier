"""What a foundation packet's registration would release, for the pipeline view.

The planner ranks foundations by the pending cards their unbuilt families hold
back (`card_agent_optimistic_capability.unlock_weights`) but shows the count
nowhere. The dashboard reads the same pending set from this checkout's fixtures
once per commit and hour, and says per foundation packet how many cards its
families release outright, how many of those the class templates would take
without a model, and how many still wait on another family. A family the
registry holds is planned nowhere, so the view also lists each held family
with its reason and the cards that wait on it (`held_families`).
"""

from __future__ import annotations

import json
from pathlib import Path
import subprocess
import threading
import time

import card_agent_proven_features as proven_features
from card_class_cases import printed_keywords

TTL_SECONDS = 3600
_CACHE: dict = {}
_BUILDING: set = set()
_LOCK = threading.Lock()


def pending_cards(root: Path) -> list[dict]:
    """Every pending card once, with the unbuilt families it waits on, the held ones among them with their
    reasons (`held`), and its keyword-only shape.

    The cards, their sources and their families are the planner's own: the accepted catalog reader
    (`catalog_sources`, which gives unsupported cards their Oracle source too), `canonical_pool` (each
    Oracle identity once, verified cards out) and `card_pioneers` (the rules a card names or its compiler
    blockers are about, minus the registered ones). So the counts are the ones the planner ranks
    foundations by.
    """
    import card_agent_optimistic_capability as capability
    from card_agent_optimistic_intake import packets
    head = subprocess.run(['git', '-C', str(root), 'rev-parse', 'HEAD'], capture_output=True, text=True,
                          check=True, timeout=10).stdout.strip()
    # The sets with an imported catalog: 2ED is fully compiled and has none, as the campaign leaves it out.
    sets = sorted(path.name for path in (root / 'fixtures/card-support').iterdir()
                  if (path / 'collection.json').is_file()
                  and (root / 'fixtures/cards/sets' / path.name / 'audit.json').is_file()
                  and (root / 'fixtures/cards/sets' / path.name / 'candidates.jsonl').is_file())
    _, frames, _, encoded = packets.sources.catalog_sources(
        root, head, root / 'research/snapshots/default-cards.jsonl.gz', sets, excluded_oracles=[],
        feature_policy=True)
    policy = capability.FamilyPolicy.from_entries(proven_features.decode(json.loads(encoded)))
    pool = capability.canonical_pool(frames)
    # The planner's plan-time families: a discovered family's foundation packet unlocks its cards too.
    from card_agent_gap_discovery import plan_policy
    policy = plan_policy(policy, pool, at='-', priority=capability.priority_policy())
    found = []
    for _, card in pool:
        missing = capability.card_pioneers(card, policy)
        if not missing:
            continue
        source = card['source']
        keywords = printed_keywords(source) if 'Creature' in (source.get('type_line') or '') else None
        found.append({'oracle_id': card['oracle_id'], 'name': card['name'], 'missing': frozenset(missing),
                      'held': capability.card_holds(card, policy), 'keywords': tuple(keywords) if keywords else None})
    return found


def templated_keywords(root: Path) -> frozenset:
    return frozenset(proven_features.substitutable(root / 'policy/proven-features.json'))


def table(root: Path) -> dict | None:
    """The pending cards and templated keywords at this checkout, cached by commit for an hour.

    Building it reads every set's candidates, audit and support shards (about 40 s on the Mac), so it runs
    on a thread of its own: until the first build lands, and while a stale one is being replaced, the
    snapshot builder gets the last table or None rather than waiting.
    """
    root = Path(root).resolve()
    try:
        head = subprocess.run(['git', '-C', str(root), 'rev-parse', 'HEAD'], capture_output=True, text=True,
                              check=True, timeout=10).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        head = None
    with _LOCK:
        entry = _CACHE.get(root)
        fresh = entry and entry['head'] == head and time.monotonic() - entry['at'] < TTL_SECONDS
        if not fresh and root not in _BUILDING:
            _BUILDING.add(root)
            threading.Thread(target=_build, args=(root, head), name='dashboard-unlocks', daemon=True).start()
        return entry


def _build(root: Path, head) -> None:
    try:
        entry = {'head': head, 'at': time.monotonic(), 'cards': pending_cards(root),
                 'templated': templated_keywords(root)}
    except Exception as error:  # a broken fixture must not take the page down; the next hour tries again
        entry = {'head': head, 'at': time.monotonic(), 'cards': [], 'templated': frozenset(),
                 'error': str(error)[:200]}
    with _LOCK:
        _CACHE[root] = entry
        _BUILDING.discard(root)


def build_now(root: Path) -> dict:
    """Build synchronously (tests and the command line)."""
    root = Path(root).resolve()
    _build(root, None)
    return _CACHE[root]


def packet_unlocks(families, templates, cards, templated) -> dict | None:
    """What registering `families` (with class templates for `templates`) releases.

    `cards` and `templated` come from `table`. A card is released for planning when the packet's families
    cover every unbuilt family it waits on; it goes to a template packet when it is a keyword-only creature
    whose every keyword has a template once this packet's land, and to an editor packet otherwise (it may
    still carry compiler gaps no family names; the editor builds those). A card that names one of these
    families but also waits on another is counted against that other family.
    """
    families = frozenset(families)
    if not families:
        return None
    covered = templated | {name.replace('-', ' ') for name in templates}
    released, template, waiting, names = 0, 0, {}, []
    for card in cards:
        if not card['missing'] & families:
            continue
        others = card['missing'] - families
        if others:
            for other in others:
                waiting[other] = waiting.get(other, 0) + 1
            continue
        released += 1
        if len(names) < 4:
            names.append(card['name'])
        if card['keywords'] and all(keyword in covered for keyword in card['keywords']):
            template += 1
    holds = {name: reason for card in cards for name, reason in (card.get('held') or {}).items()
             if name in families or name in waiting}
    return {'families': sorted(families), 'cards': released, 'template': template, 'model': released - template,
            'waiting_on': dict(sorted(waiting.items(), key=lambda item: (-item[1], item[0]))), 'sample': names,
            'held': dict(sorted(holds.items()))}


def held_families(cards) -> list[dict]:
    """Each held family with its reason and the pending cards that wait on it, most cards first.

    The planner gives these cards no packet (`card_agent_optimistic_capability.card_holds`), so without this
    list nothing on the page would say why they wait.
    """
    found: dict = {}
    for card in cards:
        for name, reason in (card.get('held') or {}).items():
            value = found.setdefault(name, {'family': name, 'reason': reason, 'cards': 0, 'sample': []})
            value['cards'] += 1
            if len(value['sample']) < 4:
                value['sample'].append(card['name'])
    return sorted(found.values(), key=lambda value: (-value['cards'], value['family']))


def with_unlocks(staging: dict | None, root: Path | None = None) -> dict | None:
    """Staging data with `unlocks` on every unreleased packet that registers a family, and `held_families`."""
    if not staging or not isinstance(staging.get('packets'), list):
        return staging
    # A pipeline that has never planned a foundation needs no table, and building one reads the whole corpus.
    if not any(packet.get('families') for packet in staging['packets']):
        return staging
    root = root or Path(__file__).resolve().parents[1]
    loaded = table(root) or {}
    if loaded.get('cards') is None:
        return staging   # until the table is built, the page shows no counts rather than waiting on the build
    packets = []
    for packet in staging['packets']:
        families = packet.get('families') or []
        if families and packet.get('status') != 'released':
            value = packet_unlocks(families, packet.get('templates') or [], loaded['cards'], loaded['templated'])
            packet = {**packet, 'unlocks': value}
        packets.append(packet)
    return {**staging, 'packets': packets, 'held_families': held_families(loaded['cards'])}
