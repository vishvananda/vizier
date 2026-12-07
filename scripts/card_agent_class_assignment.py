"""Exact template obligations within the ordinary card-local packet contract.

An assignment retains output identities and hashes, never proof credit.
Execution must obtain fresh accepted-base admission before generating files.

A class packet spans sets, as a foundation packet does: each card carries its
own set (`card_agent_contract.card_set`), its cases render and promote there,
and the packet is named `class-TOKEN` whatever sets it touches. Until
2026-09-24 the sweep made one packet per set, `<set>-class-TOKEN`; 51 open
packets held 104 cards and 22 of them one card, and each packet costs an
editor run, a review, a worktree, a staging slot and an integration slot
however few cards it holds. Packets planned before then keep their ids and
validate unchanged: a one-set packet's grant and bounds are the same.
"""

import hashlib
from pathlib import Path
import re

import card_agent_contract as contract
import card_class_generation as generation

FIELD = 'template_generation'
CONTRACT = 'card-class-assignment-v1'
# A packet whose cards run template instances (design/compliance-templates.md): each card's row also maps its
# instance cases to their templates and bindings, which the card's support record lists instead of case files.
INSTANCE_CONTRACT = 'card-class-assignment-v2'
HASH = re.compile(r'[0-9a-f]{64}')
PREFIX = 'class-'
# The most cards the sweep puts in one class packet: the native class job's contract bound, and its set,
# foundation, result and grant bounds (card_agent_contract.CLASS_*). A campaign near the end of its card
# budget asks for smaller packets (`jobs`' `max_cards`).
CLASS_PACKET_CARDS = contract.CLASS_CARDS


def descriptor(generated: dict) -> dict:
    listed = any(row.get('instances') for row in generated.values())
    return {'contract': INSTANCE_CONTRACT if listed else CONTRACT, 'cards': {
        identity: {'case_ids': row['case_ids'], 'foundation_cases': row['foundation_cases'],
                   'files': {path: hashlib.sha256(text.encode('utf-8')).hexdigest()
                             for path, text in sorted(row['files'].items())},
                   **({'instances': {case_id: {'template': value['template'],
                                               'bindings': dict(sorted(value['bindings'].items()))}
                                     for case_id, value in sorted(row['instances'].items())}}
                      if row.get('instances') else {})}
        for identity, row in sorted(generated.items())}}


def path_grant(cards, generated):
    """Each card's case pair and support shard in its own set, each touched set's evidence, and the outputs."""
    from card_agent_contract import cards_by_set
    from card_agent_coordinator import parsed_path_grant

    regular = set()
    for code, members in cards_by_set({'cards': cards}).items():
        regular.update(parsed_path_grant(code, members)['exact'])
    for card in cards:
        # A card whose own case runs as a listed instance has no case pair to write.
        if card['case_id'] in ((generated.get(card['oracle_id']) or {}).get('instances') or {}):
            regular.difference_update({card['case_path'], str(Path(card['case_path']).with_suffix('.check'))})
    files = {path for row in generated.values() for path in row['files']}
    exact = sorted(regular | files)
    # Existing generated cases may already have the required bytes. Promotion
    # must change each pending support shard; content checks prove the cases.
    required = sorted(path for path in regular if path.startswith('fixtures/card-support/'))
    return {'exact': exact, 'required': required, 'max_changed_files': len(exact)}


