"""A family foundation that builds a keyword a class template can express also adds its class template.

A registered family releases its cards to consumer packets, but a creature whose whole text is that keyword
needs no model at all once a class template covers it (`card_class_cases`): it is verified by its generated
cases. So a family foundation packet's registration is complete only with the template when the family is a
keyword a template can express. That is an exit condition in three places, like the registration itself:

- `audit` and the native foundation review read the registry (the worktree, or Git objects at the candidate
  commit) and refuse a template-expressible family whose entry declares no template, a template whose
  subject contract does not say which other keywords it was checked against, or a template of a shape a
  creature prints that does not compose (`"composition": "executed"`), so the family's composed cards are
  covered the moment its foundation lands;
- `check` then runs `exit_check` on the exact tree: every template of the family passes as written, fails once
  its generic subject loses the keyword and passes with each keyword its contract claims compatible on that
  subject; every other template that claims the family's keyword compatible passes with it on its subject
  (`card_class_mutation`); every pair the pending composed cards holding the family need, in either direction,
  passes with its guest and fails in its composed mutant; and each exemplar the class covers passes its
  generated template cases.

A template asserts the outcome its keyword produces and what distinguishes it from its mutant, and nothing
else: no prop creature's survival, zone or tapped state unless that is the rule. An exclusion is only for a
keyword that changes that outcome or the legality the case relies on. A compatibility claim is executed, not
declared, so an incidental assertion another keyword breaks fails here rather than on a real card.

Whether a family is template-expressible is the registry's decision: each entry of `policy/proven-features.json`
declares `"template": "keyword"`, `"shape"` or `"none"` (with a `template_reason`), and
`card_agent_proven_features` validates the fields. Until 2026-09-24 the decision was three tuples in this file,
which the editor could not change, so a foundation that split a family into new names (the enters-damage
recipients) stopped in review until a runtime change classified them. Now a foundation classifies each family it
adds or splits in the same edit, and this gate enforces consistency, not a list: a family declared `keyword` or
`shape` with proof must carry its template and pass the exit check, one declared `none` must say why (and the
review weighs that against the pending pool, `card_agent_foundation_opt_out`), and one with no declaration is
refused. The planner derives the `template:NAME` claim from the accepted base's registry at plan time, beside
`feature:NAME`, and puts the class generator, its numeric contracts and their tests in the grant.
"""

import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

import card_agent_foundation_family as foundation_family
import card_agent_proven_features as proven_features

# The kinds whose foundation adds a class template.
TEMPLATED = ('keyword', 'shape')
# Every known family now declares its kind in the registry. An older candidate
# without the field uses that declaration through `trusted()`.
UNMIGRATED = {}


# A family foundation's semantic claim for each family whose class template it adds.
CLAIM = 'template:'
# What a template packet may need beyond the registry and foundation cases: a new subject contract or numeric
# derivation (card_class_cases, card_class_numeric) with its tests.
PATHS = ('scripts/card_class_cases.py', 'scripts/card_class_numeric.py', 'scripts/card_class_shapes.py',
         'scripts/card_class_triggers.py', 'scripts/card_class_equipment.py',
         'scripts/tests/test_card_class_cases.py', 'scripts/tests/test_card_class_numeric.py',
         'scripts/tests/test_card_class_shapes.py', 'scripts/tests/test_card_class_templates.py',
         'scripts/tests/test_card_class_triggers.py', 'scripts/tests/test_card_class_equipment.py')


def trusted():
    """{family: kind} as trusted tooling classifies it: this checkout's registry, then `UNMIGRATED`.

    A candidate made on a base older than the `template` field carries no declaration at all; its families
    keep the decision this checkout's registry records for the same names.
    """
    found = dict(UNMIGRATED)
    found.update({entry['name']: entry['template'] for entry in proven_features.features() if 'template' in entry})
    return found


def unclassified(names):
    return ValueError(
        f'classify {", ".join(names)} in {foundation_family.REGISTRY}: each entry declares "template": '
        '"keyword" when the family is a keyword a creature prints alone, "shape" when its cards\' whole text is '
        'a shape card_class_shapes defines, or "none" with a one-line "template_reason" saying why no class '
        'template expresses it')


def classification(entries, fallback=None):
    """{family: its template kind} for every entry, from its own field or else trusted tooling's; None when
    neither classifies it."""
    if fallback is None and any('template' not in entry for entry in entries):
        fallback = trusted()   # read only for a registry older than the field
    return {entry['name']: entry['template'] if 'template' in entry else fallback.get(entry['name'])
            for entry in entries}


