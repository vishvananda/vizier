"""Offline exact graph correspondence; not a live compatibility receipt.

Registry entries seed typed IDs; paired owning records constrain every other
ID. All non-ID syntax remains exact. Missing/ambiguous domains fail closed.
Private derived indexes and complete ruleset proof remain separate obligations.
"""
from collections import deque
import card_agent_debug_graph as debug

TABLES = ('cards', 'faces', 'abilities', 'tokens', 'costs', 'programs', 'components', 'printings')
REGISTRIES = ('supertypes', 'card_types', 'subtypes', 'keywords', 'mechanics', 'card_names')


def members(node, name, fields=None):
    """Fields of a struct record named `name`, or any of a tuple of names (a struct and its alias)."""
    names = (name,) if isinstance(name, str) else tuple(name)
    name = '/'.join(names)
    if node.kind != 'struct' or node.name not in names:
        raise ValueError('unexpected typed record: ' + name)
    result = dict(node.items)
    if fields is not None and set(result) != set(fields):
        raise ValueError('unknown typed record fields: ' + name)
    return result


def dense(node):
    if node.kind != 'tuple' or node.name != 'DenseId' or len(node.items) != 1:
        raise ValueError('expected dense ID')
    item = node.items[0]
    if item.kind != 'int' or not 0 <= int(item.name) < 2**32:
        raise ValueError('invalid dense ID')
    return int(item.name)