def validate(job):
    """Require complete per-card ownership without expanding edit authority."""
    from card_agent_contract import card_set, validate_strings

    value = job[FIELD]
    if (job['job_kind'] != 'parsed-consumer' or job['route'] != 'A'
            or job['delivery_scope'] != 'card-local' or job['dependencies']
            or job['claims']['semantic'] or job['claims']['serialized_boundaries']
            or not isinstance(value, dict) or set(value) != {'contract', 'cards'}
            or value['contract'] not in (CONTRACT, INSTANCE_CONTRACT) or not isinstance(value['cards'], dict)
            or set(value['cards']) != {card['oracle_id'] for card in job['cards']}):
        raise ValueError('invalid card-local template assignment')
    seen, proofs = set(), set()
    if (value['contract'] == INSTANCE_CONTRACT) != any('instances' in row for row in value['cards'].values()):
        raise ValueError('template assignment contract differs from its instances')
    for card in job['cards']:
        row = value['cards'][card['oracle_id']]
        _card(row, card, card_set(card), validate_strings)
        if seen.intersection(row['case_ids']):
            raise ValueError('template cases need distinct card owners')
        seen.update(row['case_ids'])
        proofs.update(row['foundation_cases'])
    evidence = job['evidence']
    if (evidence['set_cases'] != sorted(seen) or evidence['foundation_cases'] != sorted(proofs)
            or len(seen) + len(proofs) > (contract.CLASS_RESULT_CASES if native(job) else contract.RESULT_CASES)
            or any(evidence[key] for key in ('compiler_tests', 'roundtrip_tests', 'runtime_tests',
                                            'performance_workloads'))
            or job['path_grant'] != path_grant(job['cards'], value['cards'])):
        raise ValueError('template evidence or path grant differs from exact generated obligations')


def _card(row, card, code, validate_strings):
    if (not isinstance(row, dict) or set(row) - {'instances'} != {'case_ids', 'foundation_cases', 'files'}
            or card['blockers']):
        raise ValueError('template card needs complete coverage and no compiler blockers')
    listed = row.get('instances', {})
    if 'instances' in row and not listed:
        raise ValueError('template card lists an empty instance map')
    generation.validate_instances(listed, row['case_ids'])
    validate_strings(row['case_ids'], 'template cases', minimum=1, maximum=generation.MAX_CASES)
    validate_strings(row['foundation_cases'], 'template proofs', minimum=1, maximum=generation.MAX_PROOFS)
    primary = card['case_id']
    if (row['case_ids'] != sorted(row['case_ids']) or primary not in row['case_ids']
            or any(case != primary and not case.startswith(primary + '.') for case in row['case_ids'])
            or row['foundation_cases'] != sorted(row['foundation_cases'])
            or any(generation.FOUNDATION.fullmatch(case) is None for case in row['foundation_cases'])):
        raise ValueError('template cases or foundations differ from their card owner')
    # The card's own case names its path whether it is written or, as a printed-face instance, expanded.
    paths = generation.case_paths(code, [case for case in row['case_ids'] if case not in listed])
    expected = {path for pair in paths.values() for path in pair}
    if (card['case_path'] != generation.case_paths(code, [primary])[primary][0] or not isinstance(row['files'], dict)
            or set(row['files']) != expected
            or any(not isinstance(digest, str) or HASH.fullmatch(digest) is None
                   for digest in row['files'].values())):
        raise ValueError('template assignment needs exact paired paths and SHA-256 contents')


def packet(base, cards, generated):
    """One class packet over `cards`, which may come from several sets; its id names no set."""
    from card_agent_contract import JOB_CONTRACT, card_set, parse_job
    from card_agent_store import canonical_digest

    value = {
        'contract': JOB_CONTRACT, 'schema_version': 1, 'job_id': '', 'base_ref': base,
        'set_code': card_set(cards[0]), 'job_kind': 'parsed-consumer', 'route': 'A', 'delivery_scope': 'card-local',
        'cards': cards, 'examples': [], 'capability_id': '',
        'contract_spec': 'Generate the exact admitted foundation templates for each assigned card. '
                         'Run ordinary card checks and promotion; uncovered behavior requires foundation work.',
        'claims': {'semantic': [], 'source_domains': [], 'serialized_boundaries': []},
        'path_grant': path_grant(cards, generated),
        'evidence': {'compiler_tests': [], 'roundtrip_tests': [], 'runtime_tests': [],
                     'performance_workloads': [],
                     'set_cases': sorted({case for row in generated.values() for case in row['case_ids']}),
                     'foundation_cases': sorted({case for row in generated.values()
                                                 for case in row['foundation_cases']})},
        'dependencies': [], FIELD: descriptor(generated),
    }
    token = canonical_digest(value)[:32]
    value['job_id'] = PREFIX + token
    value['capability_id'] = f'class.{token}'
    value['claims']['source_domains'] = [f'compliance.class.{token}']
    return parse_job(value)


