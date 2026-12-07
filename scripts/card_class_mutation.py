"""Mutation check for class templates: remove the keyword from the generic subject and the case must fail.

A class template proves a keyword on every real card substituted for its generic subject only if the case
depends on that keyword. A case that still passes once the generic subject loses the keyword proves nothing
about it: the scenario was decided by something else, as the flying case attacked by Wall of Air was decided
by an illegal attack. So each template is executed twice through the ordinary runner in a disposable copy of
the prepared corpus: as written, where it must pass, and as a mutant whose subject no longer prints the keyword,
where it must fail. A mutant parses before it runs, so a rejected input means the scripted play no longer
matches the game: the Rampage case orders two Rampage triggers, and without the keyword there is one. An
unsupported mutant, a fault or a timeout kills nothing.

A shape template's mutant loses the shape's ability instead (`card_class_shapes`), or only the option named
by its registry row when the case proves a restriction rather than the effect: the once-each-turn case must
pass as written and fail once the generic subject may activate freely. A spell cannot lose its only ability
and stay a spell the engine can cast, so a spell shape names an inert effect its mutant prints in the
ability's place; the cast then has no target for the play the case scripts, or resolves and changes nothing.

The same run proves the registry's compatibility claims. A template's `compatible_keywords` say which other
keywords cannot decide its case, so a card printing them may take the subject's place; that was a declaration
until the reach template, which asserted its 0/20 flyer's survival, admitted a deathtouch reacher (2X2 Deadly
Recluse, 2026-09-24) and failed on every retry. Each claim is now executed: the template runs with the claimed
keyword added to its generic subject and must pass as written. An excluded keyword needs no run. The run can
also execute generated set cases (a family foundation's exemplars in its template's place) as pending cases;
they must pass. Nothing is written to the source tree.

**Pairs** (design/card-template-composition.md). A card composed of several units (keywords and shapes) is
admitted when every template of each unit is compatible with each other unit on the card. A keyword guest on a
keyword host is the list above. Every other pair is executed from demand, twice: the host template with the
guest added to its generic subject must pass (`foundation.class_compatibility.<case>_with_<guest>`), and its
composed mutant, the host's subject without its own unit and with the guest, must fail
(`foundation.class_mutation.<case>_without_<own>_with_<guest>`): the guest alone must not produce the outcome
the host asserts. A keyword guest is added as `with_keyword` adds one; a shape guest's statement is copied from
its own effect template (`with_ability`). The guest is appended after the host's statements, so the host's
`ability printed N` still addresses the host's ability. A triggered guest fires in the host's run whenever the
host's scenario makes its event happen; two triggered shapes waiting for one event have no pair (`one_event`),
because no template orders them on the stack.
"""
from __future__ import annotations

from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MUTANTS = 'cases/foundation/99-class-mutations'
COMPATIBILITIES = 'cases/foundation/99-class-compatibilities'
# The adapter reached a legal or an illegal outcome, or rejected play the mutant's own game did not offer.
EXECUTED = (0, 1, 2)


@dataclass(frozen=True)
class Template:
    keyword: str            # the printed keyword, or the shape name
    case_id: str
    subject: str
    ability: str | None = None   # a shape's local operation: the mutant loses this ability...
    option: str | None = None    # ...or only this option of it
    inert: str | None = None     # ...or prints this statement in its place (a spell keeps an effect)

    def removed(self) -> str:
        """What the mutant lacks, for its identity."""
        return self.option or self.ability or self.keyword


@dataclass(frozen=True)
class Compatibility:
    """One registry claim: `template` still passes with `keyword` printed on its generic subject."""
    template: Template
    keyword: str

    def case_id(self) -> str:
        return compatibility_id(self.template.case_id, self.keyword)


def keyword_token(keyword: str) -> str:
    """The case language's spelling of a printed keyword (`first strike` is `first_strike`)."""
    return keyword.lower().replace(' ', '_')


