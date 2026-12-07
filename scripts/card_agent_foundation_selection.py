"""Select per-card proof links without granting edits or claiming test success."""

import json
from pathlib import Path
import tempfile

import card_support
from card_agent_case_evidence import parse_document
from card_agent_foundation_evidence import validate_cases


def select(root, job, arguments):
    if len(arguments) < 2:
        raise ValueError('foundation-cases requires ORACLE_ID CASE_ID [CASE_ID...]')
    oracle, *cases = arguments
    cases = sorted(validate_cases(cases, oracle))
    cards = [card for card in job['cards'] if card['oracle_id'] == oracle]
    if job['job_kind'] == 'investigation' or len(cards) != 1:
        raise ValueError('foundation-cases requires an assigned implementation card')
    root = Path(root).resolve()
    code = card_support.canonical_set_code(cards[0]['source']['set'])   # the card's own set
    cards_root = root/'fixtures/card-support'/code/'cards'
    path = card_support.shard_path(oracle,cards_root)
    relative = path.relative_to(root).as_posix()
    if relative not in job.get('allowed_paths',[]) or relative not in job['path_grant']['exact']:
        raise ValueError('assigned support shard is outside the exact grant')
    if path.is_symlink() or path.resolve() != path:
        raise ValueError('assigned support shard must not follow symlinks')
    record = json.loads(path.read_text())
    card_support.validate_record(record,path,cards_root)
    if record['oracle_id'] != oracle or record['name'] != cards[0]['name']:
        raise ValueError('support shard identity differs from the assigned card')
    found = set()
    for source in sorted((root/'compliance/cases/foundation').rglob('*.mtg')):
        if source.is_symlink() or source.resolve() != source:
            continue
        with source.open() as stream:
            header = stream.read(8192)
        if not any(f'"{case}"' in header for case in cases):
            continue
        document = parse_document(source.read_text(),'input',str(source))
        identity = document.header['id']
        if identity not in cases:
            continue
        expected = source.with_suffix('.check')
        if not expected.is_file() or expected.is_symlink() or expected.resolve() != expected:
            raise ValueError(f'{identity}: existing proof requires a regular .check pair')
        if identity in found:
            raise ValueError(f'{identity}: foundation case ID is duplicated')
        found.add(identity)
    if found != set(cases):
        raise ValueError('foundation cases are missing from the existing corpus: '+', '.join(sorted(set(cases)-found)))
    record['foundation_cases'] = cases
    with tempfile.NamedTemporaryFile(mode='w',dir=path.parent,prefix=path.name+'.',suffix='.tmp',delete=False) as out:
        temporary = Path(out.name)
        try:
            json.dump(record,out,ensure_ascii=False,indent=2)
            out.write('\n')
            out.flush()
            temporary.replace(path)
        finally:
            temporary.unlink(missing_ok=True)
    return {'oracle_id':oracle,'foundation_cases':cases,'verification':'unverified; run check'}
