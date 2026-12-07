"""Structural prerequisites for composed offline graph evidence.

Expected cases and schemas must come from trusted source/receipt bindings. This
module does not mint acceptance, reserve authority or trust success flags.
"""
import re
import card_agent_card_embedding as embedding
import card_agent_debug_graph as debug
from card_agent_graph_pair import TABLES, REGISTRIES, members, dense

OWNERS = dict(cards='CardDefinition', faces='FaceDefinition', abilities='AbilityDefinition',
              tokens='TokenDefinition', costs='ManaCostExpr', programs='Program',
              components='ComponentDefinition', printings='PrintingDefinition')
# Debug text names the struct, not an alias: `Program` is `pub type Program = ProgramIr<QueryKind>` since the
# rules IR became generic over the game's vocabulary, so a programs record prints as `ProgramIr { .. }`.
RECORD_NAMES = {'Program': ('Program', 'ProgramIr')}
IDENT = r'[A-Za-z_][A-Za-z0-9_]*'


def struct_body(source, name, followed=()):
    """Body of `pub struct Name {`, following one `pub type Name = Target<..>;` alias to its struct.

    The struct may take generic parameters. A missing or duplicated declaration, or an alias chain, fails.
    """
    structs = re.findall(r'^pub struct ' + name + r'(?:<[^\n{]*>)? \{\n(.*?)^\}', source, re.M | re.S)
    aliases = re.findall(r'^pub type ' + name + r'(?:<[^\n=]*>)? = (' + IDENT + r')(?:<[^\n;]*>)?;$', source, re.M)
    if len(structs) + len(aliases) != 1:
        raise ValueError('missing or ambiguous trusted struct declaration')
    if structs:
        return structs[0]
    if followed:
        raise ValueError('missing or ambiguous trusted struct declaration')
    return struct_body(source, aliases[0], (name,))


def source_schema(content_model, rules_model, mana_model=''):
    """Extract exact public root fields from bound Rust source, never Debug text."""
    result = {}
    for domain, owner in OWNERS.items():
        source = rules_model if domain == 'programs' else content_model
        if domain == 'costs':
            source += '\n' + mana_model
        body = struct_body(source, owner)
        fields = re.findall(r'^    pub ([a-z_][a-z_0-9]*):', body, re.M)
        # These bound structs use one-line public fields. New layouts fail
        # rather than being silently omitted by this conservative extractor.
        lines = [line.strip() for line in body.splitlines() if line.strip() and not line.strip().startswith('//')]
        if len(lines) != len(fields) or len(set(fields)) != len(fields) or not fields:
            raise ValueError('unsupported trusted struct field layout')
        result[domain] = tuple(fields)
    return result


def registry_lengths(node):
    lengths = {}
    fields = members(node, 'SemanticRegistries', REGISTRIES)
    for domain, registry in fields.items():
        values = members(registry, 'SemanticRegistry', ('entries', 'by_external_id', 'marker'))
        entries, lookup = values['entries'], values['by_external_id']
        if entries.kind != 'list' or len(entries.items) > 32768 or lookup.kind not in ('map', 'brace'):
            raise ValueError('invalid registry container')
        identities = {}
        for index, entry in enumerate(entries.items):
            record = members(entry, 'RegistryEntry', ('external_id', 'schema_version'))
            key = record['external_id']
            if key.kind != 'string' or key.name in identities:
                raise ValueError('duplicate or invalid registry identity')
            identities[key.name] = index
        actual = {}
        for key, value in lookup.items:
            if key.kind != 'string' or key.name in actual:
                raise ValueError('invalid registry lookup key')
            actual[key.name] = dense(value)
        if identities != actual:
            raise ValueError('registry lookup does not cover exact entries')
        lengths[domain] = len(entries.items)
    return lengths


def validate_references(node, lengths):
    for owner, variants, index in debug.dense_contexts(node):
        domain = debug.DOMAIN_CONTEXTS.get((owner, variants))
        if domain is None:
            raise ValueError('unknown source definition ID domain: ' + repr((owner, variants)))
        if domain not in lengths or not 0 <= index < lengths[domain]:
            raise ValueError('out of range source definition ID: ' + domain)


def validate_case(case, schema):
    embedding.validate_case(case)
    if set(schema) != set(TABLES) or any(not case[name] for name in ('cards', 'faces', 'costs', 'printings')):
        raise ValueError('empty or incomplete catalog graph')
    lengths = {name: len(case[name]) for name in TABLES}
    lengths.update(registry_lengths(debug.parse(case['registries'])))
    for domain in TABLES:
        for index, value in enumerate(case[domain]):
            node = debug.parse(value['complete_debug'] if isinstance(value, dict) else value)
            fields = members(node, RECORD_NAMES.get(OWNERS[domain], OWNERS[domain]), schema[domain])
            if domain not in ('costs', 'programs') and dense(fields['id']) != index:
                raise ValueError('source record self ID differs from table slot')
            validate_references(node, lengths)
    return lengths


def validate_cohort(value, expected_cases, schema):
    if (not isinstance(value, dict) or set(value) != {'contract', 'kind', 'body_encoding', 'cases'}
            or value['contract'] != embedding.CONTRACT or value['kind'] != 'offline-evidence-only'
            or value['body_encoding'] != 'complete-rust-debug-not-a-portable-proof'
            or not isinstance(value['cases'], list) or len(value['cases']) != 24
            or len(expected_cases) != 24):
        raise ValueError('incomplete trusted graph cohort')
    expected = [(row['case'], row['card'], row['cluster']) for row in expected_cases]
    observed = [(row['case'], row['card'], row['cluster']) for row in value['cases']]
    if len(set(expected)) != 24 or observed != expected:
        raise ValueError('graph cohort differs from exact trusted case inventory')
    counts = [validate_case(case, schema) for case in value['cases']]
    return {'kind': 'offline-graph-input-validation', 'payload_remapping_authorized': False,
            'cases_checked': 24, 'table_counts': counts}
