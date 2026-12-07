"""Integrate a batch that only adds cases without a model turn.

A packet that only adds cases changes a case pair per card, the card's support
shard and the set's playtest evidence (`CASES_ONLY_PATHS`), and merges
mechanically: the evidence file is generated and publication regenerates it,
the rest are new files. On 2026-09-23 the model turn was 96% of such a batch's
time and did nothing a script could not: run `--checks narrow` and
`--checks full` and write the report. So the coordinator runs that turn itself,
under the contract a worker's submission meets: an open integration request
(the attestation, the fleet lease and the adoption record all bind to one), the
pre-merge rules, this executor's preflight, the signed evidence bundle the
adoption step verifies, and `accept`'s own checks. Validation and publication
cannot tell the two apart; the history can (`PATH`, `SEALED`, `FALLBACK`).
Whatever fails goes to the model with the failure as feedback, so nothing is
lost, and the model's round starts from the merged tree. With `parallel_lanes`
a cases-only lane batch is dissolved instead and its packets join the next model
batch (card_agent_integrator_needs_model), so the lane is not held by a model round.
"""

from contextlib import closing
from functools import lru_cache
import json
import os
from pathlib import Path
import re
import subprocess
import time
import uuid

import card_agent_integrator_lanes as lanes
import card_agent_integrator_needs_model as needs_model
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_validation_publication as publication
from card_agent_integrator_lease import owned, recover_finished, save
from card_agent_process import observe_groups
from card_agent_paths import ROOT

CAUSE = 'cases-only'
MODEL = 'coordinator-no-model'
PATH = 'integration-path-chosen'
SEALED = 'integration-sealed-without-model'
FALLBACK = 'integration-no-model-fell-back'
STATUS = 'integrating-without-model'
# The coordinator's commit that put the target's characterization baseline back, in the round's request evidence.
BASELINE_RESTORED = 'baseline_restored'
# The coordinator's commit that accepted tests a reviewed commit had accepted, in the round's timing.
SELECTION_REACCEPTED = 'selection_reaccepted'
SELECTION = 'policy/required-tests.json'
CENSUS_REFRESHED = 'census_refreshed'
CENSUS = 'policy/card-scale-middle-tier-census.json'
ARCHITECTURE = 'card-scale-architecture'
IDENTITY = ('-c', 'user.name=Vizier Card Agent', '-c', 'user.email=card-agent@vizier.invalid')
# Every overlap in a cases-only batch is a generated file or a shared claim over one; the text is fixed
# because the check that admits the batch to this path is what makes it true.
RESOLUTION = ("Generated evidence, not a shared implementation: each candidate adds its own cards' rows to the "
              "set's playtest evidence, the pre-merge kept the merged side and the pinned publication proof "
              'regenerates the file. No candidate changed a production owner, so there is nothing to '
              'deduplicate.')


class CheckFailed(Exception):
    """A check of the no-model path failed; `jobs` names the packets that caused it, when the check can tell."""

    def __init__(self, stage, detail, jobs=None):
        self.stage, self.detail, self.jobs = stage, str(detail), jobs
        super().__init__(f'{stage}: {integrator.bounded(detail, 2000)}')


class Held(Exception):
    def __init__(self, resource):
        self.resource = resource
        super().__init__(resource['reason'])


class Superseded(Exception):
    """Main moved before this round's full check passed; the round seals for retarget instead of finishing.

    `moved` names the other lane's publications that moved it (`siblings`, empty
    for a push to main) and the main observed (`observed_main`).
    """

    def __init__(self, moved):
        self.moved = moved
        super().__init__('main moved' + (' by the other lane: ' + ', '.join(moved['siblings']) if moved['siblings']
                                         else ' to ' + moved['observed_main']))


def stale(config, request):
    """Why this round's target is no longer main, or None: the sibling publications that moved it, if any, and main."""
    observed = integrator.remote_main(config)
    if observed == request['target']:
        return None
    return {'siblings': lanes.siblings(config, request['batch'], request['target'], observed) or [],
            'observed_main': observed}