def classify(entries, name):
    """The template kind of `name`; refuse a family nothing classifies."""
    kinds = classification(entries)
    kind = kinds.get(name) if name in kinds else trusted().get(name)
    if kind is None:
        raise unclassified([name])
    return kind


def expressible(family, entries=None):
    """Whether a family foundation for `family` must add a class template, by the registry (this checkout's
    when `entries` is None)."""
    return classify(proven_features.features() if entries is None else entries, family) in TEMPLATED


def claims(families, entries=None):
    """The template claims a foundation packet building `families` carries, from the registry at plan time.

    A family the registry does not classify yet claims nothing here: its editor declares the kind, and the
    gate holds the packet to that declaration.
    """
    kinds = classification(proven_features.features() if entries is None else entries)
    return [CLAIM + name for name in families if kinds.get(name) in TEMPLATED]


def scope(entries, base_entries, job):
    """The families a foundation packet answers for: those it builds, and those it adds or reclassifies."""
    before = {entry['name']: entry.get('template') for entry in base_entries}
    changed = {entry['name'] for entry in entries
               if entry['name'] not in before or entry.get('template') != before[entry['name']]}
    return sorted(set(foundation_family.families(job)) | changed)


def template_families(job, entries, base_entries):
    """The families whose class template a foundation packet must add; refuse a claim it cannot honor.

    Those are the families it builds that the registry declares `keyword` or `shape`, every family it adds or
    reclassifies so with proof, and each family its assignment claims a template for.
    """
    built = foundation_family.families(job)
    if not built:
        return []
    registered = {entry['name']: entry for entry in entries}
    names = scope(entries, base_entries, job)
    kinds = classification(entries)
    missing = [name for name in names if name in registered and kinds[name] is None]
    if missing:
        raise unclassified(missing)
    claimed = sorted(claim[len(CLAIM):] for claim in (job.get('claims') or {}).get('semantic', ())
                     if claim.startswith(CLAIM))
    if any(name not in built or kinds.get(name) not in TEMPLATED for name in claimed):
        raise ValueError('a template claim must name a family the packet builds that the registry declares '
                         '"template": "keyword" or "shape"')
    found = {name for name in names if kinds.get(name) in TEMPLATED
             and (name in built or registered[name]['proof'])}
    return sorted(found | set(claimed))


def required(entries, names, *, composition=True, shapes=None):
    """{family: its template case IDs} for the template-expressible families; refuse one without a template.

    `composition=False` repeats a review recorded before shape rows had to compose (2026-09-26 01:50): the
    handoff holds the consolidated proposal to the current rules instead.
    """
    registered = {entry['name']: entry for entry in entries}
    kinds = classification(entries)
    found, missing, whole_text = {}, [], []
    for name in names:
        if kinds.get(name) not in TEMPLATED:
            continue
        entry = registered.get(name)
        templates = proven_features.entry_templates(entry) if entry and entry['proof'] else ()
        # A shape row that composes is checked against the card's other units by its executed pairs. A keyword
        # row's keyword guests are still its compatible_keywords list: only shape pairs run from demand.
        unchecked = [template.case_id for template in templates
                     if template.contract.compatible_keywords is None
                     and not (template.shape is not None and template.composes)]
        if not templates or unchecked or kinds[name] == 'shape' and not defined_shape(entry.get('shape'), shapes):
            missing.append(name)
            continue
        if any(not template.composes for template in templates if composed_shape(template.shape, shapes)):
            whole_text.append(name)
        found[name] = [template.case_id for template in templates]
    if missing:
        raise ValueError(
            f'add a class template for {", ".join(missing)} in {foundation_family.REGISTRY}: a family declared '
            '"template": "keyword" or "shape" is done when its entry is substitutable, names the template case '
            'and its generic subject, its subject contract lists the other keywords the case was checked '
            'against (compatible_keywords), and a shape entry names a shape card_class_shapes defines; or '
            'declare "template": "none" with a template_reason if no class template can express it')
    if whole_text and composition:
        raise ValueError(
            f'declare "composition": "executed" in the subject contract of every template row of '
            f'{", ".join(whole_text)} in {foundation_family.REGISTRY}: a shape a creature prints is composed from '
            'the start (design/card-template-composition.md), so a creature printing it beside templated keywords '
            'and other shapes is covered too; check runs each pair those pending cards need, and a guest that '
            'decides the case goes in the row\'s excluded_keywords or excluded_shapes')
    return found


def composed_shape(name, inventory=None):
    """Whether shape `name` is one the composed class reads: a shape a creature prints."""
    if inventory is not None:
        return 'creature' in inventory.get(name, ())
    import card_class_cases as classes
    shape = classes.shapes.SHAPES.get(name) if name is not None else None
    return shape is not None and 'creature' in shape.kinds