def promotions(job):
    validate(job)
    return [(card['oracle_id'], [*job[FIELD]['cards'][card['oracle_id']]['foundation_cases'],
                                *job[FIELD]['cards'][card['oracle_id']]['case_ids']])
            for card in job['cards']]


def native(job):
    """Generate the editor seed without a model.

    The packet review of a template packet never reaches the runner: it is the
    native check in card_agent_class_review. The profile test keeps a model
    review assignment, as retained before that check existed, on its own path.
    """
    import card_agent_migration_conversion as conversion
    return (FIELD in job and job.get('execution_profile') != 'opus-packet-review') or conversion.native(job)


def fits(cards, generated, max_cards=None):
    """Whether one class packet may hold `cards`, whose inventories are `generated`, within the native class
    job's bounds and at most `max_cards` cards, `CLASS_PACKET_CARDS` unless given."""
    cases = {case for row in generated.values() for case in row['case_ids']}
    proofs = {case for row in generated.values() for case in row['foundation_cases']}
    return (len(cards) <= min(max_cards or CLASS_PACKET_CARDS, contract.CLASS_CARDS)
            and len(cases) <= contract.CLASS_SET_CASES and len(proofs) <= contract.CLASS_FOUNDATION_CASES
            and len(cases) + len(proofs) <= contract.CLASS_RESULT_CASES
            and len(path_grant(cards, generated)['exact']) <= contract.CLASS_GRANT_PATHS)


def _collector(number):
    """A collector number's order: its leading digits as a number, then the whole text."""
    digits = re.match(r'[0-9]*', number or '').group()
    return (0, int(digits), number) if digits else (1, 0, number or '')


def _cases_only(card):
    """Whether the card's own paths stay inside the cases-only allowance; 2ED's evidence file does not."""
    from card_agent_contract import card_set
    from card_agent_coordinator import parsed_path_grant
    from card_agent_validation_publication import cases_only

    return cases_only(parsed_path_grant(card_set(card), [card])['exact'])


def jobs(base, frames, generated, max_cards=None):
    """Class packets over the admitted printings `generated` ({set: {Oracle ID: inventory}}) of `frames`.

    Each Oracle card is planned once, under its canonical set: the earliest-released set that admitted it
    (`card_agent_optimistic_capability.release_order`), which is the printing publication keeps and the one
    the model packets use. The printings are taken in set-code then collector-number order, and each packet
    fills with the next until one more card would pass a bound (`fits`), so the same admitted printings
    always make the same packets and ids. A card whose evidence file lies outside the cases-only allowance
    starts a packet of its own kind, so it never sends the others to a model integration.

    `max_cards` is the card budget of the plan these packets are for; no packet is larger, so a campaign
    with fewer cards left than a full packet still admits its last cards rather than stranding them.
    """
    from card_agent_coordinator import card_packet
    from card_agent_optimistic_capability import release_order

    canonical = {}
    for code in release_order(frames):
        for identity in sorted((generated.get(code) or {})):
            canonical.setdefault(identity, code)
    printings = sorted((code, _collector(frames[code]['sources'][identity].get('collector_number')), identity)
                       for identity, code in canonical.items())
    limit = min(CLASS_PACKET_CARDS, max_cards or CLASS_PACKET_CARDS)
    result, current, rows = [], [], {}
    for code, _, identity in printings:
        card = card_packet(code, frames[code]['audited'][identity], frames[code]['sources'][identity])
        row = generated[code][identity]
        if current and (not fits([*current, card], {**rows, identity: row}, limit)
                        or _cases_only(current[0]) != _cases_only(card)):
            result.append(packet(base, current, rows))
            current, rows = [], {}
        current.append(card)
        rows[identity] = row
    if current:
        result.append(packet(base, current, rows))
    return result


