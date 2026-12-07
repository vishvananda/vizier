"""A migration packet's acceptance: the deterministic exit criterion `check` and `template-check` run in the
editor's loop and the native review reruns on the exact candidate (design/migration-lane.md).

A `template-unit` packet authors the class template for one unit (card_agent_migration_planner). It is done when,
on its tree:

1. the registry (`policy/proven-features.json`) adds or changes at least one family whose class template is
   `keyword` or `shape`, complete as a family foundation's must be (`card_agent_foundation_template.required`);
2. the class matcher now covers every exemplar the packet was planned for: the unit was all that kept each from
   being wholly templated;
3. the template exit check passes on those families with the exemplars in a family foundation's place: every
   template passes as written and fails as its mutant, its compatibility claims and composed pairs pass, and each
   exemplar's generated cases pass (`card_agent_foundation_template.exit_check`);
4. the rules the exemplars' hand-written cases cover (`covers`) are covered by the exemplars' generated cases,
   their printed-characteristics case included, or the packet names each one it drops, with why, under its
   subject in `policy/migration-rule-drops.json`. A hand case often tests more than the unit (a Phyrexian cost,
   a second ability), and sometimes a rule the template should check: either way the drop is named, so the
   conversion that later deletes those hand cases knows what they alone covered. A declared rule the tree does
   not drop is refused as stale.

A `text-form` packet is accepted by `text_form_verdict` and a `definition` packet by the functions under "A
definition packet's acceptance" below (design/migration-lane.md, "Definitions"): a static predictor the editor
can run in seconds, the supported pack's identical catalog and per-card evidence hashes, and the paired
full-state proof (card_agent_definition_proof) over every case the group's consumers touch.

`templates` and `check` judge the candidate tree's own class generator: a unit may author a new shape or
derivation, which the pinned runtime's generator does not know. They run in a child process whose editable class
modules are the tree's and whose gates are the runtime's (`card_agent_class_tree`).
"""

import json
from pathlib import Path
import re

import card_agent_class_tree as class_tree
import card_agent_contract as contract
import card_agent_foundation_family as foundation_family
import card_agent_foundation_template as foundation_template
import card_agent_migration_reports as reports

COVERS = re.compile(r"^covers\s*=\s*\[([^\]]*)\]\s*;", re.MULTILINE)
DROPS = 'policy/migration-rule-drops.json'


def applies(job):
    return job.get('job_kind') == contract.MIGRATION_KIND


def kind(job):
    return job['migration']['kind']


def covers(text):
    found = COVERS.search(text)
    return set(re.findall(r'"([^"]+)"', found.group(1))) if found else set()


def changed_families(root, job):
    """The registry families this tree adds, or whose class template it changes, against the job's base."""
    entries = foundation_family.worktree_entries(root, job['base_ref'])
    before = {entry['name']: entry for entry in foundation_family.committed_entries(root, job['base_ref'],
                                                                                     job['base_ref'])}
    return sorted(entry['name'] for entry in entries
                  if entry['name'] not in before or entry != before[entry['name']])


def view(job, families):
    """The migration seen as the family foundation whose template exit check it must pass: the changed families
    as what it builds, and its exemplars in the cards' place. Only the template gate reads this."""
    return {**job, 'job_kind': 'typed-foundation',
            'claims': {**job['claims'], 'semantic': ['feature:' + name for name in families]},
            'cards': [{'name': card['name'], 'oracle_id': card['oracle_id'], 'source': {'set': card['set']}}
                      for card in job['migration']['exemplars']]}


def templates(root, job):
    """{family: template case IDs} the packet adds, or ValueError naming what is missing: judged with the tree's
    class generator."""
    if not class_tree.inside(root):
        return class_tree.run(root, __name__, 'templates', str(root), job)
    return _templates(root, job)


def _templates(root, job):
    families = changed_families(root, job)
    if not families:
        raise ValueError(f'a template-unit migration adds or changes its class template in '
                         f'{foundation_family.REGISTRY}; this tree changes no family')
    found = foundation_template.worktree_templates(root, view(job, families))
    if not found:
        raise ValueError('a template-unit migration adds a "keyword" or "shape" class template: the families '
                         f'it changes ({", ".join(families)}) declare none')
    return found