def candidate_paths(repo, candidate):
    """What a reviewed candidate changed, read from Git rather than from the candidate's own listing."""
    return list(changed_paths(str(repo), candidate['base_commit'], candidate['commit']))


@lru_cache(maxsize=4096)
def changed_paths(repo, base, commit):
    # Two commits' diff never changes, and each lane's freezer classifies every reviewed packet each tick.
    return tuple(staging.git(repo, 'diff', '--name-only', '--no-renames', base, commit).splitlines())


def classify(repo, candidate):
    """Why this candidate needs the model, or None when it changed only cases.

    The freezer composes batches by kind with this same verdict (`is_cases_only`),
    so a packet frozen as cases-only is one `ineligible` admits to the path.
    """
    paths = candidate_paths(repo, candidate)
    outside = publication.cases_only_violations(paths)
    if not paths:
        return 'changes nothing'
    if outside:
        return 'changes ' + ', '.join(outside[:6])
    return None


def is_cases_only(repo, candidate):
    return classify(repo, candidate) is None


def ineligible(repo, manifest):
    """Why this batch needs the model, or None when every packet only adds cases."""
    import card_agent_optimistic_retarget as retarget
    import card_agent_optimistic_scope as scope
    if manifest.get(scope.KEY):
        return 'a scope amendment adds witnesses the model writes'
    work = retarget.retained_work(manifest)
    if 'prior_checkpoint_digest' in work:
        return 'the batch continues an unverified model checkpoint'
    if work['prior_commit']:
        # A forward merge of a prior integration inherits that tree; it qualifies only when the prior
        # integration itself changed nothing but cases and the artifacts normalization regenerates.
        changed = staging.git(repo, 'diff', '--name-only', '--no-renames',
                              work['carried']['target'], work['prior_commit']).splitlines()
        outside = [path for path in publication.cases_only_violations(changed)
                   if not any(re.fullmatch(pattern, path) for pattern in publication.GENERATED_PATHS)]
        if outside:
            return 'the prior integration changed ' + ', '.join(outside[:6])
    for packet in manifest['packets']:
        reason = classify(repo, packet['candidate'])
        if reason:
            return f"{packet['job']['job_id']} {reason}"
    return None


def directory(config, batch, number):
    return Path(config['state_dir']) / 'cases-only' / batch / f'round-{number}'


def proposal(root, manifest):
    """The report the proposal contract requires, for the tree as it stands; `full` retargets it after normalization."""
    return {'target': staging.git(root, 'rev-parse', 'HEAD'), 'manifest_digest': staging.digest(manifest),
            'obligations': manifest['obligations'],
            'resolutions': {key: RESOLUTION for key in manifest['overlaps']},
            'remaining_duplication': []}


def reviewed(report):
    """A revalidation round's report: the prior reviewed report, rebound to this tree and manifest."""
    def build(root, manifest):
        return {**report, 'target': staging.git(root, 'rev-parse', 'HEAD'), 'manifest_digest': staging.digest(manifest)}
    return build


def report_builder(config, manifest, cause):
    if cause == lanes.REVALIDATION:
        return reviewed(lanes.prior_report(config, manifest))
    return proposal


def merge(root, manifest, prior=None):
    """Merge every candidate with the pre-merge rules; a real clash is the model's.

    `prior`, a retargeted batch's proposal, is merged first under the same
    rules, so a set's evidence rows that main gained from the other lane and
    the rows this batch holds are both kept.
    """
    from card_agent_integrator_premerge import describe, premerge
    labels = {packet['candidate']['commit']: packet['job']['job_id'] for packet in manifest['packets']}
    if prior:
        labels = {prior: 'retargeted proposal', **labels}
    try:
        if integrator.merging(root):
            staging.git(root, 'merge', '--abort')
        report = premerge(root, list(labels), labels)
        if report['in_progress'] or report['pending']:
            staging.git(root, 'merge', '--abort')
            # The pre-merge tried every candidate it left against the merged tree, so each one clashed;
            # a clash with the retargeted proposal is the whole batch's.
            clashed = [report['in_progress']['candidate'], *report['pending']]
            raise CheckFailed('merge', json.dumps(describe(report), indent=1),
                              None if 'retargeted proposal' in clashed else clashed)
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        raise CheckFailed('merge', str(error)) from error
    return {key: report[key] for key in ('merged', 'already')}


