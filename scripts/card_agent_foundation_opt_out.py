"""Weigh a foundation's "no class template" declaration against the cards the family holds.

A family foundation classifies each family it builds, adds or reclassifies (`card_agent_foundation_template`).
`"template": "none"` is the cheap answer: no template, no mutant, no compatibility claims. It is also the
wrong one for a family whose waiting cards are mostly creatures that print nothing but keywords, or cards
whose whole text is a shape the class generator defines, because those cards would then go through model
packets one by one instead of being verified by generated cases. So the native foundation review measures
each family the packet declares `none`: of the pending cards the family holds, how many a template could
cover. Above `SHARE` of them, and at least `MINIMUM` cards, the review fails and names the count; the
packet adds the template or states a stronger reason, which a model reviewer can weigh (`guidance`).

The pending pool is the capability planner's, read lean from the assignment base: every Oracle card an
imported set's audit lists as parsed or unsupported and no support record verifies, with its Oracle source
from the pinned `oracle-cards` snapshot of trusted tooling. The families a card holds are the planner's own
(`card_agent_optimistic_capability.card_families`) under the candidate's registry, so a family the packet
adds or splits counts the cards its new patterns name. Reading the pool takes seconds, so it runs once, when
the native review starts, and at a model review's start for its guidance; it is not repeated at handoff.
"""

import gzip
import hashlib
import io
import json
import re
import subprocess

import card_agent_foundation_family as foundation_family
from card_agent_paths import ROOT

# A family declared `none` fails review when more than this share of its pending cards is coverable...
SHARE = 0.5
# ...and at least this many are: a handful of cards does not repay a template.
MINIMUM = 10
SNAPSHOT = 'research/snapshots/oracle-cards.jsonl.gz'
MANIFEST = 'research/snapshot-manifest.json'
SAMPLE = 5
# What families and coverage read of a card; the driver keeps one pool, so it keeps no more than this.
FIELDS = ('oracle_id', 'name', 'layout', 'card_faces', 'type_line', 'mana_cost', 'oracle_text', 'keywords',
          'power', 'toughness')
_POOLS = {}


def _git(repo, *arguments, check=True):
    return subprocess.run(('git', *arguments), cwd=repo, check=check, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE)