@dataclass(frozen=True)
class Pair:
    """One pair a composed card needs: `host`, a template of one of its units, with `guest`, another unit.

    A shape guest names the template its statement is copied from (`guest_template`: its effect row, of the
    card's variant); a keyword guest has none.
    """
    host: Template
    guest: str                               # a printed keyword or a shape name
    guest_template: Template | None = None
    variant: str | None = None

    def token(self) -> str:
        return keyword_token(self.guest).replace('-', '_') + (f'_{self.variant}' if self.variant else '')

    def case_id(self) -> str:
        """The run that must pass: the host with the guest."""
        return 'foundation.class_compatibility.' + self.host.case_id.split('.')[-1] + '_with_' + self.token()

    def mutant_id(self) -> str:
        """The run that must fail: the host without its own unit, with the guest."""
        return mutant_id(self.host.case_id, self.host.removed()) + '_with_' + self.token()


def mutant_id(case_id: str, keyword: str) -> str:
    return 'foundation.class_mutation.' + case_id.split('.')[-1] + '_without_' + keyword_token(keyword)


def compatibility_id(case_id: str, keyword: str) -> str:
    return 'foundation.class_compatibility.' + case_id.split('.')[-1] + '_with_' + keyword_token(keyword)


def _definition(text: str, subject: str) -> tuple[int, int]:
    start = re.search(r'^[ \t]*card @' + re.escape(subject) + r' \{', text, re.M)
    if start is None:
        raise ValueError(f'template defines no @{subject}')
    depth, index = 0, start.end() - 1
    while True:
        if index >= len(text):
            raise ValueError(f'unterminated definition of @{subject}')
        depth += {'{': 1, '}': -1}.get(text[index], 0)
        index += 1
        if depth == 0:
            return start.start(), index


# The entry kinds a shape's generic subject prints its ability as (`activated self_regenerate`, `trigger
# source_enters effect gain_life`, `spell deal_damage`, `static enters_tapped`, `mana add`).
ABILITY_KINDS = ('activated', 'trigger', 'spell', 'static', 'mana')


def _ability_span(block: str, ability: str) -> tuple[re.Match, int] | None:
    """The `KIND ABILITY ...` statement in a definition block, braces and all: its head and its end."""
    head = re.search(r'(?:^|(?<=[{;]))(?P<indent>[ \t]*)(?:' + '|'.join(ABILITY_KINDS) + ') ' + re.escape(ability) + r'\b', block, re.M)
    if head is None:
        return None
    index, depth = head.end(), 0
    while index < len(block):
        character = block[index]
        index += 1
        if character == '{':
            depth += 1
        elif character == '}':
            depth -= 1
            if depth == 0:
                break
        elif character == ';' and depth == 0:
            break
    else:
        raise ValueError(f'unterminated {ability} ability')
    return head, index


def _without_ability(block: str, ability: str, replacement: str = '') -> tuple[str, int]:
    """The definition block with its `KIND ABILITY ...` statement, braces and all, replaced by `replacement`."""
    span = _ability_span(block, ability)
    if span is None:
        return block, 0
    head, index = span
    tail = re.match(r'[ \t]*\n?', block[index:]).end()
    if replacement:
        return block[:head.end('indent')] + replacement + block[index:], 1
    return block[:head.start()] + block[index + tail:], 1


def ability_statement(text: str, subject: str, ability: str) -> str:
    """The statement a template's generic subject prints its shape's `ability` as, braces and all."""
    start, end = _definition(text, subject)
    span = _ability_span(text[start:end], ability)
    if span is None:
        raise ValueError(f'@{subject} prints no {ability}: the template does not exercise its shape')
    head, index = span
    return text[start:end][head.end('indent'):index]


