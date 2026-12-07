"""Link sealed additive witnesses before deriving publication coverage.

This selects evidence obligations only. It does not mark a test passed or change
support status, candidate history, validation requirements or path grants.
"""
import argparse
import json
from pathlib import Path

import card_support
import card_agent_optimistic as staging
import card_agent_optimistic_scope as scope
from card_agent_case_evidence import parse_document
from mtg_compliance.check_format import deserialize_check
from mtg_compliance.corpus import _input_aliases
from mtg_compliance.syntax import Limits
from card_agent_process import bounded_run
from card_agent_resources import verification_environment


def regular(path):
    if path.is_symlink() or path.resolve() != path or not path.is_file():
        raise ValueError('scope evidence must use regular files without symlinks')


def link_witnesses(root, manifest):
    root = Path(root).resolve()
    amendment = manifest.get(scope.KEY)
    if not amendment:
        return []
    original = {key: value for key, value in manifest.items() if key != scope.KEY}
    if scope.check_additions(original, amendment['cases']) != amendment['paths']:
        raise ValueError('scope witness paths differ from sealed amendment')
    cards = {card['oracle_id']: (packet['job'], card) for packet in manifest['packets']
             for card in packet['job']['cards']}
    changes = {}
    for witness in amendment['cases']:
        job, card = cards[witness['oracle_id']]
        source = root / witness['path']; expected = source.with_suffix('.check')
        regular(source); regular(expected)
        document = parse_document(source.read_text(), 'input', str(source))
        deserialize_check(expected.read_bytes(), str(expected), Limits(), _input_aliases(document))
        if document.header['id'] != witness['case_id']:
            raise ValueError('added fixture identity differs from sealed obligation')
        shards = root / 'fixtures/card-support' / card_support.canonical_set_code(card['source']['set']) / 'cards'
        path = card_support.shard_path(card['oracle_id'], shards)
        if path.relative_to(root).as_posix() not in job['path_grant']['exact']:
            raise ValueError('scope witness support shard is outside original grant')
        regular(path)
        if path not in changes:
            before = json.loads(path.read_text())
            card_support.validate_record(before, path, shards)
            if before['oracle_id'] != card['oracle_id'] or before['name'] != card['name']:
                raise ValueError('scope witness support identity changed')
            changes[path] = (before, {**before, 'set_cases': list(before['set_cases'])})
        after = changes[path][1]
        if witness['case_id'] not in after['set_cases']:
            after['set_cases'].append(witness['case_id'])
    # Validate every witness before changing any shard.
    result = []
    for path, (before, after) in changes.items():
        if before != after:
            path.write_text(json.dumps(after, ensure_ascii=False, indent=2) + '\n')
        result.append({'path':path.relative_to(root).as_posix(),
                       'before':staging.digest(before),'after':staging.digest(after),
                       'set_cases':after['set_cases'], 'test_acceptance':False})
    return result


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', type=Path, required=True)
    parser.add_argument('--manifest-digest', required=True)
    parser.add_argument('--base')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args(arguments)
    if (args.base is None) != (args.report is None):
        parser.error('--base and --report must be supplied together')
    regular(args.manifest.resolve())
    manifest = json.loads(args.manifest.read_text())
    if staging.digest(manifest) != args.manifest_digest:
        raise ValueError('sealed normalization manifest changed')
    if args.base is not None and args.base != manifest['target']:
        raise ValueError('publication preparation base differs from the sealed manifest')
    print(json.dumps({'scope_evidence_links':link_witnesses(Path.cwd(),manifest)}), flush=True)
    if args.base is not None:
        from card_agent_publication_prepare import prepare
        print(json.dumps(prepare(Path.cwd(), args.base, args.report)), flush=True)
    else:
        bounded_run(('scripts/update-publication-artifacts.sh',), cwd=Path.cwd(),
                    env=verification_environment(), check=True, timeout=10800)


if __name__ == '__main__': main()
