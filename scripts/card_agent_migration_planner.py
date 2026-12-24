"""The migration lane's planner: turn the template-unit report into Sol migration packets (design/migration-lane.md).

The driver runs `tick` beside the campaign and the discovery planner. It never spends a model turn. Each tick it

1. stops when staging is paused, the lane is off for a kind (`max_migrations[kind]` 0), or that kind already has
   its packets in flight; these slots are the lane's own, outside the campaign's card in-flight bound, so
   migration neither starves card work nor waits behind it;
2. reads the unit report (`<intake>/template-units.json`), which must be at the current staging base: a report
   of an older base ranks units the base may already template, so it is refused, and `refresh` starts a bounded
   background run of that base's own `scripts/migration-reports.py report` in the intake's clone of the staging
   repository (`<intake>/tree`), which swaps the new report in when it finishes; the tick never waits for it;
3. takes the first unit in priority order (`policy/migration-priority.json`, then the report's rank) whose subject
   is free and whose exemplars no in-flight packet is changing, freezes its manifest, and admits one `migration`
   packet for it: no card, an open grant, the unit, its exemplar cards and their hand-written cases.

A packet's subject (`contract.migration_subject`) is its kind and unit; the staging reservation
`migration:<kind>:<subject>` keeps a second packet for it out while one is in flight, and a subject admitted from
this report is not planned again from the same report, published or released: only a newer report that still
ranks it re-qualifies it. Dispatch approves the packet by `approval`, as a discovery fix's frozen intake batch
approves it, and its fence (`fence`) binds it to the resource coordinator with no card to reserve.

Every kind in `PLANNED` is planned from its own report: `template-unit` from the unit ranking, `template` from
the conversion plan, `text-form` from the compiled form report, and `definition` from the consolidation groups
(`definition_groups`): a group's single-consumer variants fold into their family's generic owner, representation
only, on Sol. A group that would change an encoding (an `ActionKind`, or owners under a serialized boundary) is
never offered: it waits for a declared format step (design/migration-lane.md, "Owner decisions").
"""

from contextlib import closing
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import time

import card_agent_contract as contract
import card_agent_foundation_template as foundation_template
import card_agent_optimistic as staging
import card_agent_optimistic_intake as optimistic_intake

CONTRACT = 'card-migration-planner-v1'
MANIFEST_CONTRACT = 'card-migration-manifest-v1'
APPROVED = 'migration-approved'
FENCE_CONTRACT = 'card-migration-fence-v1'
PREFIX = 'migration-'
REPORT = 'template-units.json'
# Each planned kind's report in the intake: the unit ranking, and the conversion plan of wholly templated cards
# (`scripts/migration-template-convert.py plan --all`), both written by `refresh` at the staging base.
PLAN = 'template-plan.json'
# The text-form report needs the Rust subsumption comparison, so the refresh compiles when text-form is on.
FORMS = 'text-forms.json'
# The consolidation groups (card_agent_migration_reports.consolidation_groups), written by every refresh.
DEFINITIONS = 'definitions.json'
REPORTS = {'template-unit': REPORT, 'template': PLAN, 'text-form': FORMS, 'definition': DEFINITIONS}
# The compiler's own dialect rows (design/rules-text-grammar.md): a form moved onto the selector grammar may add
# its phrases there.
DIALECT = 'crates/vizier-content-magic-compiler/src/oracle_dialect.rs'
# Subsumed forms first: a general form already reads every clause identically. Then portable ones.
FORM_ORDER = ('subsumed', 'portable')
PRIORITY = 'policy/migration-priority.json'
PROFILE = 'sol-foundation-edit'
# The Oracle lowering reset (design/oracle-lowering-reset.md, 2026-12-11) retires the owners that text-form and
# definition packets move one at a time, so the planner offers neither until the reset closes.
PLANNED = ('template-unit', 'template')
MAX_PER_KIND = 4
# The background report refresh (`refresh`): its status file, the bound on one run, and how long a failed run's
# base waits before it is tried again.
REFRESH = 'refresh.json'
REFRESH_SECONDS = 30 * 60
RETRY_SECONDS = 30 * 60
SNAPSHOTS = 'research/snapshots'
# Staging's admission refusal when the packet's integration lane is at its bound
# (card_agent_optimistic.admit_in_transaction); the message goes on to name the lane and its counts.
CAPACITY = 'consolidation backlog capacity reached'
# Its refusal when staging paused, or its base advanced (a publication), after the planner read them: the next
# tick plans from the new base's report (2026-10-16 12:42 UTC, base 302fb9d49e advanced mid-tick).
MOVED = 'admission paused or wrong pinned base'
# Prefixes of staging refusals that mean "not now", which the operation reports as held rather than as a failure.
WAIT = (CAPACITY, MOVED)
# The integration lane each kind's packets are admitted against (card_agent_optimistic.lane): a conversion
# changes only cases; the other kinds change compiler or engine files and join model batches.
LANE = {'template-unit': 'model', 'template': 'cases-only', 'text-form': 'model', 'definition': 'model'}
# A status no longer in flight: the packet published or an operator released it.
DONE = 'released'
# The registry every template unit changes: its class template row is the unit's proof.
REGISTRY = 'policy/proven-features.json'
# Where a unit names each hand-case rule its template does not cover, with why (card_agent_migration_acceptance).
DROPS = 'policy/migration-rule-drops.json'