EVIDENCE = re.compile(r'fixtures/cardpacks/sets/([^/]+)-playtest\.evidence')


def records(text, source):
    import card_evidence
    return card_evidence.parse_text(text, source)


def carry_evidence(root, repo, manifest):
    """Put each candidate's rows of the set's aggregate evidence back into the merged tree.

    The pre-merge keeps main's copy of a generated file for publication to
    regenerate, but publication requires a verified card's evidence rows rather
    than regenerating them (`supported_cards`: "verified card ... has no
    aggregate evidence"): the model turn on batch a1d40b98 added 49 such rows
    by hand, and the first rehearsal of this path failed there. Each candidate's
    rows for its own cards are merged in with the aggregate's selected-update
    rule, which also proves the candidate changed no other card's rows.
    """
    import card_agent_contract as contract
    import card_evidence
    from card_agent_integrator_premerge import git as integrator_git
    carried = set()
    job = None
    try:
        for packet in manifest['packets']:
            candidate, job = packet['candidate'], packet['job']
            for path in candidate_paths(repo, candidate):
                found = EVIDENCE.fullmatch(path)
                if not found:
                    continue
                selected = [card['oracle_id'] for card in job['cards'] if contract.card_set(card) == found.group(1)]
                if not selected:
                    raise ValueError(f"{job['job_id']} changed {path} without a card in that set")
                selected = card_evidence.meld_closure(found.group(1), selected, root)
                current = records((root / path).read_text(encoding='utf-8'), path)
                parent = records(staging.git(repo, 'show', f"{candidate['base_commit']}:{path}"), path)
                incoming = records(staging.git(repo, 'show', f"{candidate['commit']}:{path}"), path)
                data = card_evidence.assemble_bytes(card_evidence.merge_selected(current, parent, incoming, selected))
                if data != (root / path).read_bytes():
                    (root / path).write_bytes(data)
                    carried.add(path)
        job = None
        if carried:
            integrator_git(root, 'add', '--', *sorted(carried))
            integrator_git(root, 'commit', '-q', '-m', "Carry each candidate's evidence rows into the merged aggregate\n\n"
                           "The pre-merge kept main's copy of the generated aggregate; publication requires each "
                           "verified card's rows.")
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        if staging.git(root, 'status', '--porcelain'):
            staging.git(root, 'reset', '-q', '--hard')
        raise CheckFailed('merge', f'evidence rows could not be carried into the merged aggregate: {error}',
                          [job['job_id']] if job else None) from error
    return sorted(carried)


def stage(config, batch, number, name, started):
    """Keep the status file current through a long tick, so the dashboard shows what runs."""
    integrator.write_status(config, {'contract': integrator.CONTRACT, 'started_at': started, 'completed_at': None,
                                     'report': {'status': STATUS, 'batch': batch, 'round': number, 'stage': name}})


def environment(where):
    from card_agent_integrator_environment import environment as prepared
    return prepared(where, dict(os.environ))


