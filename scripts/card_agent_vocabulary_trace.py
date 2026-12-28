"""Offline constrained payload-equivalence development, never live acceptance.

The supported subset requires byte-identical events and all state payloads.
Only exact catalog/ruleset headers and their independently replayed derived hashes
may differ. Semantic ID remapping is deliberately unsupported.
"""
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess
import tempfile

import card_agent_characterization as legacy
import card_agent_vocabulary_diagnostic as vocabulary
from card_agent_process import bounded_run
from card_agent_resources import verification_environment

TEMPLATE = Path(__file__).with_name('card-agent-vocabulary-trace-probe.rs')
CONTRACT = 'card-vocabulary-offline-trace-v1'


def _varint(data, offset):
    value = 0
    for shift in range(0, 70, 7):
        if offset >= len(data):
            raise ValueError('truncated protobuf varint')
        byte = data[offset]
        offset += 1
        if shift == 63 and byte > 1:
            raise ValueError('oversized protobuf varint')
        value |= (byte & 127) << shift
        if byte < 128:
            if shift and byte == 0:
                raise ValueError('noncanonical protobuf varint')
            return value, offset
    raise ValueError('oversized protobuf varint')


def fields(data):
    """Split a single message without interpreting or dropping unknown fields."""
    if len(data) > 64 * 1024 * 1024:
        raise ValueError('oversized offline payload')
    output, offset = [], 0
    while offset < len(data):
        tag, offset = _varint(data, offset)
        number, wire = tag >> 3, tag & 7
        if number == 0 or number > (1 << 29) - 1:
            raise ValueError('invalid protobuf tag')
        start = offset
        if wire == 0:
            _, offset = _varint(data, offset)
        elif wire in (1, 5):
            offset += 8 if wire == 1 else 4
        elif wire == 2:
            length, offset = _varint(data, offset)
            start = offset
            offset += length
        else:
            raise ValueError('unsupported protobuf wire type')
        if offset > len(data):
            raise ValueError('truncated protobuf payload')
        output.append((number, wire, data[start:offset]))
    return output


def one(items, number):
    matches = [payload for field, wire, payload in items if field == number and wire == 2]
    if len(matches) != 1 or sum(field == number for field, _, _ in items) != 1:
        raise ValueError('missing, duplicate or mistyped required protobuf field')
    return matches[0]


def without(items, *numbers):
    return [item for item in items if item[0] not in numbers]


def hash_bytes(value):
    items = fields(value)
    if len(items) != 1 or items[0][:2] != (1, 2) or len(items[0][2]) != 32:
        raise ValueError('noncanonical Hash256 wrapper')
    return items[0][2].hex()


def check_header(old, new, old_vocab, new_vocab):
    before, after = fields(old), fields(new)
    for number, key in ((4, 'ruleset_hash'), (5, 'cardpack_hash')):
        if (hash_bytes(one(before, number)) != old_vocab[key]
                or hash_bytes(one(after, number)) != new_vocab[key]):
            raise ValueError('header differs from exact compiled vocabulary export')
    if without(before, 4, 5) != without(after, 4, 5):
        raise ValueError('non-catalog header field changed')


def check_snapshot(old, new, old_vocab, new_vocab, old_hash, new_hash, old_chain, new_chain, schema=None, id_maps=None):
    before, after = fields(old), fields(new)
    check_header(one(before, 1), one(after, 1), old_vocab, new_vocab)
    if (hash_bytes(one(before, 23)) != old_hash or hash_bytes(one(after, 23)) != new_hash):
        raise ValueError('snapshot differs from independently replayed state hash')
    if (hash_bytes(one(before, 21)) != old_chain or hash_bytes(one(after, 21)) != new_chain):
        raise ValueError('snapshot differs from independently replayed event chain')
    # Every arena, authoritative record and unknown field remains exact.
    if id_maps is not None:
        mapped_payload(without(before, 1, 21, 23), without(after, 1, 21, 23),
                       'vizier.mtg.v2.MagicStateSnapshot', schema, id_maps)
    elif without(before, 1, 21, 23) != without(after, 1, 21, 23):
        raise ValueError('authoritative state payload changed; mapping unsupported: ' +
                         first_difference(without(before, 1, 21, 23), without(after, 1, 21, 23),
                                          'vizier.mtg.v2.MagicStateSnapshot', schema or {}, 'snapshot'))