def check_files(root, job):
    """Each assigned output in a worktree is its assigned bytes, or what the tree's own templates make of it.

    A template change on a later base (the trimmed combat templates, 2026-09-24) leaves an admitted packet's
    cases stale; `card_class_cases.refresh` rewrites them from the current template under the same identity.
    On a merged tree the refreshed bytes must pass here too, or no tree satisfies both this check and the
    committed-cases test (batch 0c44f207). Anything else still differs from the assignment.
    """
    from card_agent_draft import read_bounded, safe_file

    validate(job)
    refreshed = None
    for row in job[FIELD]['cards'].values():
        for relative, expected in row['files'].items():
            actual = read_bounded(safe_file(root, relative))
            if hashlib.sha256(actual).hexdigest() == expected:
                continue
            if refreshed is None:
                try:
                    refreshed = regenerated(root, job)
                except (OSError, KeyError, ValueError):
                    refreshed = {}   # nothing regenerates here, so only the assigned bytes pass
            if refreshed.get(relative) != actual:
                raise ValueError('generated template differs from the assigned content: ' + relative)
    for relative, expected in instance_records(job).items():
        listed = _listed(read_bounded(safe_file(root, relative)), expected)
        if listed != expected and listed != _rederived(root, job, relative, expected):
            raise ValueError('support record instances differ from the assigned instances: ' + relative)


def instance_records(job):
    """{support record path: {case id: {template, bindings}}} for each card the assignment gives instances."""
    import card_support
    from pathlib import Path
    from card_agent_contract import card_set

    result = {}
    for card in job['cards']:
        listed = job[FIELD]['cards'][card['oracle_id']].get('instances')
        if listed:
            cards = Path('fixtures/card-support') / card_set(card) / 'cards'
            result[card_support.shard_path(card['oracle_id'], cards).as_posix()] = listed
    return result


def _listed(source, expected):
    """The record's instances for the assigned case ids, as {case id: {template, bindings}}."""
    import json

    record = json.loads(source)
    values = {value['case_id']: {'template': value['template'], 'bindings': value['bindings']}
              for value in record.get('instances', []) if isinstance(value, dict) and 'case_id' in value}
    return {case_id: values.get(case_id) for case_id in expected}


def _rederived(root, job, relative, expected):
    """What the tree's own templates bind for the record's card, as `refresh` would list it; None without one."""
    import json
    from pathlib import Path

    import card_class_cases as classes
    import card_set

    try:
        code = Path(relative).parts[2]
        identity = Path(relative).stem
        source = card_set.set_context(code, Path(root)).candidates.read_text(encoding='utf-8')
        card = next((value for value in (json.loads(line) for line in source.splitlines() if line.strip())
                     if value['oracle_id'] == identity), None)
        derived = classes.instances(Path(root), code, card) if card else {}
    except (OSError, KeyError, ValueError):
        return None
    return {case_id: derived.get(case_id) for case_id in expected}


def regenerated(root, job):
    """{path: bytes} the tree's current templates generate for the assigned cards, as `refresh` writes them."""
    import json
    from pathlib import Path

    import card_class_cases as classes
    import card_set

    root = Path(root)
    result = {}
    for identity, row in job[FIELD]['cards'].items():
        for code in sorted({Path(relative).parts[3] for relative in row['files']}):
            source = card_set.set_context(code, root).candidates.read_text(encoding='utf-8')
            card = next((value for value in (json.loads(line) for line in source.splitlines() if line.strip())
                         if value['oracle_id'] == identity), None)
            for stem, mtg, check in ((classes.cases(root, code, card) if card else None) or {}).values():
                base = f'compliance/cases/sets/{code}/{stem}'
                result[base + '.mtg'] = mtg.encode('utf-8')
                result[base + '.check'] = check.encode('utf-8')
    return result


def check_contents(job, read):
    """Compare every assigned output with its hash; `read` supplies a path's bytes.

    A worktree supplies them in the editor and its audits, Git objects in the
    native packet review and the handoff.
    """
    validate(job)
    for row in job[FIELD]['cards'].values():
        for relative, expected in row['files'].items():
            actual = hashlib.sha256(read(relative)).hexdigest()
            if actual != expected:
                raise ValueError('generated template differs from the assigned content: ' + relative)
    for relative, expected in instance_records(job).items():
        if _listed(read(relative), expected) != expected:
            raise ValueError('support record instances differ from the assigned instances: ' + relative)


def generated_paths(job):
    return sorted(path for row in job[FIELD]['cards'].values() for path in row['files'])