def integrate(config, batch):
    """Run the no-model path for a batch's first round, or return None when the batch needs the model.

    With `parallel_lanes` a model lineage sealed on an older main also takes
    this path, as a revalidation round with its prior reviewed report.

    Before the round opens, a characterization baseline that an earlier
    normalization recorded is put back to the target's, the rule the model's
    narrow applies (`preflight.restore_target_baseline`); full's refresh proves
    and re-records it. On 2026-10-19 revalidation rounds e27057adb6 and
    7620b0549c each failed narrow on that baseline alone and gave a model a
    turn of an hour or more to make this one commit.
    """
    config = integrator.configuration(config)
    if hold := lanes.model_lane_first(config, batch):
        return {'status': 'held', 'batch': batch, 'reason': hold}
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    manifest = json.loads(row['manifest'])
    reason = ineligible(config['repo'], manifest)
    revalidation = bool(reason) and lanes.revalidates(config, manifest)
    with closing(staging.connect(config['database'])) as db, db:
        staging.record(db, PATH, {'batch': batch,
                                  'path': 'no-model-revalidation' if revalidation else 'model' if reason else 'no-model',
                                  'reason': reason or 'every candidate changed only cases'})
    if reason and not revalidation:
        return None
    root = Path(row['worktree'])
    try:
        merged = merge(root, manifest, lanes.prior_commit(config, manifest))
        if not revalidation:
            merged['carried_evidence'] = carry_evidence(root, config['repo'], manifest)
    except CheckFailed as failure:
        # No round was opened; the model's first round is the ordinary one, with the clash in front of it.
        fell = {'batch': batch, 'round': None, 'stage': failure.stage,
                'error': integrator.bounded(failure.detail, 4000)}
        if failure.jobs:
            fell['jobs'] = failure.jobs
        if (dissolved := needs_model.dissolve(config, batch, fell, [(FALLBACK, fell)])) is not None:
            return dissolved
        with closing(staging.connect(config['database'])) as db, db:
            staging.record(db, FALLBACK, fell)
        return integrator.request(config, batch, 'merge', 'The executor stopped at this merge conflict; finish '
                                  'it and every candidate after it:\n' + failure.detail)
    evidence = {'premerge': merged}
    # A commit on the merged tree, so the request's head, narrow and the signed preflight all bind it.
    if restored := preflight.restore_target_baseline(root, manifest['target']):
        evidence[BASELINE_RESTORED] = restored
    if row['status'] != 'merging':
        with closing(staging.connect(config['database'])) as db, db:
            db.execute("UPDATE batches SET status='merging' WHERE id=?", (batch,))
    cause = lanes.REVALIDATION if revalidation else CAUSE
    opened = integrator.request(config, batch, cause, evidence=evidence, executor=integrator.COORDINATOR)
    if opened['status'] != 'requested':
        return opened
    return run_round(config, batch, opened, manifest, root)


def run_round(config, batch, opened, manifest, root):
    number, cause = opened['round'], opened.get('cause', CAUSE)
    request = {'contract': integrator.CONTRACT, 'batch': batch, 'round': number, 'cause': cause,
               'head': opened['head'], 'target': manifest['target'], 'manifest_digest': staging.digest(manifest),
               'manifest': manifest, 'candidates': [p['candidate']['commit'] for p in manifest['packets']]}
    where = directory(config, batch, number)
    where.mkdir(parents=True, exist_ok=True)
    save(where / 'request.json', request)
    started = time.time()
    build = report_builder(config, manifest, cause)
    try:
        with integrator.operation_released(config):
            report, proof, timing = produce(config, request, root, where, started, build)
    except Held as held:
        return {'status': 'held', 'batch': batch, 'round': number, 'reason': held.resource['reason']}
    except Superseded as superseded:
        return seal_for_retarget(config, batch, number, root, build(root, manifest), superseded.moved, cause)
    except CheckFailed as failure:
        return fall_back(config, batch, number, root, failure, started, cause)
    return seal(config, batch, number, report, proof, {**timing, 'seconds': time.time() - started},
                restored=(opened.get('evidence') or {}).get(BASELINE_RESTORED))