def check_batch(old, new, old_chain, new_chain, schema=None, id_maps=None):
    before, after = fields(old), fields(new)
    old_hash, new_hash = hash_bytes(one(before, 5)), hash_bytes(one(after, 5))
    if hash_bytes(one(before, 4)) != old_chain or hash_bytes(one(after, 4)) != new_chain:
        raise ValueError('batch chain differs from independently replayed chain')
    if id_maps is not None:
        mapped_payload(without(before, 4, 5), without(after, 4, 5),
                       'vizier.mtg.v2.CommittedBatch', schema, id_maps)
    elif without(before, 4, 5) != without(after, 4, 5):
        detail = first_difference(without(before, 4, 5), without(after, 4, 5),
                                  'vizier.mtg.v2.CommittedBatch', schema or {})
        raise ValueError('event payload or command metadata changed; mapping unsupported: ' + detail)
    return old_hash, new_hash


def mapped_payload(before, after, message, schema, id_maps):
    # Explicit offline proposal only; this does not change v1 acceptance.
    from card_agent_vocabulary_wire import compare_payload
    def varint(value):
        out = bytearray()
        while value > 127:
            out.append((value & 127) | 128)
            value >>= 7
        out.append(value)
        return bytes(out)
    def encode(items):
        return b''.join(varint(number * 8 + wire) + (varint(len(data)) if wire == 2 else b'') + data
                        for number, wire, data in items)
    return compare_payload(encode(before), encode(after), message, schema, id_maps)


def first_difference(before, after, message, schema, path='batch'):
    """Locate an unequal payload leaf; does not transform any wire value."""
    if len(before) != len(after):
        return path + ': field count differs'
    metadata = {field['number']: field for field in schema.get(message, [])}
    occurrences = {}
    for old, new in zip(before, after, strict=True):
        number, wire, payload = old
        occurrence = occurrences.get(number, 0)
        occurrences[number] = occurrence + 1
        info = metadata.get(number, {})
        child = path + '.' + info.get('name', str(number)) + '[' + str(occurrence) + ']'
        if old[:2] != new[:2]:
            return child + ': field tag differs'
        if payload != new[2]:
            if wire == 2 and info.get('message'):
                return first_difference(fields(payload), fields(new[2]), info['message'], schema, child)
            if wire == 0:
                return child + ': ' + str(_varint(payload, 0)[0]) + ' -> ' + str(_varint(new[2], 0)[0])
            return child + ': payload bytes differ'
    return path + ': encoding differs'


@contextmanager
def diagnostic_tree(root, commit, output):
    parent = Path(tempfile.mkdtemp(prefix='offline-trace-', dir=output))
    tree = parent / 'worktree'
    legacy.git(root, 'worktree', 'add', '--detach', str(tree), commit)
    path = tree / legacy.CHARACTERIZATION
    original = path.read_bytes()
    instrumented = original + b'\n' + TEMPLATE.read_bytes()
    try:
        path.write_bytes(instrumented)
        yield tree
    finally:
        if path.is_symlink() or path.read_bytes() != instrumented:
            raise ValueError('offline trace module changed; retained: ' + str(tree))
        path.write_bytes(original)
        if legacy.git(tree, 'status', '--porcelain'):
            raise ValueError('offline trace source changed; retained: ' + str(tree))
        legacy.git(root, 'worktree', 'remove', str(tree))
        parent.rmdir()


