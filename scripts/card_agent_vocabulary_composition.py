"""Compose historical offline evidence, without granting live acceptance.

The caller supplies separately retained execution-receipt anchors. These are
integrity inputs, not an authority credential; this module has no DB operation.
A future checked adapter must obtain them from trusted execution history.
"""
import json
from pathlib import Path
import re
import card_agent_characterization as legacy
import card_agent_graph_admission as admission
import card_agent_graph_pair as graph
import card_agent_ruleset_pair as rules
import card_agent_catalog_indexes as indexes
import card_agent_vocabulary_trace as trace
import card_agent_old_catalog as old_catalog

EXPORTERS = {
    'graph': ('d672c87aa17c0db87ddff4082be8a3c86c96088a', 'card_agent_card_embedding.py', 'card-agent-card-embedding-probe.rs'),
    'indexes': ('8c01f36ff81551ec65230fe640d13a504c11e3f5', 'card_agent_catalog_indexes.py', 'card-agent-catalog-index-probe.rs'),
    'trace': ('650269076521a2ddab788a1069a888a721f78007', 'card_agent_vocabulary_trace.py', 'card-agent-vocabulary-trace-probe.rs'),
    'vocabulary': ('030bd852a05ed38b03d5bac814effbb3ecfe9792', 'card_agent_vocabulary_diagnostic.py', 'card-agent-vocabulary-probe.rs'),
}
WIRE_NAMES = dict(cards='CardDefinitionId', faces='FaceDefinitionId', abilities='AbilityDefinitionId',
                  tokens='TokenDefinitionId', programs='ProgramId', components='ComponentDefinitionId',
                  card_names='CardNameId', supertypes='SupertypeId', card_types='CardTypeId',
                  subtypes='SubtypeId', keywords='KeywordAbilityId')
SENTINEL_SOURCE = 'crates/vizier-magic/src/game/query_spell_program.rs'
SENTINEL_SHA = 'f672d4a0379f94fd4bca16b7e3fb41681c0152e71fc74bc4fdea7ffc07a8f664'


def read(path, checksum=None):
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        raise ValueError('evidence must be a regular file')
    data = path.read_bytes()
    if checksum is not None and (not re.fullmatch('[0-9a-f]{64}', checksum) or legacy.digest(data) != checksum):
        raise ValueError('evidence differs from retained execution anchor')
    return json.loads(data)


def lineage(repo, context):
    if set(context) != {'base_commit', 'source_commit', 'proposal_commit', 'receipt_anchors'}:
        raise ValueError('incomplete exact historical context')
    for key in ('base_commit', 'source_commit', 'proposal_commit'):
        commit = context[key]
        if not re.fullmatch('[0-9a-f]{40}', commit) or legacy.git(repo, 'rev-parse', commit + '^{commit}') != commit:
            raise ValueError('exact lineage commit required')
    for ancestor in ('base_commit', 'proposal_commit'):
        if legacy.git(repo, 'merge-base', context[ancestor], context['source_commit']) != context[ancestor]:
            raise ValueError('export source does not descend from exact proposal and target')
    return {side: legacy.git(repo, 'rev-parse', context[side + '_commit'] + '^{tree}') for side in ('base', 'source')}


def exporter(repo, binding, kind):
    revision, helper, template = EXPORTERS[kind]
    # The typed comparator was added to the trace helper without changing its
    # exporter. Preserve original receipts and recognize that exact tested pair.
    revisions = (revision, '8c01f36ff81551ec65230fe640d13a504c11e3f5') if kind == 'trace' else (revision,)
    if not any(all(binding[field] == legacy.digest(legacy.blob(repo, candidate, 'scripts/' + name))
                   for field, name in (('helper_sha256', helper), ('template_sha256', template)))
               for candidate in revisions):
        raise ValueError('unreviewed exporter provenance: ' + kind)


def require_complete_pair(paired):
    if paired['unreferenced_old_records'] or not paired['all_old_records_compared']:
        raise ValueError('incomplete old catalog correspondence')