def defined_shape(name, inventory=None):
    """Whether the class generator defines shape `name` (`card_class_shapes.SHAPES`)."""
    if inventory is not None:
        return name in inventory
    import card_class_cases as classes   # puts the compliance runner the shape modules import on the path
    return name in classes.shapes.SHAPES


def shape_inventory(root, commit=None):
    """Read the candidate generator, isolated from imports of the runtime's older generator.

    A committed check uses only the named Git tree, even when the worktree has
    subsequent edits. Generated cases and mutation execution remain separate
    obligations; this inventory proves only the registered shape and its kinds.
    """
    root = Path(root).resolve()
    if commit is not None:
        paths = subprocess.run(('git', 'ls-tree', '-r', '--name-only', commit, '--', 'scripts',
                                'compliance/runner'), cwd=root, check=True, capture_output=True,
                               text=True).stdout.splitlines()
        if 'scripts/card_class_shapes.py' not in paths:
            return {}
        selected = ['scripts'] + (['compliance/runner'] if any(
            path.startswith('compliance/runner/') for path in paths) else [])
        archive = subprocess.run(('git', 'archive', commit, '--', *selected), cwd=root,
                                 check=True, capture_output=True).stdout
        with tempfile.TemporaryDirectory(prefix='candidate-template-shapes-') as directory:
            with tarfile.open(fileobj=io.BytesIO(archive)) as contents:
                contents.extractall(directory, filter='data')
            return shape_inventory(Path(directory))
    if not (root / 'scripts/card_class_shapes.py').is_file():
        return {}
    code = ('import json, pathlib, sys; root = pathlib.Path(sys.argv[1]); '
            'sys.path[:0] = [str(root / "scripts"), str(root / "compliance/runner")]; '
            'import card_class_shapes as shapes; '
            'print(json.dumps({name: sorted(shape.kinds) for name, shape in shapes.SHAPES.items()}))')
    result = subprocess.run((sys.executable, '-I', '-c', code, str(root)), cwd=root,
                            capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise ValueError('candidate class shape inventory failed: ' + result.stderr[-2000:])
    value = json.loads(result.stdout)
    if not isinstance(value, dict) or any(not isinstance(name, str) or not isinstance(kinds, list)
                                         or any(not isinstance(kind, str) for kind in kinds)
                                         for name, kinds in value.items()):
        raise ValueError('candidate class shape inventory must map shape names to card kinds')
    return value


def candidate_required(root, entries, names, *, commit=None, composition=True):
    shaped = any(entry['name'] in names and entry.get('template') == 'shape' for entry in entries)
    shapes = shape_inventory(root, commit) if shaped else None
    return required(entries, names, composition=composition, shapes=shapes)


def _base_entries(repo, job):
    try:
        return foundation_family.committed_entries(repo, job['base_ref'], job['base_ref'])
    except Exception as error:
        raise ValueError(f"cannot read {foundation_family.REGISTRY} at the assignment base {job['base_ref']}: "
                         f'{error}') from error


def worktree_templates(root, job):
    """The class templates a foundation packet's families declare in a worktree ({} when none)."""
    if not foundation_family.applies(job):
        return {}
    entries = foundation_family.worktree_entries(root, job['base_ref'])
    names = template_families(job, entries, _base_entries(root, job))
    return candidate_required(root, entries, names) if names else {}


def committed_templates(repo, commit, job, *, composition=True):
    """The same decision read from Git objects at `commit`."""
    if not foundation_family.applies(job):
        return {}
    entries = foundation_family.committed_entries(repo, commit, job['base_ref'])
    names = template_families(job, entries, _base_entries(repo, job))
    return candidate_required(repo, entries, names, commit=commit, composition=composition) if names else {}


def committed_classification(repo, commit, base=None):
    """Every family the registry names at `commit` declares its template kind, or trusted tooling knows it.

    Batch 0054367c (2026-09-23) registered entering tapped under two new names and the enters-damage
    foundation (2026-09-24) five more; while the decision was code, each stopped here until a runtime change.
    """
    kinds = classification(foundation_family.committed_entries(repo, commit, base))
    missing = sorted(name for name, kind in kinds.items() if kind is None)
    if missing:
        raise ValueError('foundation registers a family its registry entry does not classify: '
                         + str(unclassified(missing)))


def exemplar_rows(root, job):
    """{set code: the packet's exemplars as their set's candidate rows}, each set read on its own."""
    import card_set

    import card_agent_contract as contract

    found = {}
    # Exemplars may come from several sets; each is read from, and templated in, its own set.
    for code, cards in contract.cards_by_set(job).items():
        rows = {}
        path = card_set.set_context(code, Path(root)).candidates
        for line in path.read_text(encoding='utf-8').splitlines():
            if line.strip():
                row = json.loads(line)
                rows[row['oracle_id']] = row
        found[code] = [rows[card['oracle_id']] for card in cards if card['oracle_id'] in rows]
    return found


def exemplar_cases(root, job):
    """The exemplars' generated template cases, for every exemplar the class covers at this tree."""
    import card_class_cases as classes

    generated = {}
    for code, rows in exemplar_rows(root, job).items():
        for row in rows:
            generated.update(classes.template_cases(Path(root), code, row))
    return generated


def compiled_shapes(root, job, families):
    """Require the class compiler to report the shape of every exemplar a claimed shape family covers.

    A shape's generated cases read the card's text; admission also reads its compiled ability through the
    class compiler's report (`card_class_cases.compiled_coverage`), whose field for a shape lands with the
    shape's foundation. A foundation that registered proof without that decoder would let the on-change
    sweep admit nothing, silently, so its check fails here instead. Keyword families' report is not in
    question: the compiler has reported keywords since the class existed.
    """
    import card_class_cases as classes

    policy = Path(root) / foundation_family.REGISTRY
    shaped = {}
    for rows in exemplar_rows(root, job).values():
        for row in rows:
            found = classes.coverage(row, policy)
            if found is not None and any(unit.match.shape.name in families for unit in found.units):
                shaped.setdefault(row['oracle_id'], row)
    if not shaped:
        return {}
    typed = classes.compiled_coverage(Path(root), list(shaped.values()))
    refused = sorted(row['name'] for identity, row in shaped.items() if not typed.get(identity))
    if refused:
        raise ValueError('the class compiler does not report the units of ' + ', '.join(refused)
                         + ": a shape foundation adds the shape's decoder to class_coverage.rs, which reports each "
                           "printed ability's unit in face order, so admission can compare the compiled abilities "
                           "with the text")
    return typed


def composed_cards(root, job):
    """The composed class's coverage of each pending card, read once from the planner's pool at the base."""
    import card_agent_foundation_opt_out as opt_out
    import card_class_cases as classes

    policy = Path(root) / foundation_family.REGISTRY
    found = []
    for card in opt_out.pending_pool(Path(root), job['base_ref']):
        coverage = classes.coverage(card, policy)
        if coverage is not None and coverage.pairs:
            found.append(coverage)
    return found


def family_pairs(covered, names):
    """The pairs the pending composed cards need that touch `names`: a family's template hosting another unit,
    or another template hosting the family's unit; each once."""
    found = {}
    for coverage in covered:
        for pair in coverage.pairs:
            if pair.host.keyword in names or pair.guest in names:
                found.setdefault(pair.case_id(), pair)
    return [found[key] for key in sorted(found)]


def exit_check(root, job, adapter, pending=()):
    """Run the families' templates, their mutants, the compatibility claims that touch the families' keywords
    and the exemplars' generated cases; raise on any problem.

    `pending` names the packet's own set cases that no index lists yet; the disposable corpus needs them
    declared as its check does.
    """
    import card_class_mutation as mutation

    templated = worktree_templates(root, job)
    if not templated:
        return {}
    policy = Path(root) / foundation_family.REGISTRY
    entries = [entry for entry in foundation_family.worktree_entries(root, job['base_ref']) if entry['name'] in templated]
    names = ({word.lower() for entry in entries for word in entry.get('keywords') or ()}
             | {entry['shape'] for entry in entries if entry.get('shape')})
    selected = [template for template in mutation.templates(policy, names)
                if any(template.case_id in cases for cases in templated.values())]
    compiled_shapes(root, job, {entry['shape'] for entry in entries if entry.get('shape')})
    # The family's templates with each keyword they claim compatible, and every other template with the
    # family's keyword: a claim in either direction is proven by running it, bounded by the registry's lists.
    compatible = mutation.compatibilities(policy, names)
    # The pairs composition needs are the pending pool's, not a list: read the pool only when a template of
    # the family composes, or another template composes and could host it.
    composing = any(template.composes for options in (*proven_features.substitutable(policy).values(),
                                                      *proven_features.shape_templates(policy).values())
                    for template in options)
    pairs = family_pairs(composed_cards(root, job), names) if composing else []
    verdicts = mutation.execute(Path(root), Path(adapter), selected, exemplar_cases(root, job), pending=pending,
                                compatible=compatible, pairs=pairs)
    problems = mutation.problems(verdicts)
    if problems:
        raise ValueError('class template exit check failed:\n' + '\n'.join(problems))
    return verdicts