SPEC = '''Template-unit migration. Representation only: no supported card may change behaviour. \
Unit `{unit}` is what keeps {count} hand-cased card(s) from being wholly templated: {names}. Author the class \
template that expresses it, so these cards are verified by generated cases instead of hand-written ones.
1. Run `migration-context` for the unit, its exemplars and their hand-written cases; those cases are the \
specification of what the template must check.
2. Add the template: its generic foundation case under compliance/cases/foundation (template subject, defaults), the \
shape or keyword row in {registry} with its subject contract, and the matcher, parameter extraction and \
derivation in the class generator (scripts/card_class_*.py) with focused tests. Place shared behaviour by the \
placement rubric; a template asserts the unit's outcome and what distinguishes it from its mutant, nothing else.
3. Run `template-check`: every exemplar must now be covered by the class matcher, its generated cases must pass \
natively and through PlayerView, the template must fail as its mutant, and each rule its exemplars' hand cases \
cover must be covered by their generated cases or named with why in {drops}. Then the exit sequence: check, \
gates, audit, result.
If covering the unit needs a behaviour change or a new engine rule, stop and return needs_review naming the cards \
and the rule. If a hand-case rule cannot be covered by any template, return needs_review naming each rule.'''


def settings_ok(value):
    """The driver's optional migration setting: {"intake": PATH, "max_migrations": {kind: N}}."""
    return (isinstance(value, dict) and set(value) == {'intake', 'max_migrations'}
            and isinstance(value['intake'], str) and Path(value['intake']).is_absolute()
            and isinstance(value['max_migrations'], dict) and value['max_migrations']
            and set(value['max_migrations']) <= set(contract.MIGRATION_KINDS)
            and all(type(n) is int and 0 <= n <= MAX_PER_KIND for n in value['max_migrations'].values())
            and all(n == 0 for kind, n in value['max_migrations'].items() if kind not in PLANNED))


def job_id(kind, subject, base, report_digest):
    """One packet per subject, base and report: a newer report may plan a released subject again."""
    return f'{PREFIX}{kind}-{subject}-{base[:9]}-{report_digest[:8]}'


def fence(legacy, identity, digest, subject_key):
    """The packet's `legacy-canary-fence`: it binds the packet to the resource coordinator every stage acquires
    from, with no card to reserve (`cutover.require`)."""
    return {'contract': FENCE_CONTRACT, 'cardless': True, 'database': str(Path(legacy).resolve()),
            'owner': subject_key, 'jobs': {identity: digest}, 'cards': []}


def record_fence(db, legacy, identity, job):
    fences = [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    if any(identity in value.get('jobs', {}) for value in fences):
        return False
    staging.record(db, 'legacy-canary-fence',
                   fence(legacy, identity, staging.digest(job), contract.exclusive_keys(job)[0]))
    return True


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def priority(root):
    """{kind: [unit, ...]}: units planned first, in order, before the report's rank (owner decisions)."""
    path = Path(root) / PRIORITY
    value = json.loads(path.read_text()) if path.is_file() else {'schema': 1}
    if value.get('schema') != 1 or set(value) - {'schema', *contract.MIGRATION_KINDS} or any(
            not isinstance(units, list) or any(not isinstance(unit, str) for unit in units)
            for kind, units in value.items() if kind != 'schema'):
        raise ValueError(f'{PRIORITY} must map migration kinds to unit lists')
    return {kind: units for kind, units in value.items() if kind != 'schema'}


def report(intake, kind='template-unit'):
    """The latest report `kind` plans from and its digest, or None when none has been written."""
    path = Path(intake) / REPORTS[kind]
    if not path.is_file():
        return None, None
    raw = path.read_bytes()
    value = json.loads(raw)
    listed, shape = {'template-unit': ('units', list), 'template': ('cards', list), 'text-form': ('forms', dict),
                     'definition': ('groups', list)}[kind]
    if kind == 'definition' and 'groups' not in value:
        return None, None   # written by a base whose report predates the groups (2026-10-16): wait for a newer base
    if not isinstance(value.get(listed), shape) or not isinstance(value.get('base'), str):
        raise ValueError(f'{path} is not a {kind} report with its base')
    if kind == 'text-form' and value.get('compared') is not True:
        return None, None   # written without the subsumption comparison: wait for a compiled refresh
    return value, hashlib.sha256(raw).hexdigest()


def conversions(plan):
    """The plan's convertible cards as planner units, one per card with all its converting printings.

    Only cards whose every template case runs as an instance are offered (owner, 2026-10-15: start with what the
    templates step 2 converted cover); a card with a printing kept, refused by the binder, or past the job's path
    and evidence bounds waits."""
    import card_agent_migration_conversion as conversion

    by_card = {}
    for row in plan['cards']:
        by_card.setdefault(row['oracle_id'], []).append(row)
    found = []
    for rows in by_card.values():
        rows = sorted(rows, key=lambda row: row['set'])
        if (any(row['decision'] != 'convert' or not row.get('outputs', {}).get('instance_only') for row in rows)
                or len(rows) > contract.MIGRATION_EXEMPLARS):
            continue
        printings = [{'name': row['name'], 'oracle_id': row['oracle_id'], 'set': row['set']} for row in rows]
        outputs = conversion.grouped(printings, {conversion.key(printing): {**row['outputs'],
                                                                            'hand_cases': row['hand_cases']}
                                                 for printing, row in zip(printings, rows)})
        grant = conversion.path_grant(printings, outputs)
        cases = conversion.evidence(outputs)
        if (len(grant['exact']) > contract.GRANT_PATHS or len(cases['set_cases']) > contract.EVIDENCE_ITEMS
                or len(cases['foundation_cases']) > contract.EVIDENCE_ITEMS):
            continue
        found.append({'unit': rows[0]['name'], 'exemplar_cards': printings,
                      'exemplar_cases': conversion.hand_paths(outputs), 'conversion': outputs,
                      'completes_hand_cased': len(rows)})
    return sorted(found, key=lambda unit: (unit['exemplar_cards'][0]['set'], unit['unit']))


def _alive(pid):
    try:
        os.kill(pid, 0)
    except (OSError, TypeError):
        return False
    return True


def refresh_status(intake):
    path = Path(intake) / REFRESH
    return json.loads(path.read_text()) if path.is_file() else {}


def _write_status(intake, value):
    path = Path(intake) / REFRESH
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(value, sort_keys=True, indent=2) + '\n')
    temporary.replace(path)


