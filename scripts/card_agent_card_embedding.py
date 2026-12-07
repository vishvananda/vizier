"""Retain complete card graph evidence and propose unverified Oracle ID maps.

This module never authorizes payload remapping. Complete linked graph
normalization is still required before the ID proposal can support a proof.
"""
import json
from pathlib import Path
import re
import subprocess
import tempfile

import card_agent_characterization as legacy
from card_agent_process import bounded_run
from card_agent_resources import verification_environment

TEMPLATE = Path(__file__).with_name('card-agent-card-embedding-probe.rs')
CONTRACT = 'card-catalog-embedding-evidence-v1'
CASE_FIELDS = {'case', 'card', 'cluster', 'ruleset_hash', 'cardpack_hash', 'catalog_hash', 'registry_hash',
               'cards', 'faces', 'abilities', 'tokens', 'costs', 'programs', 'components', 'printings', 'registries', 'ruleset'}
CARD_FIELDS = {'index', 'oracle_id', 'original_set_codes', 'name', 'layout', 'faces', 'default_face',
               'color_identity', 'color_identity_is_explicit', 'produced_mana', 'components', 'printing',
               'keywords', 'deck_restrictions', 'casting_restrictions', 'complete_debug'}


def _table(items, fields):
    if not isinstance(items, list) or len(items) > 32768:
        raise ValueError('catalog table must be bounded')
    for index, item in enumerate(items):
        if not isinstance(item, dict) or set(item) != fields or type(item['index']) is not int or item['index'] != index:
            raise ValueError('incomplete, unknown or noncanonical catalog row')
        if not isinstance(item['complete_debug'], str) or not item['complete_debug']:
            raise ValueError('complete linked record body is required')
    return items


def _ids(values, table):
    return (isinstance(values, list) and all(type(value) is int and 0 <= value < len(table) for value in values)
            and len(set(values)) == len(values))


def validate_case(value):
    if not isinstance(value, dict) or set(value) != CASE_FIELDS:
        raise ValueError('unknown or incomplete catalog case fields')
    for key in ('ruleset_hash', 'cardpack_hash', 'catalog_hash', 'registry_hash'):
        if not isinstance(value[key], str) or not re.fullmatch('[0-9a-f]{64}', value[key]):
            raise ValueError('noncanonical catalog identity hash')
    cards = _table(value['cards'], CARD_FIELDS)
    faces = _table(value['faces'], {'index', 'card', 'name', 'mana_cost', 'abilities', 'complete_debug'})
    abilities = _table(value['abilities'], {'index', 'owner', 'ordinal', 'complete_debug'})
    by_oracle = {}
    for table in ('tokens', 'costs', 'programs', 'components', 'printings'):
        if not isinstance(value[table], list) or len(value[table]) > 32768 or any(not isinstance(row, str) or not row for row in value[table]):
            raise ValueError('complete bounded linked table bodies required')
    for field in ('registries', 'ruleset'):
        if not isinstance(value[field], str) or not value[field]:
            raise ValueError('complete ruleset/registry body required')
    for card in cards:
        oracle = card['oracle_id']
        if not isinstance(oracle, str) or not oracle or oracle in by_oracle:
            raise ValueError('missing or duplicate Oracle identity')
        by_oracle[oracle] = card
        if (not _ids(card['faces'], faces) or not card['faces']
                or type(card['default_face']) is not int or card['default_face'] not in card['faces']
                or not _ids(card['components'], value['components'])
                or type(card['printing']) is not int or not 0 <= card['printing'] < len(value['printings'])):
            raise ValueError('invalid direct card link')
        if any(faces[index]['card'] != card['index'] for index in card['faces']):
            raise ValueError('card/face ownership edge differs')
    for face in faces:
        if (type(face['card']) is not int or not 0 <= face['card'] < len(cards)
                or face['index'] not in cards[face['card']]['faces']
                or type(face['mana_cost']) is not int or not 0 <= face['mana_cost'] < len(value['costs'])
                or not _ids(face['abilities'], abilities)):
            raise ValueError('invalid linked face record')
    return by_oracle