def produce(config, request, root, where, started, build=proposal):
    """Merge state in, checked report and signed evidence out; every check is this executor's own."""
    batch, number = request['batch'], request['round']
    evidence = where / 'preflight'
    adopt, timing = config['adopt_preflight'], {}
    # A round whose target is no longer main stops before each expensive check and seals for retarget: its
    # successor takes another no-model round, where finishing here would only be superseded at the seal.
    if moved := stale(config, request):
        raise Superseded(moved)
    if adopt:
        import card_agent_preflight_signing as signing
        private, public = signing.generate()
    with owned(config, request, where / 'turn-resource.json', stage='preflight', remote_authority=False,
               model=lanes.lease_model(config, batch, MODEL)) as resource:
        if resource['status'] == 'held':
            raise Held(resource)
        request = {**request, 'integration_resource': resource}
        producer = resource['intent']['token']
        if adopt:
            import card_agent_preflight_producers as producers
            registered = producers.register(config, {'resource': resource, 'public_key': public})
            if registered != {'status': 'registered', 'producer': producer, 'public_key': public}:
                raise CheckFailed('producer', 'the coordinator could not register itself as the preflight producer')
        from card_agent_snapshots import materialize
        materialize(ROOT, root, 'cases-only integration')
        stage(config, batch, number, 'narrow', started)
        begun = time.time()
        # A revalidation's merged tree holds main's copy of every artifact the batch's normalization regenerated
        # (the pre-merge keeps the merged side), so its narrow normalizes the tree first, as the model's does
        # (`preflight.normalizes`). Revalidations 30275639 and 3f494393 (2026-10-26) each failed narrow on the
        # stale supported playtest pack, characterization hashes and bench board keys alone, and gave a model
        # round of about two hours to run that normalization. Cases-only rounds change no compiled output.
        options = ({'request': request, 'live': preflight.live_context(config, request)}
                   if request['cause'] == lanes.REVALIDATION else {})
        narrow = preflight.narrow(root, evidence, environment=environment(where), base=request['target'], **options)
        if narrow['status'] != 'passed' and (refreshed := refresh_census(root, narrow, where)):
            timing[CENSUS_REFRESHED] = refreshed
            narrow = preflight.narrow(root, evidence, environment=environment(where), base=request['target'],
                                      **options)
        if narrow['status'] != 'passed' and (accepted := reaccept_selection(config, request, root, narrow, where)):
            timing[SELECTION_REACCEPTED] = accepted
            narrow = preflight.narrow(root, evidence, environment=environment(where), base=request['target'],
                                      **options)
        timing['narrow_seconds'] = time.time() - begun
        save(where / 'narrow.json', narrow)
        if narrow['status'] != 'passed':
            raise CheckFailed('narrow', json.dumps({key: narrow.get(key) for key in
                                                    ('failures', 'failed_tests', 'canceled_tests', 'logs')}, indent=1))
        if moved := stale(config, request):
            raise Superseded(moved)
        report = build(root, request['manifest'])
        stage(config, batch, number, 'full', started)
        begun = time.time()
        with observe_groups() as groups:
            full = preflight.full(config, request, root, report, evidence, remote_authority=False)
        timing['full_seconds'] = time.time() - begun
        save(where / 'full.json', full)
        if full['status'] != 'passed':
            if reply := full.get('checkpoint_reply'):
                # Main moved during the full check: the merged tree seals for retarget rather than going to the
                # model, which could only repeat these checks on the new main.
                raise Superseded(stale(config, request) or {'siblings': [], 'observed_main': reply['continue_on_main']})
            raise CheckFailed('full', json.dumps({key: full.get(key) for key in
                                                  ('failures', 'directory', 'logs')}, indent=1))
        report = full['report']
        if not config['require_preflight']:
            return report, None, timing
        final = preflight.final(config, request, root, report, evidence, remote_authority=False)
        if final['status'] != 'passed':
            raise CheckFailed('final', json.dumps(final.get('failures'), indent=1))
        proof = {'attestation': final['attestation'], 'producer': producer}
        if adopt:
            import card_agent_preflight_bundle as bundle
            checked = Path(full['directory']).resolve()
            proof = bundle.create(checked / 'result.json', request, root, report, producer, private, groups,
                                  checked / ('completed-preflight-' + uuid.uuid4().hex + '.tar'))
            save(checked / 'producer-evidence.json', proof)
            if proof['attestation'] != final['attestation']:
                raise CheckFailed('final', 'the signed preflight differs from the final check')
        return {**report, 'preflight': proof['attestation']}, proof, timing