def refresh(intake, repo, base, snapshots, *, compile=False, now=None, spawn=None):
    """Make sure a report of `base` is coming; return what the tick should say. Never waits for the run.

    One run at a time: a live run of this base is left alone, a dead or bounded-out one is recorded as failed,
    and a failed base is retried after RETRY_SECONDS. `spawn(argv, log)` starts the detached run (tests replace
    it)."""
    intake, now = Path(intake), time.time() if now is None else now
    intake.mkdir(parents=True, exist_ok=True)
    status = refresh_status(intake)
    if status.get('state') in {'starting', 'running'}:
        overdue = now - status.get('started_at', now) > REFRESH_SECONDS + 60
        if _alive(status.get('pid')) and not overdue:
            return {'refresh': 'running', 'refresh_base': status['base'][:9]}
        status = {**status, 'state': 'failed', 'finished_at': now,
                  'error': 'the refresh run exceeded its bound' if overdue else 'the refresh run died'}
        _write_status(intake, status)
    if (status.get('state') == 'failed' and status.get('base') == base
            and now - status.get('finished_at', 0) < RETRY_SECONDS):
        return {'refresh': 'failed', 'refresh_error': str(status.get('error'))[:300]}
    argv = ['timeout', str(REFRESH_SECONDS), sys.executable, str(Path(__file__).resolve()), 'refresh',
            '--intake', str(intake), '--repo', str(repo), '--base', base, '--snapshots', str(snapshots),
            *(['--compile'] if compile else [])]
    _write_status(intake, {'state': 'starting', 'base': base, 'started_at': now})
    pid = (spawn or _spawn)(argv, intake / 'refresh.log')
    _write_status(intake, {'state': 'running', 'base': base, 'started_at': now, 'pid': pid})
    return {'refresh': 'started', 'refresh_base': base[:9]}


def _spawn(argv, log):
    with open(log, 'ab') as output:
        return subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=output, stderr=subprocess.STDOUT,
                                start_new_session=True).pid


def run_refresh(intake, repo, base, snapshots, compile=False):
    """Write the report of `base` into the intake: fetch it into the intake's own clone of the staging repository,
    restore the snapshots the report reads, run that tree's report and swap its template-unit report in."""
    intake = Path(intake)
    tree, output = intake / 'tree', intake / 'next'

    def git(*arguments):
        subprocess.run(('git', '-C', str(tree), *arguments), check=True, capture_output=True)

    try:
        if not (tree / '.git').exists():
            subprocess.run(('git', 'clone', '--quiet', '--no-checkout', str(repo), str(tree)), check=True,
                           capture_output=True)
        # A base the operator lands is reachable in the staging repository only from its integration refs (the
        # batches retargeted onto it), not from a branch, as the remote editor's ensure_base also fetches.
        git('fetch', '--quiet', 'origin', '+refs/heads/*:refs/remotes/origin/*',
            '+refs/vizier/integration/*:refs/remotes/origin/integration/*')
        if subprocess.run(('git', '-C', str(tree), 'cat-file', '-e', f'{base}^{{commit}}'),
                          capture_output=True).returncode != 0:
            # advance-base only needs the commit in the staging repository's object store, where no ref may
            # name it yet (2026-10-15, 98d6bfdb47): fetch that exact commit from the local repository.
            git('fetch', '--quiet', '--upload-pack', 'git -c uploadpack.allowAnySHA1InWant=true upload-pack',
                'origin', base)
        git('checkout', '--quiet', '--force', '--detach', base)
        git('clean', '-fdq')   # ignored files stay: the snapshots below
        (tree / SNAPSHOTS).mkdir(parents=True, exist_ok=True)
        for source in sorted(Path(snapshots).glob('*')):
            target = tree / SNAPSHOTS / source.name
            if source.is_file() and not target.exists():
                shutil.copy2(source, target)
        if output.exists():
            shutil.rmtree(output)
        subprocess.run((sys.executable, str(tree / 'scripts/migration-reports.py'), 'report',
                        *([] if compile else ['--no-compile']), '--output', str(output)),
                       check=True, capture_output=True, cwd=tree)
        subprocess.run((sys.executable, str(tree / 'scripts/migration-template-convert.py'), 'plan', '--all',
                        '--output', str(output / PLAN)), check=True, capture_output=True, cwd=tree)
        for name in (REPORT, PLAN, FORMS, DEFINITIONS):
            value = json.loads((output / name).read_text())
            if name == DEFINITIONS and 'base' not in value:
                # A base whose report predates the definition kind (2026-10-16) writes no base; the tree it ran
                # in is the base, so stamp it rather than fail every kind's refresh until the base advances.
                value['base'] = base
                (output / name).write_text(json.dumps(value, indent=1, sort_keys=True) + '\n')
            if value.get('base') != base:
                raise ValueError(f'{name} names base {value.get("base")}, not {base}')
        for name in (REPORT, PLAN, FORMS, DEFINITIONS):
            (output / name).replace(intake / name)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        detail = getattr(error, 'stderr', None)
        message = (detail.decode(errors='replace')[-500:] if isinstance(detail, bytes) and detail else str(error))
        _write_status(intake, {**refresh_status(intake), 'state': 'failed', 'base': base,
                               'finished_at': time.time(), 'error': message[:500]})
        return 1
    _write_status(intake, {**refresh_status(intake), 'state': 'done', 'base': base, 'finished_at': time.time()})
    return 0


