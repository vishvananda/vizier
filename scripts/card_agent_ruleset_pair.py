"""Offline full ruleset comparison for an additive catalog vocabulary change.

This checks retained structures, not live compatibility authority. Production
hash provenance and complete catalog/private-index evidence remain required.
"""
import card_agent_debug_graph as debug
from card_agent_graph_pair import members, REGISTRIES

NAMESPACES = dict(zip(('Supertype', 'CardType', 'Subtype', 'KeywordAbility', 'Mechanic', 'CardName'),
                      REGISTRIES, strict=True))
RULESET_FIELDS = ('version', 'semantics', 'native_registry', 'capabilities', 'hash')
DESCRIPTOR_FIELDS = ('namespace', 'external_id', 'schema_version', 'content_hash', 'required_capabilities')


def hash_hex(node):
    if node.kind != 'tuple' or node.name != 'Hash256' or len(node.items) != 1:
        raise ValueError('invalid ruleset hash wrapper')
    values = node.items[0]
    if values.kind != 'list' or len(values.items) != 32:
        raise ValueError('invalid ruleset hash length')
    output = []
    for value in values.items:
        if value.kind != 'int' or not 0 <= int(value.name) <= 255:
            raise ValueError('invalid ruleset hash byte')
        output.append(int(value.name))
    return bytes(output).hex()


def registry_keys(case):
    root = members(debug.parse(case['registries']), 'SemanticRegistries', REGISTRIES)
    result = set()
    for namespace, domain in NAMESPACES.items():
        registry = members(root[domain], 'SemanticRegistry', ('entries', 'by_external_id', 'marker'))
        if registry['entries'].kind != 'list':
            raise ValueError('invalid registry entries')
        for node in registry['entries'].items:
            entry = members(node, 'RegistryEntry', ('external_id', 'schema_version'))
            if entry['external_id'].kind != 'string':
                raise ValueError('invalid registry identity')
            key = namespace, entry['external_id'].name
            if key in result:
                raise ValueError('duplicate registry identity')
            result.add(key)
    return result


def pair_rulesets(base, source):
    for key in ('case', 'card', 'cluster'):
        if base[key] != source[key]:
            raise ValueError('different ruleset case')
    roots = [members(debug.parse(case['ruleset']), 'Ruleset', RULESET_FIELDS) for case in (base, source)]
    for root, case in zip(roots, (base, source), strict=True):
        if hash_hex(root['hash']) != case['ruleset_hash']:
            raise ValueError('ruleset hash differs from original export')
    for field in ('version', 'native_registry', 'capabilities'):
        if roots[0][field] != roots[1][field]:
            raise ValueError('non-vocabulary ruleset field changed: ' + field)
    descriptors, orders = [], []
    for root in roots:
        if root['semantics'].kind != 'list':
            raise ValueError('invalid semantic descriptor list')
        entries, order = {}, []
        for node in root['semantics'].items:
            record = members(node, 'SemanticDescriptor', DESCRIPTOR_FIELDS)
            namespace, external = record['namespace'], record['external_id']
            if namespace.kind != 'atom' or namespace.name not in NAMESPACES or external.kind != 'string':
                raise ValueError('unknown semantic identity type')
            key = namespace.name, external.name
            if key in entries:
                raise ValueError('duplicate semantic descriptor')
            entries[key] = node
            order.append(key)
        descriptors.append(entries); orders.append(order)
    before, after = descriptors
    if any(key not in after or node != after[key] for key, node in before.items()):
        raise ValueError('old semantic descriptor changed or removed')
    if [key for key in orders[1] if key in before] != orders[0]:
        raise ValueError('old semantic descriptor order changed')
    old_keys, new_keys = registry_keys(base), registry_keys(source)
    if old_keys - new_keys:
        raise ValueError('old registry identity removed')
    added = set(after) - set(before)
    if added != new_keys - old_keys:
        raise ValueError('semantic additions differ from exact catalog registry additions')
    return {'kind': 'offline-additive-full-ruleset-evidence', 'payload_remapping_authorized': False,
            'old_descriptors_compared': len(before), 'added_descriptors': sorted(added),
            'base_ruleset_hash': base['ruleset_hash'], 'source_ruleset_hash': source['ruleset_hash'],
            'native_registry_unchanged': True, 'capabilities_unchanged': True}
