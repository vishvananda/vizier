"""Offline private-index export and comparison; no live database or authority."""
from pathlib import Path
import json
import subprocess
import tempfile
import card_agent_characterization as legacy
import card_agent_debug_graph as debug
from card_agent_graph_pair import members, dense, TABLES
from card_agent_process import bounded_run
from card_agent_resources import verification_environment

TEMPLATE = Path(__file__).with_name('card-agent-catalog-index-probe.rs')
INDEXES = ('by_oracle_id', 'by_card_name', 'abilities_by_owner_ordinal', 'linked_ability_pairs')


def bind_catalog(full, prior):
    for key in ('case', 'card', 'cluster', 'catalog_hash', 'ruleset_hash'):
        if full[key] != prior[key]:
            raise ValueError('private-index export differs from retained graph identity')
    fields = members(debug.parse(full['full_catalog']), 'DefinitionCatalog', (*TABLES, 'registries', *INDEXES))
    for table in TABLES:
        expected = tuple(debug.parse(value['complete_debug'] if isinstance(value, dict) else value) for value in prior[table])
        if fields[table] != debug.Node('list', '', expected):
            raise ValueError('private-index export changed public table: ' + table)
    if fields['registries'] != debug.parse(prior['registries']):
        raise ValueError('private-index export changed registries')
    return {key: fields[key] for key in INDEXES}


def compare_indexes(before, after, maps):
    def mapped(domain, value):
        index = dense(value)
        if index not in maps.get(domain, {}):
            raise ValueError('private index has unmapped ' + domain)
        return maps[domain][index]

    def owner(value, translate):
        if value.kind != 'tuple' or value.name not in ('Face', 'Token') or len(value.items) != 1:
            raise ValueError('invalid private-index owner')
        domain = 'faces' if value.name == 'Face' else 'tokens'
        return value.name, mapped(domain, value.items[0]) if translate else dense(value.items[0])

    def entries(name, node, translate):
        if node.kind not in ('map', 'brace') or (node.kind == 'brace' and node.items):
            raise ValueError('invalid private-index map')
        result = {}
        for key, value in node.items:
            if name == 'by_oracle_id':
                if key.kind != 'string':
                    raise ValueError('invalid Oracle index key')
                canonical = key.name
            elif name == 'by_card_name':
                canonical = mapped('card_names', key) if translate else dense(key)
            else:
                if key.kind != 'tuple' or key.name or len(key.items) != 2:
                    raise ValueError('invalid owner/ordinal index key')
                ordinal = key.items[1]
                if ordinal.kind != 'int' or not 0 <= int(ordinal.name) < 2**32:
                    raise ValueError('invalid owner ordinal/group')
                canonical = owner(key.items[0], translate), int(ordinal.name)
            domain = 'cards' if name in ('by_oracle_id', 'by_card_name') else 'abilities'
            target = mapped(domain, value) if translate else dense(value)
            if canonical in result:
                raise ValueError('duplicate mapped private-index key')
            result[canonical] = target
        return result

    if set(before) != set(INDEXES) or set(after) != set(INDEXES):
        raise ValueError('unknown or missing private index')
    counts = {}
    for name in INDEXES:
        old, new = entries(name, before[name], True), entries(name, after[name], False)
        if any(key not in new or value != new[key] for key, value in old.items()):
            raise ValueError('old private lookup changed: ' + name)
        counts[name] = len(old)
    return {'kind': 'offline-private-index-evidence', 'payload_remapping_authorized': False, 'compared': counts}


def export(repo, output, commit):
    repo, output = Path(repo).resolve(), Path(output).resolve()
    if len(commit) != 40 or legacy.git(repo, 'rev-parse', commit + '^{commit}') != commit:
        raise ValueError('exact exporter source commit required')
    output.mkdir(parents=True, exist_ok=False)
    binding = {'commit': commit, 'tree': legacy.git(repo, 'rev-parse', commit + '^{tree}'),
               'template_sha256': legacy.digest(TEMPLATE.read_bytes()),
               'helper_sha256': legacy.digest(Path(__file__).read_bytes())}
    tree = output / 'source'
    legacy.git(repo, 'worktree', 'add', '--detach', str(tree), commit)
    hook = tree / legacy.CHARACTERIZATION
    original = hook.read_bytes(); instrumented = original + b'\n' + TEMPLATE.read_bytes()
    try:
        hook.write_bytes(instrumented)
        env = verification_environment(); env.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
        env['VIZIER_CATALOG_INDEX_OUTPUT'] = str(output / 'catalog-indexes.json')
        env['CARGO_TARGET_DIR'] = str(output.parent / 'card-graph-target')
        with (output / 'execution.log').open('xb') as log:
            bounded_run(('cargo', 'test', '--locked', '-p', 'vizier-compliance', '--all-features', '--lib',
                         'characterization_tests::card_agent_catalog_index_probe', '--', '--exact'),
                        cwd=tree, env=env, check=True, timeout=10800, stdout=log, stderr=subprocess.STDOUT)
    finally:
        if hook.is_symlink() or hook.read_bytes() != instrumented:
            raise ValueError('export hook changed; source retained')
        hook.write_bytes(original)
        if legacy.git(tree, 'status', '--porcelain'):
            raise ValueError('export changed source; retained')
        legacy.git(repo, 'worktree', 'remove', str(tree))
    if binding['template_sha256'] != legacy.digest(TEMPLATE.read_bytes()) or binding['helper_sha256'] != legacy.digest(Path(__file__).read_bytes()):
        raise ValueError('exporter changed during execution')
    data = output / 'catalog-indexes.json'
    receipt = {'kind': 'offline-catalog-index-export', 'binding': binding, 'artifact_sha256': legacy.digest(data.read_bytes())}
    with (output / 'receipt.json').open('xb') as file:file.write(legacy.encoded(receipt))
    return receipt