def export(root, output, *, commit):
    """Export one immutable tree into a new isolated directory; no DB argument."""
    root, output = Path(root).resolve(), Path(output).resolve()
    if len(commit) != 40 or legacy.git(root, 'rev-parse', commit + '^{commit}') != commit:
        raise ValueError('offline trace requires exact commit')
    output.mkdir(parents=True, exist_ok=False)
    binding = {'commit': commit, 'tree': legacy.git(root, 'rev-parse', commit + '^{tree}'),
               'template_sha256': legacy.digest(TEMPLATE.read_bytes()),
               'helper_sha256': legacy.digest(Path(__file__).read_bytes()),
               'protected_sources': legacy.git(root, 'ls-tree', '-r', commit, '--',
                   'crates/vizier-core/src', 'crates/vizier-magic-state/src/state',
                   'crates/vizier-magic-wire', 'crates/vizier-protocol',
                   legacy.CHARACTERIZATION, 'Cargo.lock', 'Cargo.toml')}
    (output / 'baseline.json').write_bytes(legacy.blob(root, commit, legacy.BASELINE))
    (output / 'binding.json').write_bytes(legacy.encoded(binding))
    environment = verification_environment()
    environment.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
    environment['VIZIER_CARD_VOCABULARY_TRACE_OUTPUT'] = str(output)
    environment['CARGO_TARGET_DIR'] = str(output.parent / 'offline-trace-target')
    with diagnostic_tree(root, commit, output) as tree:
        with (output / 'trace.log').open('xb') as log:
            bounded_run(('cargo', 'test', '--locked', '-p', 'vizier-compliance', '--all-features',
                         '--lib', 'characterization_tests::card_agent_vocabulary_trace_probe', '--', '--exact'),
                        cwd=tree, env=environment, check=True, timeout=10800,
                        stdout=log, stderr=subprocess.STDOUT)
    if legacy.digest(TEMPLATE.read_bytes()) != binding['template_sha256'] or legacy.digest(Path(__file__).read_bytes()) != binding['helper_sha256']:
        raise ValueError('offline trace tooling changed during export')
    receipt = {'binding': binding, 'artifacts': {path.name: legacy.digest(path.read_bytes())
                for path in output.iterdir() if path.is_file() and path.suffix in {'.bin', '.json'}}}
    with (output / 'export-receipt.json').open('xb') as file:
        file.write(legacy.encoded(receipt))
    return receipt