def candidates(units, order):
    """Report units with exemplars, the priority units first in their order, then the report's rank."""
    usable = [unit for unit in units if unit.get('exemplar_cards')]
    first = {unit: index for index, unit in enumerate(order)}
    ranked = sorted(enumerate(usable), key=lambda item: (first.get(item[1]['unit'], len(first)), item[0]))
    return [unit for _, unit in ranked]


def support_path(card):
    oracle = card['oracle_id']
    return f"fixtures/card-support/{card['set']}/cards/{oracle[:2]}/{oracle}.json"


def touched(unit):
    """What a template unit reads as its specification and a later conversion rewrites: the exemplars' hand
    cases and support records. A definition unit has no such specification: its proof reads the consumers'
    cases from whatever tree it runs on, so nothing here holds it."""
    if unit.get('group'):
        return set()
    cases = {path for path in unit.get('exemplar_cases', ())} | set(unit.get('owners', ()))
    cases |= {path[:-4] + '.check' for path in cases if path.endswith('.mtg')}
    return cases | {support_path(card) for card in unit['exemplar_cards']}


def in_flight(db):
    """(job, candidate) for every packet not yet released."""
    return [(json.loads(job), json.loads(candidate) if candidate else None) for job, candidate in db.execute(
        "SELECT job, candidate FROM packets WHERE status != ?", (DONE,))]


def overlap(unit, flying, repo=None):
    """Why `unit` must wait for an in-flight packet, or None. Only an exemplar is held: a card packet still
    changing one changes the specification the template is written against. A text form also waits while an
    in-flight packet changes one of its owner files, where its edit would conflict; a definition only while one
    holds a consumer of a moved variant or constructs a moved variant (`definition_overlap`, reading candidate
    diffs from `repo`, the staging repository). Everything else is the integrator's to merge (design: integrate,
    don't lock)."""
    if unit.get('group'):
        return definition_overlap(unit, flying, repo)
    paths = touched(unit)
    owners = set(unit.get('owners', ()))
    oracles = {card['oracle_id'] for card in unit['exemplar_cards']}
    for job, candidate in flying:
        if oracles & {card['oracle_id'] for card in job.get('cards', ())}:
            return f"{job['job_id']} holds an exemplar card"
        changing = set((candidate or {}).get('changed_paths', ())) | set(job.get('path_grant', {}).get('exact', ()))
        if owners & changing:
            return f"{job['job_id']} changes one of its owner files"
        if paths & changing:
            return f"{job['job_id']} changes an exemplar's case or support record"
    return None


DIFF_SECONDS = 60


def constructs(repo, candidate, enum, variants):
    """(variant, path) when the candidate's added lines construct or match one of `variants` (`Enum::V`, or a
    bare `V {` / `V(`), or None: the one change in flight a fold cannot merge around. Unreadable diffs (no
    repository, no commit yet, a missing object) construct nothing: nothing to inspect is not a hold."""
    commit, base = (candidate or {}).get('commit'), (candidate or {}).get('base_commit')
    if not repo or not commit or not base or not any(str(path).startswith('crates/')
                                                     for path in candidate.get('changed_paths') or ()):
        return None
    try:
        result = subprocess.run(('git', '-C', str(repo), 'diff', '--unified=0', '--no-color', '--no-ext-diff',
                                 f'{base}..{commit}', '--', 'crates'), capture_output=True, text=True,
                                errors='replace', timeout=DIFF_SECONDS)
    except (OSError, subprocess.SubprocessError):
        return None
    if result.returncode != 0:
        return None
    names = '|'.join(re.escape(v) for v in variants)
    pattern = re.compile(rf'\b{enum}::(?:{names})\b|\b(?:{names})\s*[({{]')
    path = None
    for line in result.stdout.splitlines():
        if line.startswith('+++ '):
            path = line[4:].removeprefix('b/')
        elif line.startswith('+') and not line.startswith('+++'):
            match = pattern.search(line)
            if match:
                found = re.search(names, match.group(0)).group(0)
                return found, path
    return None


def definition_overlap(unit, flying, repo=None):
    """Why a definition group must wait, or None: an in-flight packet holds a consumer of a moved variant (the
    one card whose compile path the fold changes; the owner's other consumers are proved, not held), or an
    in-flight candidate adds a construction or match of a moved variant, which the fold would remove from under
    it (`constructs`, read from the staging repository's candidate commits).

    The first live day (2026-10-17, main 89e3ac9d93) held all thirteen groups forever: every group's twelve
    exemplars met some in-flight card packet, and its owners included the enum's source, the hash adapters and
    the compiler's walkers, which most of the sixty in-flight foundations touch. Files are the integrator's to
    merge (integrate, don't lock); only a new use of a variant that is about to disappear is held."""
    group = unit['group']
    moved = set(group['consumers'])
    held = {card['oracle_id']: card['name'] for card in unit['exemplar_cards'] if card['name'] in moved}
    variants = [row['variant'] for row in group['moved']]
    enum = contract.DEFINITION_ENUMS[group['kind']]
    for job, candidate in flying:
        cards = {card['oracle_id'] for card in job.get('cards', ())} & set(held)
        if cards:
            name = held[sorted(cards)[0]]
            return f"{job['job_id']} holds {name}, a consumer of a moved variant"
        found = constructs(repo, candidate, enum, variants)
        if found:
            variant, path = found
            return f"{job['job_id']} constructs or matches {enum}::{variant} in {path}"
    return None