def _blobs(repo, commit, paths):
    """The contents of `paths` at `commit`, in one `git cat-file --batch`."""
    request = ''.join(f'{commit}:{path}\n' for path in paths).encode()
    data = subprocess.run(('git', 'cat-file', '--batch'), cwd=repo, input=request, check=True,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout
    found, index = [], 0
    while index < len(data):
        end = data.index(b'\n', index)
        header = data[index:end].split()
        if len(header) != 3:
            raise ValueError('cannot read ' + data[index:end].decode(errors='replace') + ' at the base')
        size = int(header[2])
        found.append(data[end + 1:end + 1 + size])
        index = end + 2 + size
    return found


def pending_identities(repo, base):
    """Oracle IDs some imported set audits as parsed or unsupported and no support record verifies."""
    listed = _git(repo, 'ls-tree', '-r', '--name-only', base, '--', 'fixtures/cards/sets').stdout.decode()
    audits = [path for path in listed.splitlines() if path.endswith('/audit.json')]
    pending = set()
    for data in _blobs(repo, base, audits):
        pending.update(row['oracle_id'] for row in json.loads(data)['cards']
                       if row.get('status') in ('parsed', 'unsupported'))
    grep = _git(repo, 'grep', '-l', '-I', '-E', '"verification_status": *"verified"', base, '--',
                'fixtures/card-support', check=False)
    if grep.returncode not in (0, 1):
        raise ValueError('cannot read the base support records')
    verified = {line.rsplit('/', 1)[-1].removesuffix('.json') for line in grep.stdout.decode().splitlines()}
    return pending - verified


def snapshot_sources(repo, base, identities, snapshot=None):
    """{Oracle ID: its Oracle card} from trusted tooling's snapshot, which must be the base's pinned one."""
    snapshot = snapshot or ROOT / SNAPSHOT
    pins = json.loads(_blobs(repo, base, [MANIFEST])[0])['entries']
    try:
        data = snapshot.read_bytes()
    except OSError as error:
        raise ValueError(f'the template opt-out check needs {SNAPSHOT} in trusted tooling') from error
    if hashlib.sha256(data).hexdigest() != pins['oracle_cards']['sha256']:
        raise ValueError(f"{SNAPSHOT} differs from the base's pinned Oracle snapshot")
    found = {}
    with io.TextIOWrapper(gzip.GzipFile(fileobj=io.BytesIO(data)), encoding='utf-8') as stream:
        for line in stream:
            start = line.find('"oracle_id":"')
            if start >= 0 and line[start + 13:start + 49] not in identities:
                continue   # a card nobody waits on; reading its identity is enough
            if line.lstrip().startswith('{'):
                card = json.loads(line)
                if card.get('oracle_id') in identities:
                    found[card['oracle_id']] = {key: card.get(key) for key in FIELDS}
    return found


def pending_pool(repo, base, snapshot=None):
    """The planner's pending cards at `base`, each once, with its Oracle source (cached per base)."""
    key = (str(repo), base, str(snapshot))
    if key not in _POOLS:
        _POOLS.clear()
        identities = pending_identities(repo, base)
        _POOLS[key] = list(snapshot_sources(repo, base, identities, snapshot).values())
    return _POOLS[key]


def coverable(card):
    """'keyword' when the card is a creature whose whole text is keywords, the shape's name when its whole
    text is a shape the class generator defines, 'composed' when it is a creature whose paragraphs are keywords
    and such shapes (`card_class_cases.composed_class`), else None: what a class template could cover."""
    import card_class_cases as classes

    if card.get('layout') != 'normal' or card.get('card_faces'):
        return None
    if ('Creature' in (card.get('type_line') or '')
            and all(re.fullmatch(r'-?\d+', str(card.get(key) or '')) for key in ('power', 'toughness'))
            and classes.printed_keywords(card)):
        return 'keyword'
    found = classes.shapes.match(card)
    source = {str(word).lower() for word in card.get('keywords') or ()}
    if found is not None and source <= found.shape.source_keywords:
        return found.shape.name
    if classes.shapes.kind_of(card) == 'creature':
        read = classes.read_units(card, lambda word: word in source)
        if read is not None:
            words, units = [word for word, _ in read[0]], read[1]
            if units and len(words) + len(units) >= 2 and classes.source_agrees(card, words, units):
                return 'composed'
    return None


def declared(entries, base_entries, job):
    """The families in the packet's scope that its registry declares `"template": "none"`."""
    import card_agent_foundation_template as foundation_template

    if not foundation_family.applies(job):
        return []
    registered = {entry['name']: entry for entry in entries}
    return [name for name in foundation_template.scope(entries, base_entries, job)
            if registered.get(name, {}).get('template') == 'none']


def measure(pool, entries, names):
    """{family: its pending cards, how many a template could cover, by kind, and a sample} for `names`.

    A card counts as coverable for a family only when the family holds it by its text: the legend rule holds
    a legendary keyword-only creature by its type line, and the keywords' own templates cover that card.
    """
    import card_agent_optimistic_capability as capability

    policy = capability.FamilyPolicy.from_entries(entries)
    wanted = set(names)
    found = {name: {'cards': 0, 'coverable': 0, 'kinds': {}, 'sample': []} for name in names}
    for card in pool:
        held = wanted & set(capability.card_families({'source': card}, policy))
        if not held:
            continue
        kind = coverable(card)
        by_text = (wanted & set(capability.card_families({'source': {**card, 'type_line': ''}}, policy))
                   if kind is not None else set())
        for name in held:
            value = found[name]
            value['cards'] += 1
            if name in by_text:
                value['coverable'] += 1
                value['kinds'][kind] = value['kinds'].get(kind, 0) + 1
                if len(value['sample']) < SAMPLE:
                    value['sample'].append(card['name'])
    for value in found.values():
        value['kinds'] = dict(sorted(value['kinds'].items()))
        value['sample'].sort()
    return found


def over(value):
    return value['coverable'] >= MINIMUM and value['coverable'] > SHARE * value['cards']


def report(repo, commit, job, snapshot=None):
    """{family: measure} for every family the candidate at `commit` declares `none` ({} when it declares none)."""
    import card_agent_foundation_template as foundation_template

    if not foundation_family.applies(job):
        return {}
    entries = foundation_family.committed_entries(repo, commit, job['base_ref'])
    names = declared(entries, foundation_template._base_entries(repo, job), job)
    if not names:
        return {}
    return measure(pending_pool(repo, job['base_ref'], snapshot), entries, names)


def describe(name, value):
    if not value['coverable']:
        return f"{name} holds {value['cards']} pending cards, none of which a class template could cover"
    labels = {'keyword': 'keyword-only', 'composed': 'composed of keywords and shapes'}
    kinds = ', '.join(f"{count} {labels.get(kind, kind + ' shape')}" for kind, count in value['kinds'].items())
    return (f"{name} holds {value['cards']} pending cards, {value['coverable']} of which a class template "
            f"could cover ({kinds}; for example {', '.join(value['sample'])})")


def check(measured):
    """Refuse a `none` declaration whose family's pending cards are mostly ones a template could cover."""
    failing = {name: value for name, value in measured.items() if over(value)}
    if failing:
        raise ValueError(
            f'{foundation_family.REGISTRY} declares "template": "none" for a family most of whose pending cards '
            'a class template could cover: ' + '; '.join(describe(name, value) for name, value in failing.items())
            + f'. Above {SHARE:.0%} of the cards and at least {MINIMUM} of them, add the class template (declare '
            '"keyword" or "shape") or give a template_reason strong enough for a reviewer to accept')
    return measured


def guidance(measured):
    """What a model reviewer of the packet should weigh, as text ('' when the packet declares no `none`)."""
    if not measured:
        return ''
    lines = ['Template opt-out check. The packet declares "template": "none" in '
             f'{foundation_family.REGISTRY} for these families; the native review fails a declaration when more '
             f'than {SHARE:.0%} of the family\'s pending cards, and at least {MINIMUM}, are ones a class template '
             'could cover:']
    for name, value in measured.items():
        lines.append(f"- {describe(name, value)}{': over the threshold' if over(value) else '.'}")
    if any(over(value) for value in measured.values()):
        lines.append('Accept an over-threshold declaration only when its template_reason shows why a template '
                     'cannot express those cards; otherwise add the template or return the packet for one.')
    return '\n'.join(lines) + '\n'
