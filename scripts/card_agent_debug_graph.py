"""Strict offline parser for retained Rust Debug catalog evidence.

Parsing supplies no semantic equivalence or remapping authority. DenseId's
missing generic type must be recovered from an explicitly reviewed owner field.
"""
from dataclasses import dataclass
import re

INTEGER = re.compile(r'-?(?:0|[1-9][0-9]*)')
IDENTIFIER = re.compile(r'[A-Za-z_][A-Za-z0-9_:]*')
FIELD = re.compile(r'[A-Za-z_][A-Za-z0-9_]*')
MARKER = re.compile(r'<fn\(\) -> [A-Za-z_][A-Za-z0-9_:]*>')


@dataclass(frozen=True)
class Node:
    kind: str
    name: str
    items: tuple


class Parser:
    def __init__(self, text, *, max_nodes=1000000, max_depth=128):
        if not isinstance(text, str) or len(text) > 16 * 1024 * 1024:
            raise ValueError('bounded Debug text required')
        self.text, self.offset = text, 0
        self.nodes, self.max_nodes, self.max_depth = 0, max_nodes, max_depth

    def whitespace(self):
        while self.offset < len(self.text) and self.text[self.offset].isspace():
            self.offset += 1

    def peek(self):
        self.whitespace()
        return self.text[self.offset:self.offset + 1]

    def take(self, expected):
        if self.peek() != expected:
            raise ValueError('unexpected Debug syntax at ' + str(self.offset))
        self.offset += 1

    def string(self, quote):
        self.take(quote)
        result = []
        while self.offset < len(self.text):
            char = self.text[self.offset]
            self.offset += 1
            if char == quote:
                value = ''.join(result)
                if quote == "'" and len(value) != 1:
                    raise ValueError('invalid Debug character literal')
                return Node('char' if quote == "'" else 'string', value, ())
            if ord(char) < 32:
                raise ValueError('unescaped control character in Debug string')
            if char != '\\':
                result.append(char)
                continue
            if self.offset >= len(self.text):
                break
            escape = self.text[self.offset]
            self.offset += 1
            simple = {'n': '\n', 'r': '\r', 't': '\t', '0': '\0', '\\': '\\', '"': '"', "'": "'"}
            if escape in simple:
                result.append(simple[escape])
            elif escape == 'u' and self.text[self.offset:self.offset + 1] == '{':
                end = self.text.find('}', self.offset + 1)
                digits = self.text[self.offset + 1:end] if end >= 0 else ''
                if not re.fullmatch('[0-9a-fA-F]{1,6}', digits):
                    raise ValueError('invalid Debug Unicode escape')
                value = int(digits, 16)
                if value > 0x10ffff or 0xd800 <= value <= 0xdfff:
                    raise ValueError('invalid Unicode scalar')
                result.append(chr(value))
                self.offset = end + 1
            else:
                raise ValueError('unknown Debug escape')
        raise ValueError('unterminated Debug string')

    def sequence(self, closing, depth):
        values = []
        if self.peek() == closing:
            self.take(closing)
            return tuple(values)
        while True:
            values.append(self.value(depth + 1))
            if self.peek() == closing:
                self.take(closing)
                return tuple(values)
            self.take(',')
            if self.peek() == closing:
                self.take(closing)
                return tuple(values)

    def value(self, depth=0):
        self.nodes += 1
        if self.nodes > self.max_nodes or depth > self.max_depth:
            raise ValueError('Debug graph budget exceeded')
        char = self.peek()
        if char in ('"', "'"):
            return self.string(char)
        if char == '[':
            self.take('[')
            return Node('list', '', self.sequence(']', depth))
        if char == '(':
            self.take('(')
            return Node('tuple', '', self.sequence(')', depth))
        if char == '{':
            self.take('{')
            if self.peek() == '}':
                self.take('}')
                return Node('brace', '', ())
            first = self.value(depth + 1)
            if self.peek() != ':':
                values = [first]
                while self.peek() != '}':
                    self.take(',')
                    if self.peek() == '}':
                        break
                    values.append(self.value(depth + 1))
                self.take('}')
                if len(set(values)) != len(values):
                    raise ValueError('duplicate Debug set entry')
                return Node('set', '', tuple(values))
            pairs = []
            while True:
                self.take(':')
                pairs.append((first, self.value(depth + 1)))
                if self.peek() == '}':
                    self.take('}')
                    break
                self.take(',')
                first = self.value(depth + 1)
            if len({key for key, _ in pairs}) != len(pairs):
                raise ValueError('duplicate Debug map key')
            return Node('map', '', tuple(pairs))
        numeric = INTEGER.match(self.text, self.offset)
        if numeric:
            token = numeric.group()
            self.offset += len(token)
            return Node('int', token, ())
        identifier = IDENTIFIER.match(self.text, self.offset)
        if not identifier:
            raise ValueError('unknown Debug token at ' + str(self.offset))
        name = identifier.group()
        self.offset += len(name)
        if name == 'PhantomData' and self.peek() == '<':
            # Only this exact non-runtime marker grammar is accepted; no generic
            # expression parsing or evaluation is involved.
            marker = MARKER.match(self.text, self.offset)
            if not marker:
                raise ValueError('unknown PhantomData marker')
            self.offset += len(marker.group())
            return Node('marker', name + marker.group(), ())
        if self.peek() == '(':
            self.take('(')
            return Node('tuple', name, self.sequence(')', depth))
        if self.peek() != '{':
            return Node('atom', name, ())
        self.take('{')
        fields = []
        while self.peek() != '}':
            key = FIELD.match(self.text, self.offset)
            if not key:
                raise ValueError('invalid Debug field')
            self.offset += len(key.group())
            self.take(':')
            fields.append((key.group(), self.value(depth + 1)))
            if self.peek() != '}':
                self.take(',')
        self.take('}')
        if len({key for key, _ in fields}) != len(fields):
            raise ValueError('duplicate Debug struct field')
        return Node('struct', name, tuple(fields))