def text_forms(report_value):
    """The subsumed, then portable, forms with owners and exemplars as planner units, most clauses first."""
    found = []
    for form, row in report_value['forms'].items():
        if row.get('status') not in FORM_ORDER or not row.get('owners') or not row.get('exemplar_cards'):
            continue
        exact = sorted({*row['owners'], DIALECT})
        if len(exact) > contract.GRANT_PATHS:
            continue
        found.append({'unit': form, 'status': row['status'], 'uses': row['uses'], 'owners': row['owners'],
                      'examples': row.get('examples', []), 'exemplar_cards': row['exemplar_cards'],
                      'exemplar_cases': []})
    return sorted(found, key=lambda unit: (FORM_ORDER.index(unit['status']), -unit['uses'], unit['unit']))


TEXT_FORM_SPEC = '''Text-form migration, representation only. The compiler reads {uses} supported clause(s) with the \
syntax form `{form}` ({status}: {why}). Examples: {examples}. Move those clauses onto the shared selector \
grammar: delete the form's branch so the general form reads them, or, when the general form cannot read one yet, \
extend the general form or the game's dialect rows ({dialect}) so it does. No compiled program may change.
Run `migration-context`, then `migration-check`: it compiles the whole supported pack with this tree and requires \
the identical catalog the base's pack carries, and no supported clause read by `{form}` any more. Then the exit \
sequence: check, gates, audit, result. If a clause cannot move without changing its program, return needs_review \
naming the cards.'''


def definition_groups(report_value):
    """The report's consolidation groups a packet can fold, as planner units, in the report's order.

    Offered: a group with a generic owner (`target`) whose fold is representation-only (an `EffectSpec` group
    with no owner under a serialized boundary), with exemplar cards to prove it on and at most GRANT_PATHS owner
    files for its exact grant. An encoding-changing group (every `ActionKind` group) waits for a declared format
    step; a group without a generic owner has nothing to fold into."""
    found = []
    for group in report_value['groups']:
        if (not group.get('target') or not group['encoding']['representation_only']
                or not group.get('exemplar_cards') or not group.get('owners')
                or len(group['owners']) > contract.GRANT_PATHS):
            continue
        found.append({'unit': group['subject'], 'group': group, 'owners': group['owners'],
                      'exemplar_cards': group['exemplar_cards'], 'exemplar_cases': []})
    return found


DEFINITION_SPEC = '''Definition migration, representation only: fold {moved} into {target} ({kind}, {confidence} \
name match; the report's suggestion, not a design). The moved variant(s) each compile one supported card: {consumers}. \
Give the generic owner the parameter (an operand, an option, a boundary) that the one-off spelled as a type, so the \
single-consumer variant(s) disappear from `{enum_file}` and from every constructor, match, lowering and hash adapter, \
and the lowering still emits the identical programs. The hash adapters keep every existing tag: the moved variant's \
tag becomes the tag of the owner's new form. Place a game-neutral verb as an EffectPrimitive by the placement rubric.
Run `migration-context` first, then `migration-check`: the static predictor (the moved variants are gone and no \
Rust source constructs or matches them; no serialized-boundary path changed), the supported pack's identical catalog \
and per-card evidence hashes, and the paired full-state proof over every case of the group's consumers, natively \
and through PlayerView, against the base tree. Then the exit sequence: check, gates, audit, result. If the fold needs \
a behaviour change, return needs_review naming the cards; if it needs a codec tag, a wire or a state-schema change, \
return needs_foundation naming the boundary.'''