def uncovered(root, job):
    """The exemplars the class matcher still does not cover at this tree."""
    import card_class_cases as classes

    policy = Path(root) / foundation_family.REGISTRY
    rows = foundation_template.exemplar_rows(root, view(job, []))
    found = {row['oracle_id'] for code_rows in rows.values() for row in code_rows}
    missing = [card['name'] for card in job['migration']['exemplars'] if card['oracle_id'] not in found]
    return missing + [row['name'] for code_rows in rows.values() for row in code_rows
                      if classes.coverage(row, policy) is None]


def generated_cases(root, job):
    """{case id: (set, stem, .mtg, .check)}: every case the class generator writes for the exemplars, their
    printed-characteristics cases included."""
    import card_class_cases as classes

    found = {}
    for code, rows in foundation_template.exemplar_rows(root, view(job, [])).items():
        for row in rows:
            found.update({case_id: (code, *value) for case_id, value in (classes.cases(Path(root), code, row)
                                                                          or {}).items()})
    return found


def declared_drops(root, job):
    """{rule: why} the packet declares it drops, under its subject in `DROPS` ({} when it declares none)."""
    path = Path(root) / DROPS
    value = json.loads(path.read_text()) if path.is_file() else {'schema': 1, 'drops': {}}
    if value.get('schema') != 1 or not isinstance(value.get('drops'), dict):
        raise ValueError(f'{DROPS} must be {{"schema": 1, "drops": {{subject: {{rule: why}}}}}}')
    drops = value['drops'].get(job['migration']['subject'], {})
    if not isinstance(drops, dict) or any(not isinstance(why, str) or not 1 <= len(why.strip()) <= 300
                                          for why in drops.values()):
        raise ValueError(f'{DROPS} names each dropped rule with a short reason')
    return drops


def dropped_rules(root, job, generated):
    """The rules the exemplars' hand cases cover that none of their generated cases covers."""
    hand = set()
    for path in job['migration']['exemplar_cases']:
        source = Path(root) / path
        if source.is_file():
            hand |= covers(source.read_text(encoding='utf-8'))
    kept = set()
    for value in generated.values():
        kept |= covers(value[2])
    return sorted(hand - kept)


def check(root, job, adapter, pending=()):
    """Run the packet's acceptance with the tree's class generator; return its evidence or raise ValueError
    naming what failed."""
    if not applies(job):
        raise ValueError('migration acceptance belongs to a migration assignment')
    if kind(job) != 'template-unit':
        raise ValueError(f'a {kind(job)} migration\'s acceptance is migration-check, run by check on its own path')
    if not class_tree.inside(root):
        return class_tree.run(root, __name__, 'check', str(root), job, str(adapter), list(pending))
    return _check(root, job, adapter, pending)


def _check(root, job, adapter, pending=()):
    found = _templates(root, job)
    families = sorted(found)
    missing = uncovered(root, job)
    if missing:
        raise ValueError('the class matcher does not cover every exemplar yet: ' + ', '.join(missing)
                         + '; the template must express the unit on each of them')
    seen = view(job, families)
    generated = generated_cases(root, job)
    dropped = dropped_rules(root, job, generated)
    declared = declared_drops(root, job)
    undeclared = [rule for rule in dropped if rule not in declared]
    if undeclared:
        raise ValueError('the exemplars\' hand cases cover rules no generated case covers: ' + ', '.join(undeclared)
                         + f'; cover each in the template, or name it with why under subject '
                           f'{job["migration"]["subject"]} in {DROPS}')
    stale = sorted(set(declared) - set(dropped))
    if stale:
        raise ValueError(f'{DROPS} declares rules this tree does not drop: ' + ', '.join(stale))
    verdicts = foundation_template.exit_check(root, seen, adapter, pending)
    return {'families': families, 'templates': found, 'exemplars': len(job['migration']['exemplars']),
            'generated_cases': sorted(generated), 'dropped': declared, 'verdicts': verdicts}