def compare(base_dir, source_dir, base_vocabulary, source_vocabulary, *, id_maps_by_case=None):
    """Check a constrained subset offline; this cannot mint a refresh receipt."""
    base_dir, source_dir = Path(base_dir), Path(source_dir)
    receipts = [json.loads((directory / 'export-receipt.json').read_bytes()) for directory in (base_dir, source_dir)]
    for directory, receipt in zip((base_dir, source_dir), receipts, strict=True):
        for name, checksum in receipt['artifacts'].items():
            path = directory / name
            if Path(name).name != name or path.is_symlink() or legacy.digest(path.read_bytes()) != checksum:
                raise ValueError('offline trace artifact changed')
    for field in ('protected_sources', 'template_sha256', 'helper_sha256'):
        if receipts[0]['binding'][field] != receipts[1]['binding'][field]:
            raise ValueError('offline trace protected source or exporter changed')
    delta = vocabulary.compare(base_vocabulary, source_vocabulary)
    for case in delta['cases']:
        if (case['semantics']['removed'] or case['semantics']['changed']
                or any(case['natives'].values())
                or case['ruleset_version']['before'] != case['ruleset_version']['after']
                or case['capabilities']['before'] != case['capabilities']['after']):
            raise ValueError('catalog vocabulary is not a strictly additive unchanged-native transition')
    if (base_dir / 'wire-schema.json').read_bytes() != (source_dir / 'wire-schema.json').read_bytes():
        raise ValueError('offline trace wire schemas changed')
    schema = {message['name']: message['fields'] for message in json.loads((base_dir / 'wire-schema.json').read_bytes())}
    indexes = [json.loads((directory / 'trace-index.json').read_bytes()) for directory in (base_dir, source_dir)]
    for index in indexes:
        if index.get('contract') != CONTRACT or len(index['cases']) != 24:
            raise ValueError('unexpected offline trace contract')
    baseline = legacy.baseline_value((base_dir / 'baseline.json').read_bytes())
    for expected, observed in zip(baseline['cases'], indexes[0]['cases'], strict=True):
        if {key: observed.get(key) for key in legacy.CASE_KEYS} != expected:
            raise ValueError('base trace does not reproduce retained production baseline')
    for index, receipt in zip(indexes, receipts, strict=True):
        for case in index['cases']:
            names = [case['replay'], case['initial_snapshot'], *(value['snapshot'] for value in case['boundaries'])]
            if any(Path(name).name != name or name not in receipt['artifacts'] for name in names):
                raise ValueError('trace index references an unretained artifact')
    old_vocab = {case['case']: case for case in base_vocabulary['cases']}
    new_vocab = {case['case']: case for case in source_vocabulary['cases']}
    if id_maps_by_case is not None and set(id_maps_by_case) != {case['case'] for case in indexes[0]['cases']}:
        raise ValueError('typed mapping case inventory differs')
    for before, after in zip(indexes[0]['cases'], indexes[1]['cases'], strict=True):
        for field in ('case', 'card', 'cluster', 'command_trace_hash'):
            if before[field] != after[field]:
                raise ValueError('offline trace differs in ' + field + ': ' + before['case'])
        case = before['case']
        id_maps = None if id_maps_by_case is None else id_maps_by_case[case]
        old_replay = fields((base_dir / before['replay']).read_bytes())
        new_replay = fields((source_dir / after['replay']).read_bytes())
        check_header(one(old_replay, 1), one(new_replay, 1), old_vocab[case], new_vocab[case])
        check_snapshot(one(old_replay, 2), one(new_replay, 2), old_vocab[case], new_vocab[case],
                       before['initial_state_hash'], after['initial_state_hash'],
                       before['initial_event_chain_hash'], after['initial_event_chain_hash'], schema, id_maps)
        old_footer, new_footer = fields(one(old_replay, 4)), fields(one(new_replay, 4))
        for values, index in ((old_footer, before), (new_footer, after)):
            if hash_bytes(one(values, 3)) != index['event_chain_hash'] or hash_bytes(one(values, 4)) != index['state_hash']:
                raise ValueError('replay footer differs from production replay')
        if without(old_footer, 3, 4) != without(new_footer, 3, 4) or without(old_replay, 1, 2, 3, 4) != without(new_replay, 1, 2, 3, 4):
            raise ValueError('replay metadata changed')
        old_batches = [data for field, _, data in old_replay if field == 3]
        new_batches = [data for field, _, data in new_replay if field == 3]
        if len(old_batches) != len(new_batches) or len(old_batches) != len(before['boundaries']) or len(new_batches) != len(after['boundaries']):
            raise ValueError('offline trace boundary count changed')
        for old, new, old_boundary, new_boundary in zip(old_batches, new_batches, before['boundaries'], after['boundaries'], strict=True):
            old_hash, new_hash = check_batch(old, new, old_boundary['event_chain_hash'], new_boundary['event_chain_hash'], schema, id_maps)
            if old_hash != old_boundary['state_hash'] or new_hash != new_boundary['state_hash']:
                raise ValueError('batch hash differs from original production replay')
            check_snapshot((base_dir / old_boundary['snapshot']).read_bytes(),
                           (source_dir / new_boundary['snapshot']).read_bytes(),
                           old_vocab[case], new_vocab[case], old_hash, new_hash,
                           old_boundary['event_chain_hash'], new_boundary['event_chain_hash'], schema, id_maps)
    return {'kind': 'offline-constrained-check-only', 'case_count': 24,
            'payload_remapping_authorized': False, 'typed_maps_used': id_maps_by_case is not None,
            'limitations': ['old-catalog execution leg still required',
                            'compiled content embedding still required',
                            'no live authority adapter or acceptance']}