def definition_job(base, unit, manifest_path, report_digest):
    """A Sol packet that folds one consolidation group into its generic owner, under an open grant.

    The grant is open (Sol holds capability by policy; design/serialized-boundary-admission.md, tier 2): a fold
    touches every constructor, match and hash adapter of the moved variants, which a text search predicts but
    cannot enumerate (aliases, brace imports, helpers, the tests that move with them, a primitive the placement
    rubric puts in vizier-content-text), and the first live template unit (2026-10-15) showed what an exact grant
    computed by search costs: a refused edit and a parked turn. The exact list names the owners the report found,
    the enum's source is required (every fold changes it), and the diff rule still refuses every serialized
    boundary path, since the packet claims none."""
    group = unit['group']
    subject = contract.migration_subject('definition', unit['unit'])
    enum_file = contract.DEFINITION_SOURCES[group['kind']]
    enum = contract.DEFINITION_ENUMS[group['kind']]
    moved = ', '.join(f"`{enum}::{row['variant']}`" for row in group['moved'])
    consumers = ', '.join(f"{row['variant']}: {', '.join(row['consumers'])}" for row in group['moved'])
    spec = DEFINITION_SPEC.format(moved=moved, target=f"`{enum}::{group['target']['variant']}`", kind=group['kind'],
                                  confidence=group.get('confidence') or 'weak', consumers=consumers[:900],
                                  enum_file=enum_file)
    exact = sorted({*group['owners'], enum_file})
    exemplars = [{'name': card['name'], 'oracle_id': card['oracle_id'], 'set': card['set']}
                 for card in unit['exemplar_cards'][:contract.MIGRATION_EXEMPLARS]]
    return {
        'contract': contract.JOB_CONTRACT, 'schema_version': 1,
        'job_id': job_id('definition', subject, base, report_digest), 'base_ref': base,
        'set_code': contract.MIGRATION_SET, 'job_kind': contract.MIGRATION_KIND, 'route': 'B',
        'delivery_scope': 'engine-local', 'cards': [], 'examples': [],
        'capability_id': f'migration.definition.{subject}', 'contract_spec': spec[:4000],
        'claims': {'semantic': [f'migration:definition:{subject}'], 'source_domains': ['migration.definition'],
                   'serialized_boundaries': []},
        'path_grant': {'exact': exact, 'required': [enum_file], 'roots': list(contract.OPEN_GRANT_ROOTS),
                       'max_changed_files': contract.OPEN_GRANT_MAX_FILES},
        'evidence': {'compiler_tests': [], 'foundation_cases': [], 'set_cases': [], 'roundtrip_tests': [],
                     'runtime_tests': [], 'performance_workloads': []},
        'dependencies': [],
        'execution_profile': PROFILE,
        'migration': {'kind': 'definition', 'subject': subject, 'unit': unit['unit'], 'exemplars': exemplars,
                      'exemplar_cases': [], 'manifest': str(manifest_path), 'report_digest': report_digest,
                      'base': base, 'group': contract.definition_group(group)},
    }


def text_form_job(base, unit, manifest_path, report_digest):
    """A Luna packet that moves one syntax form's clauses onto the selector grammar, under an exact grant."""
    subject = contract.migration_subject('text-form', unit['unit'])
    owners = unit['owners']
    sources = [path for path in owners if not path.endswith('_tests.rs') and '/tests/' not in path] or owners
    why = ('a general form already reads every clause to the identical ability' if unit['status'] == 'subsumed'
           else 'a general form reads some of its clauses')
    spec = TEXT_FORM_SPEC.format(uses=unit['uses'], form=unit['unit'], status=unit['status'], why=why,
                                 examples='; '.join(unit['examples'][:3])[:600], dialect=DIALECT)
    exact = sorted({*owners, DIALECT})
    return {
        'contract': contract.JOB_CONTRACT, 'schema_version': 1,
        'job_id': job_id('text-form', subject, base, report_digest), 'base_ref': base,
        'set_code': contract.MIGRATION_SET, 'job_kind': contract.MIGRATION_KIND, 'route': 'B',
        'delivery_scope': 'engine-local', 'cards': [], 'examples': [],
        'capability_id': f'migration.text-form.{subject}', 'contract_spec': spec[:4000],
        'claims': {'semantic': [f'migration:text-form:{subject}'], 'source_domains': ['migration.text-form'],
                   'serialized_boundaries': []},
        'path_grant': {'exact': exact, 'required': sorted(sources), 'max_changed_files': len(exact)},
        'evidence': {'compiler_tests': [], 'foundation_cases': [], 'set_cases': [], 'roundtrip_tests': [],
                     'runtime_tests': [], 'performance_workloads': []},
        'dependencies': [],
        'migration': {'kind': 'text-form', 'subject': subject, 'unit': unit['unit'],
                      'exemplars': unit['exemplar_cards'], 'exemplar_cases': [], 'manifest': str(manifest_path),
                      'report_digest': report_digest, 'base': base},
    }


def build_job(base, kind, unit, manifest, manifest_path, report_digest):
    if kind == 'template':
        return conversion_job(base, unit, manifest_path, report_digest)
    if kind == 'text-form':
        return text_form_job(base, unit, manifest_path, report_digest)
    if kind == 'definition':
        return definition_job(base, unit, manifest_path, report_digest)
    subject = contract.migration_subject(kind, unit['unit'])
    exemplars = [{'name': card['name'], 'oracle_id': card['oracle_id'], 'set': card['set']}
                 for card in unit['exemplar_cards'][:contract.MIGRATION_EXEMPLARS]]
    cases = sorted(unit.get('exemplar_cases', ()))[:48]
    names = ', '.join(card['name'] for card in exemplars)
    spec = SPEC.format(unit=unit['unit'][:300], count=unit.get('completes_hand_cased', len(exemplars)),
                       names=names[:900], registry=REGISTRY, drops=DROPS)
    identity = job_id(kind, subject, base, report_digest)
    return {
        'contract': contract.JOB_CONTRACT, 'schema_version': 1, 'job_id': identity, 'base_ref': base,
        'set_code': contract.MIGRATION_SET, 'job_kind': contract.MIGRATION_KIND, 'route': 'B',
        'delivery_scope': 'engine-local', 'cards': [], 'examples': [],
        'capability_id': f'migration.{kind}.{subject}', 'contract_spec': spec[:4000],
        'claims': {'semantic': [f'migration:{kind}:{subject}'], 'source_domains': [f'migration.{kind}'],
                   'serialized_boundaries': []},
        # A unit may need a new shape or derivation in the class generator, which the open roots do not reach:
        # the same modules and tests a family foundation's template may change (2026-10-15, the first live unit).
        'path_grant': {'exact': sorted({REGISTRY, DROPS, *foundation_template.PATHS}), 'required': [REGISTRY],
                       'roots': list(contract.OPEN_GRANT_ROOTS),
                       'max_changed_files': contract.OPEN_GRANT_MAX_FILES},
        'evidence': {'compiler_tests': [], 'foundation_cases': [], 'set_cases': [], 'roundtrip_tests': [],
                     'runtime_tests': [], 'performance_workloads': []},
        'dependencies': [],
        'execution_profile': PROFILE,
        'migration': {'kind': kind, 'subject': subject, 'unit': unit['unit'], 'exemplars': exemplars,
                      'exemplar_cases': cases, 'manifest': str(manifest_path), 'report_digest': report_digest,
                      'base': base},
    }