def _appended(block: str, statement: str) -> str:
    """The definition block with `statement` after the subject's own abilities, so their printed positions stay."""
    abilities = re.search(r'\babilities \{', block)
    if abilities is None:
        return block[:-1].rstrip() + f'\n    abilities {{ {statement} }}\n  }}'
    index, depth = abilities.end() - 1, 0
    while index < len(block):
        depth += {'{': 1, '}': -1}.get(block[index], 0)
        if depth == 0:
            break
        index += 1
    else:
        raise ValueError('unterminated abilities block')
    inner = block[:index].rstrip()
    closing = block[index:]
    indent = re.match(r'[ \t]*', block[block.rfind('\n', 0, index) + 1:]).group(0)
    if '\n' in block[abilities.end():index]:
        return inner + '\n' + indent + '  ' + statement + '\n' + indent + closing
    return inner + ' ' + statement + ' ' + closing


def mutant(text: str, subject: str, keyword: str, case_id: str, ability: str | None = None,
           option: str | None = None, inert: str | None = None) -> str:
    """The template with its subject's `keyword`, or a shape's `ability` or one `option` of it, removed.

    With `inert`, the ability is replaced by that statement rather than removed.
    """
    from card_class_cases import header

    start, end = _definition(text, subject)
    if ability is None:
        token = re.escape(keyword_token(keyword))
        block, removed = re.subn(r'[ \t]*\b(?:keyword ' + token + r'|static ' + token + r'\b[^;{}]*);[ \t]*\n?', '',
                                 text[start:end])
        if not removed:
            raise ValueError(f'@{subject} prints no {keyword}: the template does not exercise its keyword')
    elif option is not None:
        definition = text[start:end]
        span = _ability_span(definition, ability)
        if span is None:
            raise ValueError(f'@{subject} does not print {ability}: the template does not exercise it')
        head, limit = span
        changed, removed = re.subn(r'[ \t]*\b' + re.escape(option) + r' = true;[ \t]*\n?', '',
                                  definition[head.start():limit])
        if removed != 1:
            raise ValueError(f'@{subject} does not print {ability} with {option}: the template does not exercise it')
        block = definition[:head.start()] + changed + definition[limit:]
    else:
        block, removed = _without_ability(text[start:end], ability, inert or '')
        if not removed:
            raise ValueError(f'@{subject} prints no {ability}: the template does not exercise its shape')
    block = re.sub(r'[ \t]*abilities \{\s*\}[ \t]*\n?', '', block)
    text = text[:start] + block + text[end:]
    text = header(text, 'id', json.dumps(case_id))
    text = header(text, 'case', json.dumps('Mutant: the generic subject of a class template without '
                                            + (option or ability or keyword)))
    _parse(text)
    return text


def prints(text: str, subject: str, keyword: str) -> bool:
    """Whether the template's generic subject prints `keyword` itself (the flying defender prints defender)."""
    start, end = _definition(text, subject)
    return re.search(r'\b(?:keyword|static) ' + re.escape(keyword_token(keyword)) + r'\b', text[start:end]) is not None


def with_keyword(text: str, subject: str, keyword: str, case_id: str) -> str:
    """The template with `keyword` added to its generic subject's abilities, as a card printing both would be.

    The subject must not print the keyword already: the template as written is then the claim's own proof.
    """
    from card_class_cases import header

    if prints(text, subject, keyword):
        raise ValueError(f'@{subject} already prints {keyword}: the template as written proves that claim')
    start, end = _definition(text, subject)
    text = text[:start] + _appended(text[start:end], f'keyword {keyword_token(keyword)};') + text[end:]
    text = header(text, 'id', json.dumps(case_id))
    text = header(text, 'case', json.dumps('Compatibility: the generic subject of a class template with ' + keyword))
    _parse(text)
    return text