def accepted_tests(root, commit):
    """The Rust tests `commit`'s accepted selection names; empty when it has none."""
    try:
        value = json.loads(staging.git(root, 'show', f'{commit}:{SELECTION}'))
    except (ValueError, subprocess.SubprocessError):
        return set()
    names = value.get('selected_tests') if isinstance(value, dict) else None
    return set(names) if isinstance(names, list) else set()


def reaccept_selection(config, request, root, narrow, where):
    """Accept the test selection again when narrow failed only on tests a reviewed commit had accepted; the
    commit, or None.

    The accepted selection is a generated file, and the pre-merge keeps the merged side's copy of one, so a
    retargeted proposal or a candidate loses the tests it accepted whenever main changed the file too.
    Revalidation 4fa2a01f7c (2026-10-24) failed narrow on the two tests its prior proposal 4ef2999691 had
    accepted, after a kernel landing changed the selection on main, and gave a model round this one
    commit. A failure besides the selection, a removed test, a declared test the selection lacks or an added
    test no reviewed commit accepted stays the model's, as does a rewrite that changes anything else."""
    failures, selection = narrow.get('failures') or [], narrow.get('test_selection') or {}
    added = set(selection.get('added') or ())
    if (not added or selection.get('removed') or selection.get('declared_missing')
            or any(failure.get('check') != 'test-selection' for failure in failures)):
        return None
    commits = [packet['candidate']['commit'] for packet in request['manifest']['packets']]
    if prior := lanes.prior_commit(config, request['manifest']):
        commits.append(prior)
    reviewed = set().union(*(accepted_tests(root, commit) for commit in commits))
    if not added <= reviewed:
        return None
    before = accepted_tests(root, 'HEAD')
    try:
        with (where / 'selection-reaccept.log').open('w') as log:
            code = subprocess.run(('python3', 'scripts/accept-rust-test-selection.py'), cwd=root, stdout=log,
                                  stderr=subprocess.STDOUT, env=environment(where), timeout=3600).returncode
        after = set(json.loads((Path(root) / SELECTION).read_text(encoding='utf-8'))['selected_tests'])
        changed = staging.git(root, 'diff', '--name-only', 'HEAD').splitlines()
        untracked = staging.git(root, 'ls-files', '--others', '--exclude-standard').splitlines()
        if code or before - after or not after - before <= reviewed or changed != [SELECTION] or untracked:
            raise ValueError('the selection changed beyond the reviewed additions')
        staging.git(root, 'add', SELECTION)
        staging.git(root, *IDENTITY, 'commit', '-q', '-m', 'Accept the Rust test selection')
        return staging.git(root, 'rev-parse', 'HEAD')
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        # The worktree goes back to HEAD; narrow's own failure stands for the model.
        staging.git(root, 'reset', '-q', '--hard', 'HEAD')
        staging.git(root, 'clean', '-qfd', '--', 'policy')
        return None


