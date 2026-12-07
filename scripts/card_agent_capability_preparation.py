"""Prepare fresh class routing outside coordinator transactions.

Catalog inputs may be cached. Class decisions belong only to this operation;
the scheduler must recheck its base, exclusions, ownership and capacity before
using the prepared jobs. This module writes no cases, support or coordinator data.

A caller that repeats the same plan may retain denials between its operations.
The driver's campaign plans on every tick, and a denied candidate stays
unstaged until a review packet takes it, so each tick re-ran the accepted-base
proof for the same denials: about 270 seconds of fresh-checkout rebuild ahead
of dispatch. A retained denial sends the card to the review packet any
uncovered card gets; it never admits one, and admission is executed afresh for
every operation. A denial is keyed by the accepted base, its policy and the
exact card row, and expires, because an adapter replaced during a run denies
rather than raising. Operations that do not ask for retention run every proof.

Class admission `on-change` re-promotes by class sweep instead. Proving the
whole corpus on every plan took over half an hour, so the driver turned class
admission off and promotion became a manual bulk job. A card's class decision
changes only when what decides it changes: the feature registry, the template
foundation cases, the class generator or the class compiler. So a sweep proves
every candidate once for each digest of those inputs at the accepted base
(`class_inputs`) and retains each decision, admission and generated files
included, until a published batch changes the digest. Later plans prove only
cards the sweep has not seen. A retained admission only schedules a template
packet: its no-model execution proves the card afresh at the packet's own base
and fails it if the decision changed, and the packet reaches main only through
the integrator's gate and publication like any other.

One sweep is one accepted-base checkout. The corpus holds 2,190 unverified
parsed Oracle cards in 3,798 printings, the deepest reprinted in 39 sets, and a
request once took distinct Oracle IDs, so a sweep was 39 requests, each with
its own fresh clone, corpus preparation and adapter rebuild: about four minutes
apiece, seconds of it proof. A request now takes printings and proves each
Oracle card once (`card_class_admission`), so the corpus is one request, and
the sweep issues its requests through one `session`.

Inside the driver's loop the sweep runs on a thread and the campaign is held
until it finishes, so dispatch keeps ticking; a single tick waits for it, since
a process that exits before the thread finishes would start it over next time.
"""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import time

import card_agent_proven_features as features
import card_class_admission as admission
import card_agent_class_assignment as templates


def batches(frames):
    """Every parsed printing of the frames in set order, in requests of at most `MAX_CARDS` printings."""
    result = []
    for code, frame in frames.items():
        excluded = set(frame['excluded'])
        for identity in frame['candidate_ids']:
            if identity in excluded or frame['audited'][identity]['status'] != 'parsed':
                continue
            card = frame['sources'][identity]
            if card.get('set') != code:
                raise ValueError('accepted class candidate names another set')
            if not result or len(result[-1]) >= admission.MAX_CARDS:
                result.append([])
            result[-1].append(card)
    return result


DENIAL_SECONDS = 3600
DENIAL_ENTRIES = 4096
_DENIED: dict[tuple, float] = {}
_now = time.monotonic


def forget_denials():
    _DENIED.clear()


def _denial(repo, base, encoded_policy, card):
    row = json.dumps(card, sort_keys=True, separators=(',', ':')).encode('utf-8')
    return (str(Path(repo).resolve()), base, hashlib.sha256(encoded_policy).hexdigest(),
            hashlib.sha256(row).hexdigest())


def _deny(key, now):
    _DENIED[key] = now + DENIAL_SECONDS
    if len(_DENIED) > DENIAL_ENTRIES:
        for stale in [entry for entry, expiry in _DENIED.items() if expiry <= now]:
            del _DENIED[stale]
        while len(_DENIED) > DENIAL_ENTRIES:
            del _DENIED[min(_DENIED, key=_DENIED.get)]


ON_CHANGE = 'on-change'
MODES = (True, False, ON_CHANGE)
# What decides a card's class admission besides the engine the template cases run on.
CLASS_SOURCES = ('policy/proven-features.json', 'scripts/card_agent_proven_features.py',
                 'scripts/card_class_cases.py', 'scripts/card_class_numeric.py', 'scripts/card_class_shapes.py',
                 'scripts/card_class_triggers.py', 'scripts/card_class_equipment.py',
                 'scripts/card_class_mutation.py',
                 'scripts/card_agent_foundation_proof.py',
                 'scripts/card_class_generation.py', 'scripts/card_class_admission.py',
                 'crates/vizier-content-magic-compiler/src/bin/cardpack/class_coverage.rs',
                 'crates/vizier-content-magic/src/activated_shape.rs', 'crates/vizier-content-magic/src/equip_shape.rs')