def with_ability(text: str, subject: str, ability: str, statement: str, case_id: str, name: str) -> str:
    """The template with a shape guest's `statement` (printing `ability`) after its generic subject's abilities.

    `name` is the guest shape, for the case's description. The subject must not print the ability already.
    """
    from card_class_cases import header

    start, end = _definition(text, subject)
    if _ability_span(text[start:end], ability) is not None:
        raise ValueError(f'@{subject} already prints {ability}: a card prints one unit of a shape')
    text = text[:start] + _appended(text[start:end], statement) + text[end:]
    text = header(text, 'id', json.dumps(case_id))
    text = header(text, 'case', json.dumps('Compatibility: the generic subject of a class template with ' + name))
    _parse(text)
    return text


def _parse(text: str) -> None:
    """Refuse a mutant the case language cannot read; its rejection would kill nothing."""
    if str(ROOT / 'compliance/runner') not in sys.path:
        sys.path.insert(0, str(ROOT / 'compliance/runner'))
    from mtg_compliance.syntax import SyntaxFailure, parse_document
    try:
        parse_document(text, 'input')
    except SyntaxFailure as error:
        raise ValueError(f'class template mutant does not parse: {error}') from error


def templates(policy: Path | None = None, keywords=None) -> list[Template]:
    """Every registered template, or those serving `keywords` (or shape names), one per (case, keyword) pair."""
    import card_agent_proven_features as proven_features
    from card_class_shapes import SHAPES

    found, seen = [], set()
    for keyword, options in sorted(proven_features.substitutable(policy).items()):
        if keywords is not None and keyword not in keywords:
            continue
        for template in options:
            if (template.case_id, keyword) not in seen:
                seen.add((template.case_id, keyword))
                found.append(Template(keyword, template.case_id, template.subject))
    for name, options in sorted(proven_features.shape_templates(policy).items()):
        if keywords is not None and name not in keywords:
            continue
        shape = SHAPES.get(name)
        if shape is None:
            raise ValueError(f'the registry declares a shape {name} that card_class_shapes does not define')
        for template in options:
            found.append(Template(name, template.case_id, template.subject, shape.ability, template.mutation,
                                  shape.inert))
    return found


def compatibilities(policy: Path | None = None, keywords=None) -> list[Compatibility]:
    """Every compatibility claim the registry makes, one per (keyword template, compatible keyword).

    With `keywords`, the claims that touch them: each template serving one of them with each of its compatible
    keywords, and each other template with each of them it lists. That is what a family foundation for those
    keywords must prove, and what `card_class_cases.py mutations KEYWORD` runs. A shape template claims nothing.
    """
    import card_agent_proven_features as proven_features

    found, seen = [], set()
    for keyword, options in sorted(proven_features.substitutable(policy).items()):
        for template in options:
            for other in sorted(template.contract.compatible_keywords or ()):
                if (template.case_id, other) in seen:
                    continue
                if keywords is None or keyword in keywords or other in keywords:
                    seen.add((template.case_id, other))
                    found.append(Compatibility(Template(keyword, template.case_id, template.subject), other))
    return found


def named_pairs(policy: Path | None, host: str, guest: str) -> list[Pair]:
    """Each template of `host` (a keyword or a shape name) paired with `guest` (a keyword or a shape name, whose
    effect template supplies its statement); a review run, not a card's demand."""
    import card_agent_proven_features as proven_features
    from card_class_shapes import SHAPES

    hosts = templates(policy, {host})
    if not hosts:
        raise ValueError(f'no registered template serves {host}')
    if one_event(host, guest):
        raise ValueError(f'{host} and {guest} trigger on one event: no template orders them, so no pair runs')
    shaped = proven_features.shape_templates(policy).get(guest)
    if shaped is None:
        return [Pair(template, guest) for template in hosts]
    effect = next(row for row in shaped if row.mutation is None)
    return [Pair(template, guest, Template(guest, effect.case_id, effect.subject, SHAPES[guest].ability),
                 effect.variant) for template in hosts]