def pair_graphs(base, source):
    """Derive injective old→new constraints from exact linked records.

    This returns evidence only. Callers cannot turn it into authority by copying
    its maps. Unreferenced records require a unique exact body; ambiguous records remain
    explicitly missing rather than gaining correspondence from numeric offsets.
    """
    for key in ('case', 'card', 'cluster'):
        if base[key] != source[key]:
            raise ValueError('different graph case')
    graphs = []
    for case in (base, source):
        graphs.append({name: [debug.parse(value['complete_debug'] if isinstance(value, dict) else value)
                              for value in case[name]] for name in TABLES})
    # The programs record is the generic rules IR struct behind Magic's `Program` alias; Debug names the struct.
    owners = dict(cards='CardDefinition', faces='FaceDefinition', abilities='AbilityDefinition',
                  tokens='TokenDefinition', costs='ManaCostExpr', programs=('Program', 'ProgramIr'),
                  components='ComponentDefinition', printings='PrintingDefinition')
    for tables in graphs:
        for domain, nodes in tables.items():
            for index, node in enumerate(nodes):
                fields = members(node, owners[domain])
                if domain not in ('costs', 'programs') and dense(fields['id']) != index:
                    raise ValueError('record self ID differs from table position')
    maps, inverse, queue = {}, {}, deque()

    def constrain(domain, old, new):
        mapping, reverse = maps.setdefault(domain, {}), inverse.setdefault(domain, {})
        if old in mapping:
            if mapping[old] != new:
                raise ValueError('inconsistent typed link: ' + domain)
            return
        if new in reverse:
            raise ValueError('noninjective typed link: ' + domain)
        if domain in TABLES:
            if not 0 <= old < len(graphs[0][domain]) or not 0 <= new < len(graphs[1][domain]):
                raise ValueError('out of range typed link: ' + domain)
            queue.append((domain, old, new))
        elif domain not in REGISTRIES:
            raise ValueError('unknown graph domain')
        mapping[old], reverse[new] = new, old

    registries = [members(debug.parse(case['registries']), 'SemanticRegistries', REGISTRIES)
                  for case in (base, source)]
    for domain in REGISTRIES:
        records = []
        for registry in registries:
            fields = members(registry[domain], 'SemanticRegistry', ('entries', 'by_external_id', 'marker'))
            if fields['entries'].kind != 'list' or fields['by_external_id'].kind not in ('map', 'brace'):
                raise ValueError('invalid registry containers')
            entries = {}
            for index, node in enumerate(fields['entries'].items):
                record = members(node, 'RegistryEntry', ('external_id', 'schema_version'))
                external = record['external_id']
                if external.kind != 'string' or external.name in entries:
                    raise ValueError('duplicate or invalid registry identity')
                entries[external.name] = (index, node)
            declared = {}
            for key, value in fields['by_external_id'].items:
                if key.kind != 'string':
                    raise ValueError('invalid registry key')
                declared[key.name] = dense(value)
            if declared != {key: index for key, (index, _) in entries.items()}:
                raise ValueError('registry lookup differs from entries')
            records.append((entries, fields['marker']))
        if records[0][1] != records[1][1]:
            raise ValueError('registry marker changed')
        for key, (old, node) in records[0][0].items():
            if key not in records[1][0] or records[1][0][key][1] != node:
                raise ValueError('old registry descriptor changed')
            constrain(domain, old, records[1][0][key][0])

    new_cards = {}
    for i, node in enumerate(graphs[1]['cards']):
        oracle = members(node, 'CardDefinition')['oracle_id']
        if oracle in new_cards:
            raise ValueError('duplicate source Oracle identity')
        new_cards[oracle] = i
    old_oracles = set()
    for i, node in enumerate(graphs[0]['cards']):
        oracle = members(node, 'CardDefinition')['oracle_id']
        if oracle in old_oracles or oracle not in new_cards:
            raise ValueError('missing or duplicate old Oracle identity')
        old_oracles.add(oracle)
        constrain('cards', i, new_cards[oracle])

    def compare(a, b, owner=(), variants=()):
        if a.kind == 'tuple' and a.name == 'DenseId':
            domain = debug.DOMAIN_CONTEXTS.get((owner, variants))
            if domain is None:
                raise ValueError('unclassified typed link: ' + repr((owner, variants)))
            # Registry mappings were seeded from exact descriptors. A new edge
            # cannot introduce an unproved registry identity.
            if domain in REGISTRIES and maps.get(domain, {}).get(dense(a)) != dense(b):
                raise ValueError('registry edge differs from descriptor map')
            constrain(domain, dense(a), dense(b))
            return
        if (a.kind, a.name, len(a.items)) != (b.kind, b.name, len(b.items)):
            raise ValueError('non-ID graph value changed: ' + repr(owner))
        if a.kind == 'struct':
            for (key, left), (other, right) in zip(a.items, b.items, strict=True):
                if key != other:
                    raise ValueError('graph field changed')
                compare(left, right, (a.name, key), ())
        elif a.kind == 'map':
            for (key, value), (other, after) in zip(a.items, b.items, strict=True):
                compare(key, other, owner, variants + ('map-key',))
                compare(value, after, owner, variants + ('map-value',))
        else:
            for left, right in zip(a.items, b.items, strict=True):
                compare(left, right, owner, variants + ((a.name,) if a.name else ()))

    def drain():
        while queue:
            domain, old, new = queue.popleft()
            compare(graphs[0][domain][old], graphs[1][domain][new])

    drain()
    # Linked abilities need not occur in the face's printed ability list. Their
    # candidate identity uses typed owner, ordinal, kind and exact mechanic.
    # Ambiguity rejects; every field and linked body must still compare.
    def ability_key(node, translate):
        record = members(node, 'AbilityDefinition')
        owner = record['owner']
        if owner.kind != 'tuple' or owner.name not in ('Face', 'Token') or len(owner.items) != 1:
            raise ValueError('unsupported ability owner')
        domain = 'faces' if owner.name == 'Face' else 'tokens'
        index = dense(owner.items[0])
        if translate:
            if index not in maps.get(domain, {}):
                raise ValueError('unmapped ability owner')
            index = maps[domain][index]
        mechanic = record.get('mechanic')
        if mechanic is not None:
            mechanic = dense(mechanic)
            if translate:
                mechanic = maps['mechanics'][mechanic]
        return owner.name, index, record['ordinal'], record.get('kind'), mechanic

    source_abilities = {}
    for index, node in enumerate(graphs[1]['abilities']):
        if index not in inverse.get('abilities', {}):
            source_abilities.setdefault(ability_key(node, False), []).append(index)
    for index, node in enumerate(graphs[0]['abilities']):
        if index in maps.get('abilities', {}):
            continue
        matches = source_abilities.get(ability_key(node, True), [])
        if len(matches) != 1:
            raise ValueError('ambiguous or missing unprinted ability identity')
        constrain('abilities', index, matches[0])
    drain()
    # Only unique byte-exact unreferenced nodes can gain a correspondence.
    # Ambiguous duplicates and nodes requiring an unproved link remain missing.
    for domain in ('costs', 'programs'):
        for index, node in enumerate(graphs[0][domain]):
            if index in maps.get(domain, {}):
                continue
            matches = [j for j, other in enumerate(graphs[1][domain])
                       if j not in inverse.get(domain, {}) and node == other]
            if len(matches) == 1:
                constrain(domain, index, matches[0])
    drain()
    missing = {domain: sorted(set(range(len(graphs[0][domain]))) - maps.get(domain, {}).keys()) for domain in TABLES}
    missing = {domain: values for domain, values in missing.items() if values}
    return {'kind': 'offline-linked-graph-correspondence', 'payload_remapping_authorized': False,
            'maps': maps, 'unreferenced_old_records': missing,
            'all_old_records_compared': not missing,
            'remaining_obligations': ['private derived indexes', 'ruleset equivalence',
                                      'exact payload/hash binding', 'checked compatibility authority']}