FOUNDATIONS = 'compliance/cases/foundation'
SWEEP_ENTRIES = 16384
_SWEEP = {'key': None, 'decisions': {}, 'last': None, 'pending': None}
_BACKGROUND = {'enabled': False, 'executor': None}


def _git(repo, *arguments):
    return subprocess.run(('git', *arguments), cwd=repo, check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE).stdout


def class_inputs(repo, base):
    """A digest of what decides class admission at `base`: registry, template cases, generator and compiler.

    Template foundation cases are the ones a substitutable registry entry cites, and the cases every class
    cites without a per-card case; a batch that changes any other foundation or set case leaves it alone.
    """
    from card_agent_foundation_family import committed_entries
    from card_class_cases import CREATURE_PROOF, SUPERTYPE_PROOFS

    cited = {CREATURE_PROOF, *SUPERTYPE_PROOFS.values()}
    for entry in committed_entries(repo, base):
        if entry.get('substitutable') and entry['proof']:
            cited.update(entry['proof'])
    found = subprocess.run(('git', 'grep', '-I', '--full-name', '-e', '^id = "', base, '--', FOUNDATIONS),
                           cwd=repo, check=False, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if found.returncode not in (0, 1):
        raise ValueError('could not read the accepted foundation cases')
    paths = []
    for line in found.stdout.decode().splitlines():
        _, path, text = line.split(':', 2)
        match = re.match(r'id = "([^"]+)";', text)
        if match and match.group(1) in cited and path.endswith('.mtg'):
            paths.extend((path, path[:-4] + '.check'))
    listing = _git(repo, 'ls-tree', base, '--', *CLASS_SOURCES, *sorted(paths))
    return hashlib.sha256(listing).hexdigest()


def forget_sweep():
    _SWEEP.update(key=None, decisions={}, last=None, pending=None)


def sweep_in_background(enabled):
    """Prove a new sweep on a thread and hold the campaign meanwhile; only a long-lived loop may ask for this."""
    _BACKGROUND['enabled'] = bool(enabled)


def last_sweep():
    """What the latest on-change preparation proved: its digest, counts and whether it is still sweeping."""
    return dict(_SWEEP['last']) if _SWEEP['last'] else None


def _printing(card):
    return hashlib.sha256(json.dumps(card, sort_keys=True, separators=(',', ':')).encode('utf-8')).hexdigest()


def _prove(repo, base, rows):
    """Prove `rows` through one checkout; the replies are final only once the session has closed."""
    replies = []
    with admission.session(Path(repo), base) as checkout:
        for start in range(0, len(rows), admission.MAX_CARDS):
            replies.append(checkout.generate(rows[start:start + admission.MAX_CARDS]))
    return replies


def _held(rows):
    from card_agent_lane_admission import PACKET
    return PACKET.Held('class-sweep', 'the class admission sweep is still proving the corpus',
                       digest=_SWEEP['key'][1], printings=len(rows))


def _merge(rows, replies):
    """Retain the replies for the printings `rows` they answered; each reply was validated against its request."""
    decisions = _SWEEP['decisions']
    admitted, generated = {}, {}
    for reply in replies:
        admitted.update(reply['decisions'])
        for code, inventories in reply['generated'].items():
            for identity, inventory in inventories.items():
                generated[(code, identity)] = inventory
    for card in rows:
        identity = card['oracle_id']
        decisions[_printing(card)] = (identity, admitted[identity],
                                      generated[(card['set'], identity)] if admitted[identity] else None)
    last = _SWEEP['last'] if _SWEEP['last'] and _SWEEP['last']['status'] == 'swept' else None
    last = last or {'digest': _SWEEP['key'][1], 'proved': 0, 'admitted': 0}
    last['proved'] += len(admitted)
    last['admitted'] = len({identity for identity, admitted, _ in decisions.values() if admitted})
    _SWEEP['last'] = {**last, 'status': 'swept'}


def _unseen(rows):
    decisions = _SWEEP['decisions']
    unseen = [card for card in rows if _printing(card) not in decisions]
    if len(decisions) + len(unseen) > SWEEP_ENTRIES:
        decisions.clear()   # a bounded sweep proves again rather than growing without limit
        unseen = list(rows)
    return unseen


def _swept(repo, base, rows):
    """Decisions for the printings `rows` at the current class-input digest, proving only what the sweep has not seen.

    Returns ({(set, Oracle ID): admitted}, {(set, Oracle ID): generated inventory}) over `rows`. In the
    driver's loop a needed proof runs on a thread and this raises `Held` until it has finished.
    """
    key = (str(Path(repo).resolve()), class_inputs(repo, base))
    if _SWEEP['key'] != key:
        _SWEEP.update(key=key, decisions={}, last=None, pending=None)
    pending = _SWEEP['pending']
    if pending is not None and pending[0].done():
        _SWEEP['pending'] = None
        _merge(pending[1], pending[0].result())
    unseen = _unseen(rows)
    if unseen and _SWEEP['pending'] is not None:
        raise _held(unseen)
    if unseen and _BACKGROUND['enabled']:
        if _BACKGROUND['executor'] is None:
            from concurrent.futures import ThreadPoolExecutor
            _BACKGROUND['executor'] = ThreadPoolExecutor(max_workers=1, thread_name_prefix='class-sweep')
        _SWEEP['pending'] = (_BACKGROUND['executor'].submit(_prove, repo, base, unseen), unseen)
        _SWEEP['last'] = {'digest': key[1], 'proved': 0, 'admitted': 0, 'status': 'sweeping'}
        raise _held(unseen)
    if unseen:
        _merge(unseen, _prove(repo, base, unseen))
    decisions = _SWEEP['decisions']
    printing = {(card['set'], card['oracle_id']): _printing(card) for card in rows}
    return ({pair: decisions[digest][1] for pair, digest in printing.items()},
            {pair: decisions[digest][2] for pair, digest in printing.items() if decisions[digest][1]})


def prepare(repo, base, raw, *, retain_denials=False, class_admission=True, max_cards=None):
    """Execute the accepted-base owner afresh; never accept a saved pass map.

    Without class admission no class proof runs: every parsed candidate stays
    in the model packets. A campaign over the whole corpus holds thousands of
    parsed candidates, and proving them all on each plan took over half an hour.
    With `on-change` the sweep above proves each candidate once per class-input
    digest and retains the decisions. `max_cards`, the plan's card budget, bounds each class packet.
    """
    if class_admission not in MODES:
        raise ValueError('class admission is on, off or on-change')
    from card_agent_optimistic_capability import FamilyPolicy, candidates, foundations, jobs
    from card_agent_contract import parse_job

    inputs, frames, verified, encoded_policy = raw
    if not isinstance(encoded_policy, bytes) or len(encoded_policy) > features.MAX_BYTES:
        raise ValueError('capability preparation needs a bounded accepted feature policy')
    policy = FamilyPolicy.from_entries(features.decode(json.loads(encoded_policy)))
    admitted = {code: set() for code in frames}
    generated = {code: {} for code in frames}
    now = _now()
    selected = batches(frames) if class_admission else []
    if class_admission == ON_CHANGE:
        rows = [card for batch in selected for card in batch]
        decisions, inventories = _swept(repo, base, rows)
        for (code, identity), inventory in inventories.items():
            admitted[code].add(identity)
            generated[code][identity] = inventory
        selected = []
    for rows in selected:
        if retain_denials:
            keys = {(card['set'], card['oracle_id']): _denial(repo, base, encoded_policy, card) for card in rows}
            rows = [card for card in rows if _DENIED.get(keys[(card['set'], card['oracle_id'])], now) <= now]
            if not rows:
                continue
        response = admission.generate_at_commit(Path(repo), base, rows)
        decisions = response['decisions']
        for card in rows:
            if decisions[card['oracle_id']]:
                admitted[card['set']].add(card['oracle_id'])
                generated[card['set']][card['oracle_id']] = response['generated'][card['set']][card['oracle_id']]
            elif retain_denials:
                _deny(keys[(card['set'], card['oracle_id'])], now)
    # Class packets fill across sets (card_agent_class_assignment.jobs), each card in its canonical set.
    possible = {job['job_id']: job for job in templates.jobs(base, frames, generated, max_cards)}
    # Model packets group a feature's cards across every set, each identity once under its canonical set. A card
    # admitted to the template path in any set leaves them.
    from card_agent_optimistic_capability import canonical_pool, priority_policy
    pool = canonical_pool(frames, set().union(*admitted.values()))
    # Shared compiler gaps no registered family names become plan-time families: each gets a foundation
    # packet that registers it, and its cards wait on it like any unbuilt family's (card_agent_gap_discovery).
    from card_agent_gap_discovery import base_day, plan_policy
    policy = plan_policy(policy, pool, at=lambda: base_day(repo, base), priority=priority_policy())
    for job in jobs(base, pool, policy=policy):
        possible[job['job_id']] = parse_job(job)
    for job in foundations(base, pool, policy):
        possible[job['job_id']] = parse_job(job)
    ready = {code: sorted(identities) for code, identities in admitted.items() if identities}
    return ({**inputs, 'class_candidates': ready}, possible, verified), policy