# A text-form packet's acceptance (card_agent_tools runs the compiler; this judges what it wrote).
SUPPORTED_PACK = 'fixtures/cardpacks/supported-playtest.vzc'
SUPPORTED_SOURCE = 'fixtures/cards/supported-playtest.jsonl'
SUPPORTED_EVIDENCE = 'fixtures/cardpacks/supported-playtest.evidence'


def form_clauses(evidence, form):
    """The clauses `evidence` says `form` reads, as (Oracle ID, clause text)."""
    found = []
    for use in evidence.get('syntax', {}).get('uses', []):
        binding = use.get('subject', {}).get('binding') or {}
        if binding.get('syntax_form') == form:
            found.append((use['subject'].get('oracle_id'), (use.get('span') or {}).get('text')))
    return found


def text_form_verdict(job, identity, evidence):
    """Accept a text-form tree: the candidate compiler builds the base's catalog exactly (`identity`, from
    `cardpack catalog-identity`), and its drafted `evidence` reads no supported clause with the form any more."""
    form = job['migration']['unit']
    if identity.get('identical') is not True:
        registries = identity.get('registry_changes') or []
        raise ValueError(f'the supported pack compiles to a different catalog with this tree '
                         f'({identity.get("base_catalog_hash")} -> {identity.get("candidate_catalog_hash")}); '
                         + (f'registry entries changed: {", ".join(registries)} (a clause now reads a word as a new '
                            'type, keyword or mechanic, which renumbers every card naming one); ' if registries else '')
                         + 'cards whose definitions differ: ' + ', '.join(identity.get('differing_cards') or ()))
    left = form_clauses(evidence, form)
    if left:
        raise ValueError(f'{len(left)} supported clause(s) still read with {form}: '
                         + '; '.join(text or '?' for _, text in left[:5]))
    return {'form': form, 'catalog_hash': identity['candidate_catalog_hash'], 'cards': identity.get('cards')}


# A definition packet's acceptance (design/migration-lane.md, "Definitions"). The tools run the three parts in
# order, cheapest first: `definition_predict` (seconds, no build), the catalog identity (`definition_identity_verdict`
# over `cardpack catalog-identity`, minutes) and the paired proof (card_agent_definition_proof.prove).
CENSUS = reports.CENSUS
CASE_ID_LINE = re.compile(r'^id\s*=\s*"([^"]+)"\s*;', re.MULTILINE)
INSTANCE_TAG = 'class:instance'
# Hashes the committed supported evidence records per card; a fold that keeps every tag keeps all three.
CARD_HASHES = ('structured_import_hash', 'catalog_hash', 'semantic_catalog_hash')


def definition_group(job):
    return job['migration']['group']


PRIMITIVE_SOURCE = 'crates/vizier-content-text/src/effect.rs'
PRIMITIVE_ENUM = 'EffectPrimitive'


def enum_variants(root, kind_):
    """The variants the enum's source defines at this tree."""
    if kind_ == 'effect_spec':
        return set(reports.effect_signatures(Path(root)))
    source = (Path(root) / contract.DEFINITION_SOURCES[kind_]).read_text(encoding='utf-8')
    return declared_variants(source, contract.DEFINITION_ENUMS[kind_])


def shared_primitives(root, kind_):
    """The shared `EffectPrimitive` variants an `EffectSpec` group may fold into.

    `EffectSpec::Primitive` wraps them, the census names a card's primitives beside its `EffectSpec` variants, and
    the definition contract places a game-neutral verb as an `EffectPrimitive`. Packet 4e40836e (2026-10-23)
    folded `EffectSpec::MoveSourceThen` into the shared `MoveSource`, as assigned, and this predictor, reading
    only `EffectSpec`, said the group had lost every variant."""
    path = Path(root) / PRIMITIVE_SOURCE
    if kind_ != 'effect_spec' or not path.is_file():
        return set()
    return declared_variants(path.read_text(encoding='utf-8'), PRIMITIVE_ENUM)