def parse(text, **limits):
    parser = Parser(text, **limits)
    result = parser.value()
    if parser.peek():
        raise ValueError('trailing Debug input at ' + str(parser.offset))
    return result


def dense_contexts(node, owner=(), variants=()):
    """Enumerate required typed owner contexts; this never assigns a domain."""
    if node.kind == 'tuple' and node.name == 'DenseId':
        if len(node.items) != 1 or node.items[0].kind != 'int' or not 0 <= int(node.items[0].name) < (1 << 32):
            raise ValueError('noncanonical DenseId')
        yield owner, variants, int(node.items[0].name)
    elif node.kind == 'struct':
        for field, value in node.items:
            yield from dense_contexts(value, (node.name, field), ())
    elif node.kind == 'map':
        for key, value in node.items:
            yield from dense_contexts(key, owner, variants + ('map-key',))
            yield from dense_contexts(value, owner, variants + ('map-value',))
    else:
        for value in node.items:
            yield from dense_contexts(value, owner, variants + ((node.name,) if node.name else ()))


def require_known_dense_contexts(node, domains):
    """Fail closed until every ID's erased generic type has a reviewed mapping."""
    unknown = sorted({(owner, variants) for owner, variants, _ in dense_contexts(node)
                      if (owner, variants) not in domains})
    if unknown:
        raise ValueError('unclassified DenseId contexts: ' + repr(unknown))

# Explicit source-type classification, not a mapping or permission to change IDs.
# Owners are declared in vizier-content-magic/src/model*.rs and the corresponding
# typed definition modules. PhantomData erased by Debug does not authorize a
# catch-all domain for SemanticRegistry.by_external_id.
DOMAIN_CONTEXTS = {}


def _domains(domain, entries):
    for owner, field, variants in entries:
        key = ((owner, field), tuple(variants))
        if key in DOMAIN_CONTEXTS:
            raise ValueError('duplicate typed context declaration')
        DOMAIN_CONTEXTS[key] = domain


_domains('cards', [('CardDefinition', 'id', ()), ('FaceDefinition', 'card', ()),
                   ('ComponentDefinition', 'card', ()), ('PrintingDefinition', 'card', ())])
_domains('faces', [('CardDefinition', 'faces', ()), ('CardDefinition', 'default_face', ()),
                   ('FaceDefinition', 'id', ()), ('AbilityDefinition', 'owner', ('Face',))])
_domains('abilities', [('AbilityDefinition', 'id', ()), ('FaceDefinition', 'abilities', ()),
                       ('TokenDefinition', 'abilities', ())])
_domains('tokens', [('TokenDefinition', 'id', ()), ('AbilityDefinition', 'owner', ('Token',)),
                    ('AbilityDefinition', 'token_definitions', ())])
_domains('components', [('CardDefinition', 'components', ()), ('ComponentDefinition', 'id', ())])
_domains('printings', [('CardDefinition', 'printing', ()), ('PrintingDefinition', 'id', ())])
_domains('card_names', [(owner, 'name', ()) for owner in
                        ('CardDefinition', 'FaceDefinition', 'TokenDefinition', 'ComponentDefinition')])
_domains('keywords', [('CardDefinition', 'keywords', ()), ('TokenDefinition', 'keywords', ()),
                      ('PermanentCharacteristics', 'required_keywords', ()), ('AttachedObjectHasKeyword', 'keyword', ())])
_domains('mechanics', [('AbilityDefinition', 'mechanic', ())])
_domains('supertypes', [('TypeLine', 'supertypes', ()), ('ManaSpendTerm', 'atom', ('Quality', 'Supertype')),
                        ('ManaRiderSpell', 'quality', ('Supertype',))])
_domains('costs', [('FaceDefinition', 'mana_cost', ()), ('TokenDefinition', 'mana_cost', ()),
                   ('ActivationDefinition', 'mana_cost', ('Some',)), ('PerSelectedPermanent', 'cost', ()),
                   ('PerSourceCounter', 'cost', ()), ('ResolutionPaymentDefinition', 'cost', ('Fixed',)),
                   ('TargetCountCostIncreaseDefinition', 'cost', ())])