def conversion_job(base, unit, manifest_path, report_digest):
    """A deterministic conversion of one card's hand cases into its template instances
    (card_agent_migration_conversion)."""
    import card_agent_migration_conversion as conversion

    subject = contract.migration_subject('template', unit['unit'])
    identity = job_id('template', subject, base, report_digest)
    names = ', '.join(sorted({f"{card['name']} ({card['set']})" for card in unit['exemplar_cards']}))
    return {
        'contract': contract.JOB_CONTRACT, 'schema_version': 1, 'job_id': identity, 'base_ref': base,
        'set_code': contract.MIGRATION_SET, 'job_kind': contract.MIGRATION_KIND, 'route': 'B',
        'delivery_scope': 'engine-local', 'cards': [], 'examples': [],
        'capability_id': f'migration.template.{subject}',
        'contract_spec': (f'Template conversion, no model: replace the hand-written set cases of {names} with the '
                          'template instances and generated cases this assignment lists exactly, delete the hand '
                          'cases, and promote each record to cite them. Refused unless the generated cases cover '
                          'every rule the hand cases covered.')[:4000],
        'claims': {'semantic': [f'migration:template:{subject}'], 'source_domains': ['migration.template'],
                   'serialized_boundaries': []},
        'path_grant': conversion.path_grant(unit['exemplar_cards'], unit['conversion']),
        'evidence': conversion.evidence(unit['conversion']),
        'dependencies': [],
        'execution_profile': PROFILE,
        'migration': {'kind': 'template', 'subject': subject, 'unit': unit['unit'],
                      'exemplars': unit['exemplar_cards'], 'exemplar_cases': unit['exemplar_cases'],
                      'conversion': unit['conversion'], 'manifest': str(manifest_path),
                      'report_digest': report_digest, 'base': base},
    }


def manifest_for(base, kind, unit, report_value, report_digest):
    subject = contract.migration_subject(kind, unit['unit'])
    value = {'contract': MANIFEST_CONTRACT, 'job_id': job_id(kind, subject, base, report_digest), 'base': base,
             'kind': kind,
             'subject': subject, 'unit': unit,
             'report': {'base': report_value['base'], 'digest': report_digest}}
    return {**value, 'digest': digest(value)}


def _migrations(db):
    rows = db.execute("SELECT id, status, job FROM packets WHERE id LIKE ?", (PREFIX + '%',)).fetchall()
    return [(identity, status, json.loads(job)) for identity, status, job in rows]