def one_event(host: str, guest: str) -> bool:
    """Whether `host` and `guest` (keywords or shape names) are two triggered shapes waiting for one event.

    Such a pair has no run: both triggers go on the stack together, and no template scripts their order, so the
    composed class refuses the card (`card_class_cases.read_units`) and a review run refuses the pair.
    """
    from card_class_shapes import SHAPES

    events = [getattr(SHAPES.get(name), 'event', None) for name in (host, guest)]
    return events[0] is not None and events[0] == events[1]


@dataclass(frozen=True)
class PairCase:
    """One synthesized pair run: where it goes in a prepared corpus, its texts, and whether it must pass."""
    directory: str       # relative to the corpus's compliance root
    stem: str
    mtg: str
    check: str
    must_pass: bool
    pair: Pair


def _with_guest(text: str, pair: Pair, case_id: str, statements: dict) -> str:
    if pair.guest_template is None:
        return with_keyword(text, pair.host.subject, pair.guest, case_id)
    return with_ability(text, pair.host.subject, pair.guest_template.ability, statements[pair.guest_template.case_id],
                        case_id, pair.guest)


def pair_cases(root: Path, pairs, index: dict | None = None) -> dict[str, PairCase]:
    """{case ID: its run} for both runs of each pair, deduplicated; the host's own check decides both.

    A host whose subject already prints a keyword guest (the flying defender prints defender) runs as written
    for the passing run, and its own mutant, which keeps the guest, is the composed mutant.
    """
    from card_class_cases import foundation_cases, header, template_text

    index = foundation_cases(root) if index is None else index
    found, statements = {}, {}
    for pair in pairs:
        if pair.case_id() in found:
            continue
        if one_event(pair.host.keyword, pair.guest):
            raise ValueError(f'{pair.host.case_id} with {pair.guest}: two triggers on one event have no pair run')
        missing = sorted({pair.host.case_id, *((pair.guest_template.case_id,) if pair.guest_template else ())}
                         - set(index))
        if missing:
            raise ValueError('class templates cite foundation cases that do not exist: ' + ', '.join(missing))
        guest = pair.guest_template
        if guest is not None and guest.case_id not in statements:
            statements[guest.case_id] = ability_statement(template_text(index[guest.case_id])[0],
                                                          guest.subject, guest.ability)
        text, check = template_text(index[pair.host.case_id])
        printed = guest is None and prints(text, pair.host.subject, pair.guest)
        identity = pair.case_id()
        passing = header(text, 'id', json.dumps(identity)) if printed else _with_guest(text, pair, identity, statements)
        identity_mutant = pair.mutant_id()
        base = mutant(text, pair.host.subject, pair.host.keyword, identity_mutant, pair.host.ability,
                      pair.host.option, pair.host.inert)
        composed = base if printed else _with_guest(base, pair, identity_mutant, statements)
        composed = header(composed, 'case', json.dumps(
            f'Composed mutant: the generic subject of a class template without {pair.host.removed()}, '
            f'with {pair.guest}'))
        found[identity] = PairCase(COMPATIBILITIES, identity.split('.')[-1], passing, check, True, pair)
        found[identity_mutant] = PairCase(MUTANTS, identity_mutant.split('.')[-1], composed, check, False, pair)
    return found


def pair_verdict(case: PairCase, row: dict) -> str | None:
    """None when the run is what its pair needs: the passing run passes, the composed mutant fails in play."""
    if case.must_pass:
        return None if row.get('passed') is True else '; '.join(map(str, row.get('failures') or ['failed']))
    if row.get('passed') is True:
        return f'the composed mutant still passes: {case.pair.guest} alone produces the outcome the host asserts'
    if row.get('result_code') not in EXECUTED:
        return f"the composed mutant did not run to an outcome (adapter category {row.get('result_code')})"
    return None