def compose(repo, directories, context):
    """Recompute every leg; input summaries and success flags are never credit."""
    repo = Path(repo)
    trees = lineage(repo, context)
    names = {kind + '-' + side for kind in ('graph', 'indexes', 'trace') for side in ('base', 'source')} | {'vocabulary', 'old-catalog'}
    if set(directories) != names or set(context['receipt_anchors']) != names:
        raise ValueError('missing or unexpected execution leg')
    dirs = {name: Path(path) for name, path in directories.items()}
    receipts = {}
    for name in sorted(names):
        filename = 'export-receipt.json' if name.startswith('trace-') else 'vocabulary-diagnostic.json' if name == 'vocabulary' else 'receipt.json'
        receipts[name] = read(dirs[name] / filename, context['receipt_anchors'][name])
    baseline_data = legacy.blob(repo, context['base_commit'], legacy.BASELINE)
    expected = legacy.baseline_value(baseline_data)['cases']
    cohorts, private = {}, {}
    for side in ('base', 'source'):
        commit = context[side + '_commit']
        for kind in ('graph', 'indexes', 'trace'):
            receipt = receipts[kind + '-' + side]
            binding = receipt['binding']
            if binding['commit'] != commit or binding['tree'] != trees[side]:
                raise ValueError('execution leg differs from exact source tree')
            exporter(repo, binding, kind)
        protected = legacy.git(repo, 'ls-tree', '-r', commit, '--',
            'crates/vizier-core/src', 'crates/vizier-magic-state/src/state',
            'crates/vizier-magic-wire', 'crates/vizier-protocol',
            legacy.CHARACTERIZATION, 'Cargo.lock', 'Cargo.toml')
        if receipts['trace-' + side]['binding']['protected_sources'] != protected:
            raise ValueError('trace runtime source binding changed')
        gr = receipts['graph-' + side]
        if set(gr['binding']['definition_owners']) != {'crates/vizier-content-magic/src/model.rs', 'crates/vizier-rules/src/ruleset.rs'}:
            raise ValueError('missing graph source binding')
        cohorts[side] = read(dirs['graph-' + side] / 'card-graph.json', gr['artifact']['sha256'])
        for path, checksum in gr['binding']['definition_owners'].items():
            if legacy.digest(legacy.blob(repo, commit, path)) != checksum:
                raise ValueError('graph definition source changed')
        schema = admission.source_schema(*(legacy.blob(repo, commit, path).decode() for path in
            ('crates/vizier-content-magic/src/model.rs', 'crates/vizier-rules/src/model.rs')))
        admission.validate_cohort(cohorts[side], expected, schema)
        full = read(dirs['indexes-' + side] / 'catalog-indexes.json', receipts['indexes-' + side]['artifact_sha256'])
        if full['contract'] != 'offline-full-catalog-v1' or len(full['cases']) != 24:
            raise ValueError('incomplete private catalog cohort')
        private[side] = full['cases']
        if (dirs['trace-' + side] / 'baseline.json').read_bytes() != baseline_data:
            raise ValueError('trace baseline is not exact accepted baseline')
        if legacy.digest(legacy.blob(repo, commit, SENTINEL_SOURCE)) != SENTINEL_SHA:
            raise ValueError('core program sentinel source changed')
    voc = receipts['vocabulary']; binding = voc['binding']
    exporter(repo, binding, 'vocabulary')
    for side in ('base', 'source'):
        if binding[side + '_commit'] != context[side + '_commit'] or binding[side + '_tree'] != trees[side]:
            raise ValueError('vocabulary source differs')
    vocabularies = [read(dirs['vocabulary'] / (side + '-vocabulary.json'), voc['exports'][side]) for side in ('base', 'source')]
    old = receipts['old-catalog']
    for side in ('base', 'source'):
        if old[side + '_commit'] != context[side + '_commit']:
            raise ValueError('old-catalog execution source differs')
        if old_catalog.artifacts(dirs['old-catalog'] / side) != old[side + '_artifacts']:
            raise ValueError('old-catalog execution artifact changed')
    if set(old['tooling']) != {'card_agent_old_catalog.py', 'card-agent-old-catalog-codec.rs', 'card-agent-old-catalog-probe.rs'}:
        raise ValueError('missing old-catalog exporter binding')
    for name, checksum in old['tooling'].items():
        if checksum != legacy.digest(legacy.blob(repo, '2925f9b9f8b9248d51ca6ae8da4325a7e1e97bcc', 'scripts/' + name)):
            raise ValueError('old-catalog exporter provenance changed')
    old_catalog.compare(dirs['old-catalog'] / 'base', dirs['old-catalog'] / 'source', old['base_artifacts'])
    maps, cases = {}, []
    for before, after, pb, pa in zip(cohorts['base']['cases'], cohorts['source']['cases'], private['base'], private['source'], strict=True):
        paired = graph.pair_graphs(before, after)
        require_complete_pair(paired)
        rules.pair_rulesets(before, after)
        indexes.compare_indexes(indexes.bind_catalog(pb, before), indexes.bind_catalog(pa, after), paired['maps'])
        maps[before['case']] = {'vizier.mtg.v2.' + WIRE_NAMES[k]: v.copy() for k, v in paired['maps'].items() if k in WIRE_NAMES and v}
        maps[before['case']].setdefault('vizier.mtg.v2.ProgramId', {})[2**32 - 1] = 2**32 - 1
        cases.append(before['case'])
    trace.compare(dirs['trace-base'], dirs['trace-source'], *vocabularies, id_maps_by_case=maps)
    return {'kind': 'composed-historical-offline-evidence', 'acceptance': False,
            'payload_remapping_authorized': False, 'context': context, 'trees': trees, 'cases': cases,
            'limitations': ['no checked authority or independent acceptance',
                            'exact historical proposal only; successor requires fresh evidence']}