def tick(database, intake, max_migrations, *, manifests, root, legacy=None):
    """One planner pass. `intake` holds the reports; `manifests` receives the frozen manifests editors read;
    `root` is the pinned checkout whose priority policy orders candidates; `legacy` is the resource coordinator
    the packets' fences bind them to."""
    if not settings_ok({'intake': str(intake), 'max_migrations': max_migrations}):
        raise ValueError(f'migration needs an absolute intake and max_migrations per kind in [0, {MAX_PER_KIND}], '
                         f'nonzero only for {", ".join(PLANNED)}')
    if not any(max_migrations.values()):
        return {'status': 'held', 'reason': 'migration is off (max_migrations 0)'}
    with closing(optimistic_intake.readonly(database)) as db:
        cfg = staging.config(db)
        migrations = _migrations(db)
        flying = in_flight(db)
        backlog = staging.occupancy(db, cfg)
        # Released without an operator's release event: the packet published. One an operator landed on main
        # outside staging published too (card_agent_optimistic_release_landed).
        # One scan of the release events, not one per released packet: on 2026-10-25 the 118 scans took 8 s a tick.
        from card_agent_optimistic_release import LANDED_EVENT
        operator_released = {row[0] for row in db.execute(
            "SELECT json_extract(payload,'$.job_id') FROM history WHERE kind LIKE 'packet-released-%' AND kind!=?",
            (LANDED_EVENT,))}
        published = {identity for identity, status, _ in migrations
                     if status == DONE and identity not in operator_released}
    base = cfg['base']
    live = [job for _, status, job in migrations if status != DONE]
    report_ = {'status': 'held', 'in_flight': len(live)}
    if cfg['paused']:
        return {**report_, 'reason': 'staging is paused'}
    reasons = []
    for kind in PLANNED:
        limit = max_migrations.get(kind, 0)
        flying_kind = [job for job in live if job['migration']['kind'] == kind]
        if limit == 0:
            continue
        if len(flying_kind) >= limit:
            reasons.append(f'{len(flying_kind)} {kind} packet(s) in flight, at max_migrations {limit}')
            continue
        # Staging admits nothing to a lane at its bound; the campaign waits on the same bounds. Hold the kind
        # rather than fail the driver's operation (2026-10-16: the first enabled text-form tick raised
        # "consolidation backlog capacity reached" with 57 reviewed packets, and the supervisor opened a driver
        # incident). A full model lane holds the kinds that join model batches; conversions keep planning.
        lane = backlog[LANE[kind]]
        if lane['retained'] >= lane['capacity']:
            reasons.append(f'{kind}: {CAPACITY} ({LANE[kind]} lane {lane["retained"]} of {lane["capacity"]})')
            continue
        value, report_digest = report(intake, kind)
        if value is None or value['base'] != base:
            # A report of another base ranks units that base may already template: wait for this base's.
            refreshing = refresh(intake, cfg['repo'], base, Path(root) / SNAPSHOTS,
                                 compile=max_migrations.get('text-form', 0) > 0)
            reasons.append((f'no {REPORTS[kind]} in the migration intake yet' if value is None else
                            f'the {kind} report is of {value["base"][:9]}, not the staging base {base[:9]}')
                           + f' ({refreshing["refresh"]})')
            report_.update(refreshing)
            continue
        # A subject in flight waits; so does one admitted from this same report, published or released: planning
        # it again from the report that produced it would repeat the packet. A published subject is done for
        # good: a later report still listing it (a shape whose kinds leave some cards out) would plan a packet
        # whose acceptance can never pass (2026-10-16, the two-color mana unit admitted again after it published).
        busy = {job['migration']['subject'] for identity, status, job in migrations
                if status != DONE or job['migration']['report_digest'] == report_digest
                or identity in published}
        waiting = []
        units = (candidates(value['units'], priority(root).get(kind, [])) if kind == 'template-unit'
                 else conversions(value) if kind == 'template' else text_forms(value) if kind == 'text-form'
                 else definition_groups(value))
        for unit in units:
            subject = contract.migration_subject(kind, unit['unit'])
            if subject in busy:
                continue
            why = overlap(unit, flying, cfg['repo'])
            if why:
                waiting.append({'unit': unit['unit'][:120], 'reason': why})
                continue
            try:
                admitted = admit(database, base, kind, unit, value, report_digest, Path(manifests), legacy)
            except ValueError as error:
                if not str(error).startswith(WAIT):
                    raise
                # The backlog filled, or staging paused or moved its base, between the read above and this
                # writer: hold, as above.
                return {**report_, 'reason': str(error)}
            return {**admitted, 'in_flight': len(live) + 1, **({'waiting': waiting[:4]} if waiting else {})}
        reasons.append(f'no {kind} unit is free' + (f' ({len(waiting)} wait on in-flight exemplars)' if waiting else ''))
    return {**report_, 'reason': '; '.join(reasons) or 'no planned kind has a slot'}


def admit(database, base, kind, unit, report_value, report_digest, manifests, legacy):
    manifest = manifest_for(base, kind, unit, report_value, report_digest)
    identity = manifest['job_id']
    manifests.mkdir(parents=True, exist_ok=True)
    path = manifests / f'{identity}.json'
    encoded = json.dumps(manifest, sort_keys=True, indent=2) + '\n'
    if path.exists() and path.read_text() != encoded:
        raise ValueError('frozen migration manifest changed for ' + identity)
    path.write_text(encoded)
    job = build_job(base, kind, unit, manifest, path.resolve(), report_digest)
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        staging.admit_in_transaction(db, job)
        if not db.execute("SELECT 1 FROM history WHERE kind=? AND json_extract(payload,'$.job_id')=?",
                          (APPROVED, identity)).fetchone():
            staging.record(db, APPROVED, {'contract': CONTRACT, 'job_id': identity, 'job_digest': staging.digest(job),
                                          'manifest': str(path.resolve()), 'manifest_digest': manifest['digest']})
        if legacy:
            record_fence(db, legacy, identity, job)
    return {'status': 'admitted', 'job_id': identity, 'kind': kind, 'unit': unit['unit'][:120],
            'exemplars': len(job['migration']['exemplars'])}


def approval(db, identity, job, job_digest):
    """The dispatch approval of migration packet `identity`, or ValueError: dispatch's counterpart of a cohort's
    intake. It holds while the admission record matches the exact assignment and its frozen manifest is unchanged."""
    if job.get('job_kind') != contract.MIGRATION_KIND or job.get('cards'):
        raise ValueError('only a card-less migration carries a migration approval')
    records = [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.job_id')=?", (APPROVED, identity))]
    if len(records) != 1 or records[0]['job_digest'] != job_digest:
        raise ValueError('migration lacks its unique admission approval')
    record = records[0]
    path = Path(job['migration']['manifest'])
    if record['manifest'] != str(path) or not path.is_file():
        raise ValueError('migration lost its frozen manifest')
    manifest = json.loads(path.read_text())
    if (manifest.get('digest') != record['manifest_digest']
            or digest({k: v for k, v in manifest.items() if k != 'digest'}) != manifest['digest']
            or manifest['job_id'] != identity or manifest['base'] != job['base_ref']
            or manifest['subject'] != job['migration']['subject']
            or manifest['report']['digest'] != job['migration']['report_digest']):
        raise ValueError('migration manifest changed since admission')
    return {'manifest_digest': record['manifest_digest']}


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description='Refresh the migration intake\'s unit report at a base.')
    commands = parser.add_subparsers(dest='command', required=True)
    command = commands.add_parser('refresh')
    for name in ('--intake', '--repo', '--base', '--snapshots'):
        command.add_argument(name, required=True)
    command.add_argument('--compile', action='store_true')
    arguments = parser.parse_args()
    raise SystemExit(run_refresh(arguments.intake, arguments.repo, arguments.base, arguments.snapshots,
                                 arguments.compile))
