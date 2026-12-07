"""Offline typed wire comparison under an explicitly unverified ID proposal.

Passing this comparison is not catalog equivalence or publication authority.
The caller must separately prove the complete catalog graph, original hashes,
headers, exporter provenance and compatibility authority. No live adapter uses it.
"""
import card_agent_vocabulary_trace as trace

CARD_ID = 'vizier.mtg.v2.CardDefinitionId'
ID_TYPES = frozenset('vizier.mtg.v2.' + name for name in (
    'CardDefinitionId', 'FaceDefinitionId', 'AbilityDefinitionId', 'TokenDefinitionId',
    'ProgramId', 'CardNameId', 'SupertypeId', 'CardTypeId', 'SubtypeId',
    'KeywordAbilityId', 'ComponentDefinitionId'))
WRAPPER = [{'kind': 'uint32', 'map': False, 'message': None, 'name': 'value',
            'number': 1, 'packed': False, 'repeated': False}]


def compare_payload(old, new, message, schema, id_maps):
    """Require exact payloads except explicitly typed catalog ID correspondence.

    Unknown fields remain byte-exact. Numeric coincidence, field names and
    container names never establish ID types. Return a diagnostic change count.
    """
    if not isinstance(id_maps, dict) or not id_maps or id_maps.keys() - ID_TYPES:
        raise ValueError('unsupported catalog ID domain')
    for kind, mapping in id_maps.items():
        if (not isinstance(mapping, dict) or not mapping or len(mapping) > 32768
                or any(type(x) is not int or not 0 <= x < 2**32
                       for pair in mapping.items() for x in pair)
                or len(set(mapping.values())) != len(mapping)):
            raise ValueError('ID proposal must be a bounded injective uint32 map')
        if schema.get(kind) != WRAPPER:
            raise ValueError('unsupported exact catalog ID schema')

    def walk(before, after, kind, depth):
        if depth > 128:
            raise ValueError('wire nesting exceeds bound')
        left, right = trace.fields(before), trace.fields(after)
        if kind in id_maps:
            def index(items):
                if not items:
                    return 0  # protobuf default scalar
                if len(items) != 1 or items[0][:2] != (1, 0):
                    raise ValueError('noncanonical catalog ID wrapper')
                value, consumed = trace._varint(items[0][2], 0)
                if (value == 0 or value >= 2**32 or consumed != len(items[0][2])
                        or consumed != (value.bit_length() + 6) // 7):
                    raise ValueError('noncanonical catalog ID value')
                return value
            a, b = index(left), index(right)
            if a not in id_maps[kind] or id_maps[kind][a] != b:
                raise ValueError('catalog ID differs from explicit proposal: ' + kind + ' ' + str(a) + ' -> ' + str(b) + ' expected ' + str(id_maps[kind].get(a)))
            return int(a != b)
        if len(left) != len(right):
            raise ValueError('payload field count differs: ' + kind)
        metadata = schema.get(kind, [])
        by_number = {field['number']: field for field in metadata}
        if len(by_number) != len(metadata):
            raise ValueError('duplicate schema field')
        changes = 0
        for a, b in zip(left, right, strict=True):
            if a[:2] != b[:2]:
                raise ValueError('payload tag/order differs: ' + kind)
            field = by_number.get(a[0], {})
            nested = field.get('message')
            if nested:
                if a[1] != 2 or field.get('kind') != 'message':
                    raise ValueError('nested payload wire type differs')
                changes += walk(a[2], b[2], nested, depth + 1)
            elif a[2] != b[2]:
                raise ValueError('unmapped payload changed: ' + kind + '.' + field.get('name', str(a[0])))
        return changes

    return {'kind': 'unverified-wire-correspondence', 'payload_remapping_authorized': False,
            'changed_catalog_id_occurrences': walk(old, new, message, 0)}