def declared_variants(source, name):
    """The variants of `pub enum NAME` (generics allowed) in one Rust source."""
    start = re.search(rf'pub enum {name}\b[^{{;]*\{{', source).start()
    body, depth, end = source[start:], 0, 0
    for index, char in enumerate(body):
        depth += {'{': 1, '}': -1}.get(char, 0)
        if depth == 0 and char == '}':
            end = index
            break
    body = re.sub(r'//[^\n]*', '', body[body.index('{') + 1:end])
    return set(re.findall(r'^\s*(?:#\[[^\]]*\]\s*)*([A-Z]\w*)\s*(?:[,({=]|$)', body, re.MULTILINE))


def definition_predict(root, job, changed):
    """The in-turn predictor of a definition packet's acceptance, without a build: the group is folded (at least as
    many of its variants are gone from the enum as it moved, no Rust source constructs or matches a gone one,
    and an owner remains), and the diff changes no serialized boundary path, no case and nothing publication
    generates. Raise ValueError naming what is missing; return what was found."""
    import card_agent_validation_publication as publication
    group = definition_group(job)
    kind_, enum = group['kind'], contract.DEFINITION_ENUMS[group['kind']]
    moved = [row['variant'] for row in group['moved']]
    variants = moved + [group['target']]
    defined = enum_variants(root, kind_) | ({group['target']} & shared_primitives(root, kind_))
    gone = [v for v in variants if v not in defined]
    remaining = [v for v in variants if v in defined]
    if len(gone) < len(moved):
        raise ValueError(f'the group is not folded yet: {", ".join(f"{enum}::{v}" for v in remaining)} still '
                         f'exist in {contract.DEFINITION_SOURCES[kind_]}; fold {", ".join(moved)} into '
                         f'{group["target"]} (or the owner you chose) so at least {len(moved)} of them disappear')
    if not remaining:
        raise ValueError(f'the group lost every variant: one generic owner must remain among {", ".join(variants)}')
    index = reports.variant_index(Path(root))[kind_]
    naming = {v: sorted(index.get(v, ())) for v in gone if index.get(v)}
    if naming:
        detail = '; '.join(f'{enum}::{v} in ' + ', '.join(paths[:4]) for v, paths in naming.items())
        raise ValueError('Rust sources still construct or match a folded variant: ' + detail)
    boundaries = {path: contract.boundary_owners(path) for path in changed}
    bounded = {path: owners for path, owners in boundaries.items() if owners}
    if bounded:
        names = sorted({name for owners in bounded.values() for name in owners})
        raise ValueError('this tree changes a serialized boundary (' + ', '.join(names) + ': '
                         + ', '.join(sorted(bounded)[:6]) + '); a definition migration changes no encoding: '
                         'return needs_foundation naming the boundary and wait for a declared format step')
    cases = sorted(path for path in changed if path.startswith('compliance/cases/'))
    if cases:
        raise ValueError('a definition migration changes no compliance case (it changes representation, not '
                         'behaviour): ' + ', '.join(cases[:6]))
    generated = sorted(path for path in changed
                       if any(re.fullmatch(pattern, path) for pattern in publication.GENERATED_PATHS))
    if generated:
        raise ValueError('publication regenerates these files; restore them: ' + ', '.join(generated[:6]))
    return {'gone': gone, 'remaining': remaining, 'changed_paths': len(changed)}


def definition_identity_verdict(job, identity, drafted, committed):
    """The supported pack compiles to the base's identical catalog and every card's evidence hashes are the
    committed ones: the lowering emits the same programs and the hash adapters kept every tag."""
    if identity.get('identical') is not True:
        registries = identity.get('registry_changes') or []
        raise ValueError(f'the supported pack compiles to a different catalog with this tree '
                         f'({identity.get("base_catalog_hash")} -> {identity.get("candidate_catalog_hash")}); '
                         + (f'registry entries changed: {", ".join(registries)}; ' if registries else '')
                         + 'cards whose definitions differ: ' + ', '.join(identity.get('differing_cards') or ()))
    before = {card['oracle_id']: card for card in committed.get('cards', [])}
    after = {card['oracle_id']: card for card in drafted.get('cards', [])}
    if set(before) != set(after):
        raise ValueError(f'the drafted evidence lists {len(after)} cards, the committed evidence {len(before)}')
    moved = sorted(oracle for oracle, card in before.items()
                   if any(card.get(name) != after[oracle].get(name) for name in CARD_HASHES))
    if moved:
        raise ValueError(f'{len(moved)} card(s) compile to different evidence hashes with this tree: a hash '
                         'adapter dropped or renumbered a tag (keep the moved variant\'s tag as the owner\'s new '
                         'form\'s): ' + ', '.join(moved[:8]))
    return {'catalog_hash': identity['candidate_catalog_hash'], 'cards': len(after)}