def propose_identity_map(base, source):
    """Candidate identity correspondence only; changed bodies remain visible."""
    if any(base.get(key) != source.get(key) for key in ('case', 'card', 'cluster')):
        raise ValueError('catalog case identity changed')
    old, new = validate_case(base), validate_case(source)
    if old.keys() - new.keys():
        raise ValueError('old Oracle identities removed')
    links = {'index', 'name', 'faces', 'default_face', 'components', 'printing', 'keywords', 'complete_debug'}
    proposals = []
    for oracle, before in old.items():
        after = new[oracle]
        old_faces = [base['faces'][index]['complete_debug'] for index in before['faces']]
        new_faces = [source['faces'][index]['complete_debug'] for index in after['faces']]
        proposals.append({'oracle_id': oracle, 'old_card_definition_id': before['index'],
                          'new_card_definition_id': after['index'],
                          'unlinked_card_fields_equal': {key: value for key, value in before.items() if key not in links}
                              == {key: value for key, value in after.items() if key not in links},
                          'complete_card_body_equal': before['complete_debug'] == after['complete_debug'],
                          'complete_linked_face_bodies_equal': old_faces == new_faces})
    return {'kind': 'unverified-card-identity-proposal', 'payload_remapping_authorized': False,
            'case': base['case'], 'base_case_sha256': legacy.digest(legacy.encoded(base)),
            'source_case_sha256': legacy.digest(legacy.encoded(source)), 'proposals': proposals,
            'linked_table_bytes_equal': {table: base[table] == source[table]
                for table in ('faces', 'abilities', 'tokens', 'costs', 'programs', 'components', 'printings', 'registries', 'ruleset')},
            'missing': 'Complete typed normalization and equivalence of all linked card/face/ability/program/cost/component/printing records.'}


def export(root, output, *, commit):
    """Run a fresh diagnostic export; no database, coverage or acceptance writes."""
    root, output = Path(root).resolve(), Path(output).resolve()
    if not re.fullmatch('[0-9a-f]{40}', commit) or legacy.git(root, 'rev-parse', commit + '^{commit}') != commit:
        raise ValueError('catalog export requires exact commit')
    output.mkdir(parents=True, exist_ok=False)
    binding = {'commit': commit, 'tree': legacy.git(root, 'rev-parse', commit + '^{tree}'),
               'template_sha256': legacy.digest(TEMPLATE.read_bytes()), 'helper_sha256': legacy.digest(Path(__file__).read_bytes()),
               'definition_owners': {name: legacy.digest(legacy.blob(root, commit, name)) for name in (
                   'crates/vizier-content-magic/src/model.rs', 'crates/vizier-rules/src/ruleset.rs')}}
    parent = Path(tempfile.mkdtemp(prefix='card-graph-', dir=output))
    tree = parent / 'worktree'
    legacy.git(root, 'worktree', 'add', '--detach', str(tree), commit)
    path = tree / legacy.CHARACTERIZATION
    original = path.read_bytes()
    instrumented = original + b'\n' + TEMPLATE.read_bytes()
    try:
        path.write_bytes(instrumented)
        environment = verification_environment()
        environment.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
        environment['VIZIER_CARD_EMBEDDING_OUTPUT'] = str(output / 'card-graph.json')
        environment['CARGO_TARGET_DIR'] = str(output.parent / 'card-graph-target')
        with (output / 'card-graph.log').open('xb') as log:
            bounded_run(('cargo', 'test', '--locked', '-p', 'vizier-compliance', '--all-features', '--lib',
                         'characterization_tests::card_agent_card_embedding_probe', '--', '--exact'),
                        cwd=tree, env=environment, check=True, timeout=10800, stdout=log, stderr=subprocess.STDOUT)
    finally:
        if path.is_symlink() or path.read_bytes() != instrumented:
            raise ValueError('card graph diagnostic hook changed; retained: ' + str(tree))
        path.write_bytes(original)
        if legacy.git(tree, 'status', '--porcelain'):
            raise ValueError('card graph diagnostic changed source; retained: ' + str(tree))
        legacy.git(root, 'worktree', 'remove', str(tree))
        parent.rmdir()
    if (binding['template_sha256'] != legacy.digest(TEMPLATE.read_bytes())
            or binding['helper_sha256'] != legacy.digest(Path(__file__).read_bytes())):
        raise ValueError('card graph exporter changed during execution')
    artifact = output / 'card-graph.json'
    if artifact.is_symlink() or artifact.stat().st_size > 256 * 1024 * 1024:
        raise ValueError('invalid card graph export artifact')
    value = json.loads(artifact.read_bytes())
    if (set(value) != {'contract', 'kind', 'body_encoding', 'cases'} or value['contract'] != CONTRACT
            or value['kind'] != 'offline-evidence-only' or value['body_encoding'] != 'complete-rust-debug-not-a-portable-proof'
            or not isinstance(value['cases'], list) or len(value['cases']) != 24):
        raise ValueError('invalid card graph export contract')
    for case in value['cases']:
        validate_case(case)
    receipt = {'kind': 'offline-card-graph-export', 'binding': binding,
               'artifact': {'path': str(artifact), 'sha256': legacy.digest(artifact.read_bytes())}}
    with (output / 'receipt.json').open('xb') as file:
        file.write(legacy.encoded(receipt))
    return receipt