_domains('programs', [('AbilityPrograms', field, ('Some',)) for field in ('condition', 'cost', 'replacement', 'resolution')]
         + [('AbilityPrograms', 'continuous', ()), ('ModeDefinition', 'program', ()), ('StaticContribution', 'program', ()),
            ('ResolutionPaymentDefinition', 'alternate_program', ('Some',)),
            ('ResolutionPaymentDefinition', 'preparation_program', ('Some',)),
            ('TriggerDefinition', 'condition_program', ('Some',))])
_domains('card_types', [(owner, field, ()) for owner, field in (
    ('TypeLine', 'card_types'), ('NoPermanents', 'card_types'), ('PermanentAttachedToTypes', 'attached_to_types'),
    ('PermanentCharacteristics', 'excluded_types'), ('PermanentCharacteristics', 'required_types'),
    ('PermanentSetPredicate', 'card_types'), ('ResolutionPermanentSelectionDefinition', 'card_types'),
    ('SourceControllerZoneCards', 'card_types'), ('SpellCharacteristics', 'required_types'),
    ('StaticSelectorDefinition', 'excluded_permanent_types'), ('StaticSelectorDefinition', 'permanent_types'),
    ('TargetNumericComparison', 'required_types'), ('TargetPlayerZoneCards', 'card_types'), ('ZoneCards', 'card_types'))]
    + [('AbilityDefinition', 'additional_costs', ('SacrificePermanent', 'PermanentTypes')),
       ('ManaSpendTerm', 'atom', ('Quality', 'CardType')),
       ('ManaRiderSpell', 'quality', ('CardType',)),
       ('ManaRiderSpell', 'card_type', ('Some',)),
       ('ResolutionSacrificeDefinition', 'predicate', ('PermanentTypes',)),
       ('SpellCharacteristics', 'exclude_if_targeted_by_other_same_name_source_type', ('Some',))]
    + [('TargetGroupDefinition', 'predicate', (variant,)) for variant in
       ('PermanentTypes', 'SourceControllerPermanentTypes', 'SpellTypes')]
    + [('TriggerDefinition', 'object_filter', ('Some', variant)) for variant in ('PermanentTypes', 'SpellTypes')])
_domains('subtypes', [(owner, field, ()) for owner, field in (
    ('TypeLine', 'subtypes'), ('PermanentAttachedToTypes', 'required_subtypes'),
    ('PermanentCharacteristics', 'excluded_subtypes'), ('PermanentCharacteristics', 'required_subtypes'),
    ('PermanentSetPredicate', 'required_subtypes'), ('StaticSelectorDefinition', 'subtypes'))]
    + [('TargetGroupDefinition', 'predicate', (variant,)) for variant in
       ('ActivePlayerContinuousCreatureWithoutSubtypes', 'PermanentSubtypes')]
    + [('TriggerDefinition', 'object_filter', ('Some', variant)) for variant in
       ('PermanentSubtypes', 'PermanentWithoutSubtypes')]
    + [('ManaSpendTerm', 'atom', ('Quality', 'Subtype')), ('ManaRiderSpell', 'quality', ('Subtype',))])


def inventory(export):
    """Inventory all 24 retained graphs; report unresolved contexts explicitly."""
    from functools import lru_cache
    if (export.get('contract') != 'card-catalog-embedding-evidence-v1'
            or export.get('kind') != 'offline-evidence-only'
            or export.get('body_encoding') != 'complete-rust-debug-not-a-portable-proof'
            or not isinstance(export.get('cases'), list) or len(export['cases']) != 24):
        raise ValueError('exact retained card graph export required')

    @lru_cache(maxsize=8192)
    def contexts(text):
        return tuple(dense_contexts(parse(text)))

    tables = ('cards', 'faces', 'abilities', 'tokens', 'costs', 'programs', 'components', 'printings', 'registries', 'ruleset')
    unique, records, identities = {}, 0, set()
    for case in export['cases']:
        if case['case'] in identities:
            raise ValueError('duplicate retained case identity')
        identities.add(case['case'])
        for table in tables:
            values = case[table] if table not in ('registries', 'ruleset') else [case[table]]
            for value in values:
                body = value['complete_debug'] if table in ('cards', 'faces', 'abilities') else value
                for owner, variants, index in contexts(body):
                    key = (owner, variants)
                    unique[key] = max(unique.get(key, 0), index)
                records += 1
    result = [{'owner': list(owner), 'variants': list(variants), 'maximum_index': index,
               'domain': DOMAIN_CONTEXTS.get((owner, variants))}
              for (owner, variants), index in sorted(unique.items())]
    return {'kind': 'offline-debug-context-inventory', 'payload_remapping_authorized': False,
            'cases': len(identities), 'records_parsed': records, 'contexts': result,
            'unclassified_contexts': [item for item in result if item['domain'] is None],
            'missing': ['paired complete graph equivalence', 'private catalog indexes',
                        'registry enclosing-domain binding', 'trusted acceptance adapter']}