def affected_cards(root, group, census=None):
    """{oracle id: name} of every supported card compiling one of the group's variants, the target's included:
    the fold changes the owner they all go through."""
    census = census if census is not None else json.loads((Path(root) / CENSUS).read_text())
    variants = {row['variant'] for row in group['moved']} | {group['target']}
    return {card['oracle_id']: card['name'] for card in census['cards']
            if variants & set(card.get(group['kind']) or ())}


def case_index(root):
    """Every case file under compliance/cases: {case id: (relative path, text)}."""
    found = {}
    for path in sorted((Path(root) / 'compliance/cases').rglob('*.mtg')):
        text = path.read_text(encoding='utf-8', errors='replace')
        match = CASE_ID_LINE.search(text)
        if match:
            found[match.group(1)] = (path.relative_to(root).as_posix(), text)
    return found


def definition_scope(root, group, census=None, index=None):
    """Every case touching the affected cards: the cases their support records cite (set and foundation cases
    and template instances), and every case file naming one of them in quotes. Returns the cards, the case files
    (`cases`: id -> relative path, compliance = 4 templates under `templates`), the record-cited instances
    (`instances`: id -> {set, card, template, bindings}) and the cited ids no file or instance resolves."""
    import card_class_cases as classes
    root = Path(root)
    cards = affected_cards(root, group, census)
    index = case_index(root) if index is None else index
    cited, instances = set(), {}
    for oracle in sorted(cards):
        for record_path in sorted((root / 'fixtures/card-support').glob(f'*/cards/*/{oracle}.json')):
            record = json.loads(record_path.read_text())
            cited |= set(record.get('set_cases', ())) | set(record.get('foundation_cases', ()))
            for instance in record.get('instances', ()):
                instances[instance['case_id']] = {'set': record_path.parts[-4], 'card': record['name'],
                                                  'template': instance['template'],
                                                  'bindings': dict(instance.get('bindings') or {})}
    quoted = [f'"{name}"' for name in cards.values()]
    for case_id, (_, text) in index.items():
        if any(name in text for name in quoted):
            cited.add(case_id)
    cases, templates, unresolved = {}, {}, []
    for case_id in sorted(cited):
        if case_id in instances:
            continue
        if case_id not in index:
            unresolved.append(case_id)
            continue
        relative, text = index[case_id]
        (templates if classes._templates().is_template(text) else cases)[case_id] = relative
    return {'cards': cards, 'cases': cases, 'templates': templates, 'instances': instances,
            'unresolved': unresolved}


def materialize(root, scope, output, index=None):
    """The probe's case list: {case id: path}; in-tree compliance = 3 cases by their relative path (each tree
    reads its own copy, which the predictor keeps identical), templates and their instances expanded with the
    runner's own grammar into `output` as absolute paths."""
    import card_class_cases as classes
    template = classes._templates()
    root, output = Path(root), Path(output)
    index = case_index(root) if index is None else index
    found = dict(scope['cases'])
    expanded = output / 'cases'
    expanded.mkdir(parents=True, exist_ok=True)
    for case_id, relative in scope['templates'].items():
        target = expanded / (case_id + '.mtg')
        target.write_text(template.expand_input(index[case_id][1]), encoding='utf-8')
        found[case_id] = str(target)
    for case_id, row in scope['instances'].items():
        if row['template'] not in index:
            scope['unresolved'].append(case_id)
            continue
        instance = template.Instance(case_id, row['card'], (f"set:{row['set']}", INSTANCE_TAG), row['bindings'])
        target = expanded / (case_id + '.mtg')
        target.write_text(template.expand_input(index[row['template']][1], instance), encoding='utf-8')
        found[case_id] = str(target)
    return found