def refresh_census(root, narrow, where):
    """Regenerate the middle-tier census when narrow's architecture finding clears with it; the commit, or None.

    The census is generated output that publication regenerates, and the pre-merge keeps the merged side's copy,
    so a retargeted proposal inherits main's census without the cards the batch supports. Revalidation b1b99c9439
    (2026-10-25) failed narrow on 42 missing supported identities and gave a model round the one regenerated file.
    The refresh stands only when the architecture check then passes and the census is all it changed; any other
    narrow failure besides the test selection, which `reaccept_selection` judges next, stays the model's."""
    checks = {failure.get('check') for failure in narrow.get('failures') or ()}
    if ARCHITECTURE not in checks or checks - {ARCHITECTURE, 'test-selection'}:
        return None
    try:
        with (where / 'census-refresh.log').open('w') as log:
            for command in ('refresh-census', 'check'):
                if subprocess.run(('python3', 'scripts/check-card-scale-architecture.py', command), cwd=root,
                                  stdout=log, stderr=subprocess.STDOUT, env=environment(where),
                                  timeout=3600).returncode:
                    raise ValueError(f'the architecture {command} failed')
        changed = staging.git(root, 'diff', '--name-only', 'HEAD').splitlines()
        untracked = staging.git(root, 'ls-files', '--others', '--exclude-standard').splitlines()
        if changed != [CENSUS] or untracked:
            raise ValueError('the refresh changed more than the census')
        staging.git(root, 'add', CENSUS)
        staging.git(root, *IDENTITY, 'commit', '-q', '-m', 'Refresh the middle-tier census')
        return staging.git(root, 'rev-parse', 'HEAD')
    except (OSError, ValueError, subprocess.SubprocessError):
        # The worktree goes back to HEAD; narrow's own failure stands for the model.
        staging.git(root, 'reset', '-q', '--hard', 'HEAD')
        staging.git(root, 'clean', '-qfd', '--', 'policy')
        return None


def seal(config, batch, number, report, proof, timing, restored=None):
    """Hand the round's result to `accept`, as a worker's upload and submit would.

    `restored` is the coordinator's baseline restore commit in the sealed tree, if it made one (`integrate`)."""
    if proof and 'archive' in proof:
        import card_agent_preflight_adoption as adoption
        with Path(proof['archive']['path']).open('rb') as stream:
            retained = adoption.upload(config, stream)
        if (retained.get('status') != 'retained' or retained.get('producer') != proof['producer']
                or retained.get('preflight_sha256') != proof['attestation']['preflight_sha256']):
            raise ValueError('the coordinator did not retain its own signed preflight')
    commit = report['target']

    def recorded(db, receipt):
        staging.record(db, SEALED, {'batch': batch, 'round': number, 'commit': commit,
                                    'receipt_digest': staging.digest(receipt), 'timing': timing,
                                    **({BASELINE_RESTORED: restored} if restored else {}),
                                    **({'producer': proof['producer'],
                                        'preflight_sha256': proof['attestation']['preflight_sha256']} if proof else {})})
    result = integrator.accept(config, batch, number, commit, report, recorded=recorded)
    if result['status'] == 'sealed':
        return {**result, 'automatic': True, 'executor': integrator.COORDINATOR}
    # accept rejected the report, recorded the rejection and asked the model, as for a worker's submission;
    # a cases-only lane batch withdraws that request and joins the model lane instead.
    fell = {'batch': batch, 'round': number, 'stage': 'accept',
            'error': integrator.bounded(result.get('error') or result['status'], 4000)}
    if (dissolved := needs_model.dissolve(config, batch, fell, [(FALLBACK, fell)])) is not None:
        return dissolved
    with closing(staging.connect(config['database'])) as db, db:
        staging.record(db, FALLBACK, fell)
    return result


def seal_for_retarget(config, batch, number, root, report, moved, cause=CAUSE):
    """Seal the merged tree for retarget only: the next tick moves it onto the main that replaced its target.

    The seal carries no preflight, so adoption refuses it and it is never
    published; retarget needs only a sealed proposal, whose check still runs.
    `moved` is `stale`'s account: the other lane's publications, if any, and
    the main observed.
    """
    def recorded(db, receipt):
        staging.record(db, integrator.SUBMITTED, {'batch': batch, 'round': number, 'commit': receipt['commit'],
                                                  'report_digest': staging.digest(report),
                                                  'executor': integrator.COORDINATOR, 'sealed_for_retarget': True})
        staging.record(db, lanes.SEALED_FOR_RETARGET, {'batch': batch, 'round': number, 'commit': receipt['commit'],
                                                       'receipt_digest': staging.digest(receipt), **moved})
    try:
        receipt = staging.seal(config['database'], batch, report, on_sealed=recorded)
    except ValueError as error:
        return fall_back(config, batch, number, root, CheckFailed('retarget-seal', error), None, cause)
    return {'status': 'sealed-for-retarget', 'batch': batch, 'round': number, **moved,
            'receipt_digest': staging.digest(receipt)}


