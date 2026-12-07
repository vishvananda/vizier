"""Bounded generated-case inventory from one fresh accepted-base proof operation.

This is preparation data, not an admission receipt or permission to write.
The scheduler must reserve the exact cards and paths before a worker consumes
it, and ordinary execution and promotion still own verification credit.
"""

from pathlib import Path
import re
import sys

import card_class_cases as cases

MAX_CASES = 8
MAX_PROOFS = 16
MAX_TEXT_BYTES = 8 * 1024 * 1024
STEM = re.compile(r'[a-z0-9][a-z0-9.-]{0,199}')
FOUNDATION = re.compile(r'foundation\.[a-z0-9_.-]+')


def render(root: Path, cards: list[dict], decisions: dict[str, bool], *, refuse_invalid: bool = False) -> dict:
    """{set code: {Oracle ID: inventory}} for every admitted printing; each set renders its own cases.

    A card whose cases fail to render raises, so a writer stops on it. The driver's class sweep passes
    `refuse_invalid`: there that card alone is refused, in `decisions` too, with every printing of it, because
    one card must not stop every admission (2026-09-26, a non-ASCII name).
    """
    generated = {}
    text_bytes = 0
    index = None
    for card in cards:
        identity = card['oracle_id']
        if not decisions[identity]:
            continue
        code = card['set']
        try:
            index = cases.foundation_cases(root) if index is None else index
            files, rendered, coverage, listed = _card_files(root, code, card, index)
        except Exception as error:
            if not refuse_invalid:
                raise
            print(f"class generation refused {card.get('name', identity)}: {error}", file=sys.stderr)
            decisions[identity] = False
            for rows in generated.values():
                if identity in rows:
                    text_bytes -= sum(len(text.encode('utf-8')) for text in rows.pop(identity)['files'].values())
            continue
        text_bytes += sum(len(text.encode('utf-8')) for text in files.values())
        if text_bytes > MAX_TEXT_BYTES:
            raise ValueError('generated class text exceeds its byte bound')
        generated.setdefault(code, {})[identity] = {
            'set_code': code, 'case_ids': sorted(rendered),
            'foundation_cases': list(cases.proof_ids(coverage)), 'files': files,
            # Instances run from their templates; the card's support record lists them and no file is written.
            **({'instances': listed} if listed else {})}
    generated = {code: rows for code, rows in generated.items() if rows}
    validate(generated, cards, decisions)
    return generated


def _card_files(root: Path, code: str, card: dict, index: dict) -> tuple[dict[str, str], dict, object, dict]:
    coverage = cases.coverage(card, root / 'policy/proven-features.json')
    rendered = cases.cases(root, code, card, index)
    if coverage is None or not rendered or len(rendered) > MAX_CASES:
        raise ValueError('admitted class lost its complete template coverage')
    listed = cases.instances(root, code, card, rendered, index)
    files = {}
    for case_id, (stem, mtg, check) in sorted(rendered.items()):
        if case_id in listed:
            continue
        for suffix, text in (('mtg', mtg), ('check', check)):
            path = f'compliance/cases/sets/{code}/{stem}.{suffix}'
            if path in files:
                raise ValueError('class templates name a duplicate output path')
            files[path] = text
    return files, rendered, coverage, listed


def validate(generated: object, cards: list[dict], decisions: dict[str, bool]) -> None:
    expected = {(card['set'], card['oracle_id']) for card in cards if decisions[card['oracle_id']]}
    if (not isinstance(generated, dict) or any(not isinstance(rows, dict) for rows in generated.values())
            or {(code, identity) for code, rows in generated.items() for identity in rows} != expected):
        raise ValueError('generated classes do not match the fresh admission decisions')
    claimed = set()
    text_bytes = 0
    for code, rows in generated.items():
        for row in rows.values():
            _validate_card(row, code)
            text_bytes += sum(len(text.encode('utf-8')) for text in row['files'].values())
            if text_bytes > MAX_TEXT_BYTES:
                raise ValueError('generated class text exceeds its byte bound')
            if claimed.intersection(row['files']):
                raise ValueError('generated classes collide on a case output path')
            claimed.update(row['files'])


def _validate_card(row: object, code: str) -> None:
    if (not isinstance(row, dict)
            or set(row) - {'instances'} != {'set_code', 'case_ids', 'foundation_cases', 'files'}
            or row['set_code'] != code):
        raise ValueError('generated class has a mismatched set or shape')
    case_ids, proofs, files = row['case_ids'], row['foundation_cases'], row['files']
    listed = row.get('instances', {})
    if 'instances' in row and not listed:
        raise ValueError('generated class lists an empty instance map')
    validate_instances(listed, case_ids)
    if (not isinstance(case_ids, list) or not 1 <= len(case_ids) <= MAX_CASES
            or any(not isinstance(value, str) for value in case_ids)
            or case_ids != sorted(set(case_ids))
            or not isinstance(proofs, list) or not 1 <= len(proofs) <= MAX_PROOFS
            or any(not isinstance(value, str) or FOUNDATION.fullmatch(value) is None for value in proofs)
            or proofs != sorted(set(proofs))
            or not isinstance(files, dict) or len(files) != 2 * (len(case_ids) - len(listed))):
        raise ValueError('generated class needs bounded distinct cases, proofs and paired files')
    paths = case_paths(code, [case_id for case_id in case_ids if case_id not in listed])
    expected = set()
    for case_id, (source, check) in paths.items():
        expected.update((source, check))
        text = files.get(source)
        if (not isinstance(text, str) or re.findall(r'^id = "([^"]+)";$', text, re.M) != [case_id]):
            raise ValueError('generated case header differs from its declared identity')
    if (set(files) != expected or any(not isinstance(text, str) or not text.strip() for text in files.values())):
        raise ValueError('generated class files are empty or outside the exact paired paths')


def validate_instances(listed: object, case_ids: list[str]) -> None:
    """{case id: {template, bindings}}: the card's own cases mapped to foundation templates and bindings, each an
    integer or a value's spelling."""
    if (not isinstance(listed, dict)
            or any(case_id not in case_ids or not isinstance(value, dict)
                   or set(value) != {'template', 'bindings'}
                   or not isinstance(value['template'], str) or FOUNDATION.fullmatch(value['template']) is None
                   or not isinstance(value['bindings'], dict)
                   or any(not isinstance(name, str) or not (type(bound) is int or (isinstance(bound, str) and bound))
                          for name, bound in value['bindings'].items())
                   for case_id, value in listed.items())):
        raise ValueError('generated class instances differ from its cases or templates')


def case_paths(code: str, case_ids: list[str]) -> dict[str, tuple[str, str]]:
    """Exact generated filenames shared by inventories and assignment grants."""
    paths = {}
    prefix = f'set.{code}.'
    for case_id in case_ids:
        stem = case_id.removeprefix(prefix)
        if not case_id.startswith(prefix) or STEM.fullmatch(stem) is None or '..' in stem:
            raise ValueError('generated case identity is outside its set')
        path = f'compliance/cases/sets/{code}/{stem}'
        paths[case_id] = (path + '.mtg', path + '.check')
    return paths