def case_timeout_seconds() -> int:
    """Use the card lane's liveness allowance, independently of its CPU budget."""
    value = os.environ.get('VIZIER_CARD_CASE_TIMEOUT_SECONDS') or '180'
    if not re.fullmatch(r'[1-9][0-9]*', value) or int(value) > 7200:
        raise ValueError('VIZIER_CARD_CASE_TIMEOUT_SECONDS must be from 1 through 7200')
    return int(value)


def execute(root: Path, adapter: Path, selected: list[Template], generated: dict | None = None,
            jobs: int = 2, pending=(), compatible: list[Compatibility] = (), pairs=()) -> dict:
    """Run templates, their mutants, compatibility claims and generated set cases in a disposable corpus.

    `generated` maps a set case ID to (set code, file stem, .mtg text, .check text). `pending` names set cases
    the source tree already holds but no index lists yet, such as a packet's own new cases. `compatible` names
    the claims to prove: each template runs again with the claimed keyword on its subject and must pass. `pairs`
    are composed cards' pairs (`Pair`): both runs of each. The result maps `templates`, `mutants`,
    `compatibilities`, `pairs` (both runs of each) and `generated` to {case ID: problem or None}, and `claims` to
    each compatibility case's (template case ID, keyword).
    """
    from card_class_cases import foundation_cases, template_text

    timeout = case_timeout_seconds()
    generated = generated or {}
    index = foundation_cases(root)
    missing = sorted(({template.case_id for template in selected} | {claim.template.case_id for claim in compatible})
                     - set(index))
    if missing:
        raise ValueError('class templates cite foundation cases that do not exist: ' + ', '.join(missing))
    synthesized = pair_cases(root, pairs, index)
    with tempfile.TemporaryDirectory(prefix='vizier-class-mutation-') as directory:
        output = Path(directory) / 'corpus'
        declared = [argument for case_id in sorted(set(pending)) for argument in ('--pending-set-case', case_id)]
        subprocess.run([sys.executable, str(ROOT / 'scripts/prepare-compliance-corpus.py'), '--source-root',
                        str(root), '--output-root', str(output), *declared], cwd=root, check=True, stdout=sys.stderr)
        corpus = output / 'compliance'
        mutants = {}
        (corpus / MUTANTS).mkdir(parents=True, exist_ok=True)
        for template in selected:
            identity = mutant_id(template.case_id, template.removed())
            path = index[template.case_id]
            stem = corpus / MUTANTS / identity.split('.')[-1]
            text, check = template_text(path)
            stem.with_suffix('.mtg').write_text(mutant(text, template.subject,
                                                       template.keyword, identity, template.ability,
                                                       template.option, template.inert), encoding='utf-8')
            stem.with_suffix('.check').write_text(check, encoding='utf-8')
            mutants[identity] = template
        claims, written = {}, {}
        (corpus / COMPATIBILITIES).mkdir(parents=True, exist_ok=True)
        for claim in compatible:
            identity = claim.case_id()
            path = index[claim.template.case_id]
            text, check = template_text(path)
            claims[identity] = (claim.template.case_id, claim.keyword)
            if prints(text, claim.template.subject, claim.keyword):
                # The subject prints the keyword itself, so the template as written is this claim's run.
                written[identity] = claim.template.case_id
                continue
            stem = corpus / COMPATIBILITIES / identity.split('.')[-1]
            stem.with_suffix('.mtg').write_text(with_keyword(text, claim.template.subject, claim.keyword, identity),
                                                encoding='utf-8')
            stem.with_suffix('.check').write_text(check, encoding='utf-8')
            written[identity] = identity
        for case in synthesized.values():
            (corpus / case.directory).mkdir(parents=True, exist_ok=True)
            (corpus / case.directory / f'{case.stem}.mtg').write_text(case.mtg, encoding='utf-8')
            (corpus / case.directory / f'{case.stem}.check').write_text(case.check, encoding='utf-8')
        for case_id, (code, stem, mtg, check) in generated.items():
            directory_path = corpus / 'cases/sets' / code
            directory_path.mkdir(parents=True, exist_ok=True)
            (directory_path / f'{stem}.mtg').write_text(mtg, encoding='utf-8')
            (directory_path / f'{stem}.check').write_text(check, encoding='utf-8')
        report = Path(directory) / 'report.json'
        command = [sys.executable, str(root / 'compliance/run.py'), '--root', str(corpus), *declared]
        for case_id in sorted(generated):
            command.extend(('--pending-set-case', case_id))
        command.extend(('test', 'all', '--adapter', str(adapter), '--transport', 'batch',
                        '--jobs', str(jobs), '--timeout', str(timeout), '--json-report', str(report)))
        wanted = sorted({template.case_id for template in selected} | set(mutants) | set(written.values())
                        | set(synthesized) | set(generated))
        for case_id in wanted:
            command.extend(('--case', case_id))
        result = subprocess.run(command, cwd=root, check=False, stdout=sys.stderr)
        if result.returncode not in (0, 1) or not report.is_file():
            raise ValueError(f'class mutation runner failed with status {result.returncode}')
        rows = {row.get('id'): row for row in json.loads(report.read_text(encoding='utf-8')).get('cases', [])
                if isinstance(row, dict)}
    if set(rows) != set(wanted):
        raise ValueError('class mutation runner returned incomplete case results')

    def passed(case_id):
        row = rows[case_id]
        return None if row.get('passed') is True else '; '.join(map(str, row.get('failures') or ['failed']))

    def killed(case_id):
        row = rows[case_id]
        if row.get('passed') is True:
            return 'the mutant still passes: the case does not depend on its keyword'
        if row.get('result_code') not in EXECUTED:
            return f"the mutant did not run to an outcome (adapter category {row.get('result_code')})"
        return None
    return {'templates': {case_id: passed(case_id) for case_id in sorted({t.case_id for t in selected})},
            'mutants': {case_id: killed(case_id) for case_id in sorted(mutants)},
            'compatibilities': {case_id: passed(written[case_id]) for case_id in sorted(claims)},
            'claims': claims,
            'pairs': {case_id: pair_verdict(case, rows[case_id]) for case_id, case in sorted(synthesized.items())},
            'pair_of': {case_id: (case.pair.host.case_id, case.pair.guest, case.must_pass)
                        for case_id, case in sorted(synthesized.items())},
            'generated': {case_id: passed(case_id) for case_id in sorted(generated)},
            # How each mutant failed: the evidence that its case depends on the keyword.
            'evidence': {case_id: '; '.join(map(str, rows[case_id].get('failures') or ()))
                         for case_id in sorted(mutants)}}


def problems(verdicts: dict) -> list[str]:
    """Each failure, one line: a failed compatibility names its template, the keyword and the assertion."""
    labels = {'templates': 'template', 'mutants': 'mutant', 'generated': 'generated case'}
    found = [f'{labels[kind]} {case_id}: {problem}' for kind in ('templates', 'mutants', 'generated')
             for case_id, problem in verdicts.get(kind, {}).items() if problem]
    claims = verdicts.get('claims', {})
    for case_id, problem in verdicts.get('compatibilities', {}).items():
        if problem:
            template, keyword = claims[case_id]
            found.append(f'compatibility {template} with {keyword} on its subject ({case_id}): {problem}; '
                         f'{keyword} decides this case, so exclude it or assert only what the keyword produces')
    pair_of = verdicts.get('pair_of', {})
    for case_id, problem in verdicts.get('pairs', {}).items():
        if problem:
            template, guest, must_pass = pair_of[case_id]
            run = 'with' if must_pass else 'without its own unit, with'
            found.append(f'pair {template} {run} {guest} on its subject ({case_id}): {problem}; exclude {guest} '
                         f'from the row (excluded_keywords or excluded_shapes) or assert only what its unit produces')
    return found