def fall_back(config, batch, number, root, failure, started, cause=CAUSE):
    """Close the coordinator's round and give the model the merged tree with the failure in front of it.

    A cases-only lane batch closes the round and is dissolved for the model lane instead (`needs_model`)."""
    if staging.git(root, 'status', '--porcelain'):
        staging.git(root, 'reset', '-q', '--hard')
        staging.git(root, 'clean', '-fdq')
    closed = {'batch': batch, 'round': number, 'commit': None, 'report_digest': None,
              'executor': integrator.COORDINATOR, 'failed': failure.stage}
    fell = {'batch': batch, 'round': number, 'stage': failure.stage, 'error': integrator.bounded(failure.detail, 4000),
            'seconds': None if started is None else time.time() - started}
    dissolved = needs_model.dissolve(config, batch, fell, [(integrator.SUBMITTED, closed), (FALLBACK, fell)])
    if dissolved is not None:
        return dissolved
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        staging.record(db, integrator.SUBMITTED, closed)
        staging.record(db, FALLBACK, fell)
    feedback = (f'The executor integrated this cases-only batch without a model and its {failure.stage} check '
                'failed. HEAD is the mechanically merged tree with every candidate in it; start from these '
                'findings:\n' + failure.detail)
    if cause == lanes.REVALIDATION:
        feedback = (f'Main moved after this batch was sealed. The executor merged the sealed proposal onto the new '
                    f'main and revalidated it without a model, and its {failure.stage} check failed. HEAD is that '
                    'merged tree; start from these findings:\n' + failure.detail)
    return integrator.request(config, batch, 'merge', feedback, {'kind': CAUSE, 'stage': failure.stage})


def resume(config, batch, pending):
    """A coordinator round found open by a later tick: retry a capacity hold, otherwise give it to the model."""
    config = integrator.configuration(config)
    number = pending['round']
    where = directory(config, batch, number)
    path = where / 'turn-resource.json'
    state = json.loads(path.read_text()) if path.exists() else None
    phase = state['phase'] if state else None
    if phase == 'finished':
        recover_finished(config, path, remote_authority=False)
        phase = 'released'
    if phase in (None, 'intended'):
        # Nothing ran under a lease yet: a capacity hold, or a stop before one. The request is still exact,
        # unless main moved meanwhile, when the round is withdrawn and the batch retargeted like a waiting
        # worker request (card_agent_integrator_pending_retarget).
        if hold := lanes.model_lane_first(config, batch):
            return {'status': 'held', 'batch': batch, 'round': number, 'reason': hold}
        from card_agent_integrator_pending_retarget import unstarted
        if (moved_on := unstarted(config, batch, pending)) is not None:
            return moved_on
        with closing(staging.connect(config['database'])) as db:
            row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        return run_round(config, batch, pending, json.loads(row['manifest']), Path(row['worktree']))
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        requested = [event for event, value in integrator.payloads(db, integrator.REQUESTED, batch)
                     if value.get('round') == number]
        cleared, _ = integrator.latest(db, integrator.UNBLOCKED, batch)
    if phase in ('running', 'retained') and not (cleared is not None and requested and cleared > requested[-1]):
        # The lease still names owned processes. The operator recovers the fleet reservation and unblocks;
        # the unblock is what lets the round close below.
        return integrator.block(config, batch, f'the no-model integration round {number} stopped while it owned '
                                f'a fleet reservation; recover it from {path} and unblock')
    return fall_back(config, batch, number, Path(row['worktree']),
                     CheckFailed('interrupted', f'the round stopped in lease phase {phase}; its evidence is '
                                                f'under {where}'), None, pending.get('cause', CAUSE))
