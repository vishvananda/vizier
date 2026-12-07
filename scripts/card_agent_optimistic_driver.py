"""Pinned deterministic campaign/editor pump; no repair or publication authority."""

from contextlib import closing
import json
import os
from pathlib import Path
import re
import time

import card_agent_optimistic as staging
import card_agent_optimistic_campaign as campaign
import card_agent_discovery_planner as discovery
import card_agent_migration_planner as migration
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_intake as intake
from card_agent_process import flock


OPTIONAL = frozenset({'admit_cohorts', 'class_admission', 'discovery', 'migration'})


def configuration(value):
    """Validate the driver's settings. `admit_cohorts` and `class_admission` are optional.

    `class_admission: false` plans cohorts without the class proof, which reruns
    over every parsed candidate on each plan; the whole corpus made that take
    over half an hour a tick. Run class admission as its own bulk job instead.
    `class_admission: "on-change"` re-promotes without a bulk job: the campaign
    proves every candidate once whenever a published batch changes what decides
    class admission (the registry, a template case, the class generator or
    compiler) and admits no-model template packets for the covered cards
    (`card_agent_capability_preparation`). In the loop that sweep runs on a
    thread: the campaign reports `held` until it finishes and dispatch goes on.

    Draining the pipeline to a clean stop needs new cards to stop arriving while everything already admitted
    finishes at full concurrency. Both existing pause flags are read by `resources.acquire`, so either one stops
    new reviewers and editors too and strands the work in flight; the only lever left was cutting workers to one,
    which idles three of them. This holds the campaign alone.

    `discovery: {"intake": PATH, "max_fixes": N}` turns the PlayerView sweeps' findings into Luna fix packets,
    at most N in flight (card_agent_discovery_planner); absent or N = 0, no fix packet is made.

    `migration: {"intake": PATH, "max_migrations": {"template-unit": N, "text-form": N, "definition": N, ...}}`
    admits migration packets from the reports in PATH, at most N in flight per kind in the lane's own slots,
    outside the campaign's card bound (card_agent_migration_planner); absent or every N = 0, none is made.
    """
    required = {'database','legacy','worktree','executor_commit','state_dir','owner_prefix','max_workers','interval_seconds'}
    if (not isinstance(value, dict) or set(value) - OPTIONAL != required
            or type(value.get('admit_cohorts', True)) is not bool
            or value.get('class_admission', True) not in (True, False, 'on-change')
            or type(value.get('class_admission', True)) not in (bool, str)
            or any(not isinstance(value[k], str) or not Path(value[k]).is_absolute()
                   for k in ('database','legacy','worktree','state_dir'))
            or not re.fullmatch('[0-9a-f]{40}', value.get('executor_commit', ''))
            or not re.fullmatch('optimistic-canary-[a-z0-9-]{1,57}', value.get('owner_prefix',''))
            or type(value['max_workers']) is not int or not 1 <= value['max_workers'] <= dispatch.MAX_WORKERS
            or type(value['interval_seconds']) is not int or not 5 <= value['interval_seconds'] <= 60):
        raise ValueError('driver requires exact pinned paths, campaign prefix, 1–4 workers and 5–60 second interval')
    fixes = value.get('discovery')
    if fixes is not None and (not isinstance(fixes, dict) or set(fixes) != {'intake', 'max_fixes'}
                              or not isinstance(fixes['intake'], str) or not Path(fixes['intake']).is_absolute()
                              or type(fixes['max_fixes']) is not int
                              or not 0 <= fixes['max_fixes'] <= discovery.MAX_FIXES):
        raise ValueError(f'driver discovery needs an absolute intake path and max_fixes in [0, {discovery.MAX_FIXES}]')
    if value.get('migration') is not None and not migration.settings_ok(value['migration']):
        raise ValueError(f'driver migration needs an absolute intake path and max_migrations per kind in '
                         f'[0, {migration.MAX_PER_KIND}], nonzero only for {", ".join(migration.PLANNED)}')
    return value


def verify_pin(config):
    root = Path(config['worktree']).resolve()
    if root != dispatch.ROOT.resolve() or staging.git(root, 'rev-parse', 'HEAD') != config['executor_commit']:
        raise ValueError('driver executor differs from exact configured checkout')
    if staging.git(root, 'diff', 'HEAD', '--', 'scripts'):
        raise ValueError('driver scripts differ from pinned executor')


def write_status(path, value):
    temporary = path.with_suffix('.tmp')
    with temporary.open('w') as stream:
        json.dump(value, stream, sort_keys=True)
        stream.flush()
        os.fsync(stream.fileno())
    temporary.replace(path)


RECOVERY_REASON = ('The dispatch worker recorded its own failure and released its token; the driver '
                   'recovers the stopped launch so other packets can start.')


def recover_failed(database):
    """One failed launch blocks every dispatch until its launch is recovered.

    The checked recovery still proves on its own that the unit stopped and its
    cgroup is empty; a launch it can't prove stays for the repair supervisor."""
    import card_agent_optimistic_dispatch_recovery as recovery
    import card_agent_optimistic_resource_recovery as resources
    with closing(staging.connect(database)) as db:
        launches = dispatch.launches(db)
        # Every history event, parsed: 3 s a tick on 2026-10-25. Only a started launch that failed reads them.
        events = (resources.events(db) if any('completed' not in value and 'started' in value and 'failed' in value
                                              for value in launches.values()) else [])
    recovered, held = 0, 0
    for token, value in launches.items():
        if 'completed' in value:
            continue
        if 'started' not in value:
            # No checked path can reach a pre-registration launch -- recovery is
            # built from a registration -- so without this it holds a worker slot
            # for the life of the state directory and pins the lane at
            # repair-required. close_unregistered proves nothing is alive first.
            try:
                if dispatch.close_unregistered(database, token, value['intent']):
                    recovered += 1
                else:
                    held += 1
            except Exception:
                held += 1
            continue
        if 'failed' not in value:
            continue
        start_kind = ('packet-review-started'
                      if value['intent'].get('role') == 'review' else 'editor-started')
        starts = [event for _, kind, event in events
                  if kind == start_kind and event.get('dispatch_token') == token]
        # A launch can reserve its stage resource and still refuse before its stage starts (an owner pause between
        # the two, corpus-fnd-71d6f122, 2026-10-24); the checked recovery then needs that exact released token.
        lifecycle = {kind: number for number, kind, event in events
                     if kind in {dispatch.PREFIX+'started', dispatch.PREFIX+'failed'} and event.get('token') == token}
        reserved = [event['reservation']['token'] for number, kind, event in events
                    if kind == 'fleet-resource-reserved' and event.get('identity') == value['intent'].get('job_id')
                    and lifecycle.get(dispatch.PREFIX+'started', number) < number
                    < lifecycle.get(dispatch.PREFIX+'failed', number)]
        try:
            if not starts and len(reserved) > 1:
                raise ValueError('pre-stage launch has more than one reservation')
            if not starts and reserved:
                recovery.recover(database, token,
                                 expected_intent_digest=staging.digest(value['intent']),
                                 expected_resource_token=reserved[0], reason=RECOVERY_REASON)
            elif not starts:
                recovery.recover(database, token,
                                 expected_intent_digest=staging.digest(value['intent']),
                                 expect_no_resource=True, reason=RECOVERY_REASON)
            else:
                if len(starts) != 1 or not starts[0].get('fleet_resource'):
                    raise ValueError('launch has no exact editor start')
                recovery.recover(database, token,
                                 expected_intent_digest=staging.digest(value['intent']),
                                 expected_resource_token=starts[0]['fleet_resource']['reservation']['token'],
                                 reason=RECOVERY_REASON)
            recovered += 1
        except Exception:
            held += 1
    return {'status': 'recovered' if recovered else 'held' if held else 'none',
            'recovered_count': recovered, 'held_count': held}


CONTINUE_REASON = ('The review ran out of time or of a budget with work left and retained its draft; the driver '
                   'continues it from that draft. After two such stops the review runs on the escalation binding.')
PROVIDER_REASON = ('The provider ended the review on a usage limit or model capacity, not on anything about the '
                   'work, and its draft was retained; the driver continues it from that draft. It counts as no '
                   'part of this packet being stuck.')


def continue_stuck_reviews(database):
    """A review that ran out of room is continued from its draft, not handed to somebody to restart.

    On 2026-09-20 two reviews that had worked three hours were retried from the
    candidate, and their drafts ignored. Continuing is a fixed rule with nothing
    to judge: the last failure is a stuck one, a draft was retained, attempts
    remain. Anything else (a fault, a needs_foundation verdict, no draft, no
    attempts left) stays review-failed for the repair supervisor.
    """
    import card_agent_optimistic_execution as execution
    with closing(staging.connect(database)) as db:
        failed = [row[0] for row in db.execute("SELECT id FROM packets WHERE status='review-failed'")]
        stuck = []
        for identity in failed:
            if execution.stuck_reviews(db, identity, last_only=True):
                stuck.append((identity, CONTINUE_REASON))
            elif execution.provider_interrupted(db, identity):
                stuck.append((identity, PROVIDER_REASON))
    continued = 0
    for identity, reason in stuck:
        try:
            execution.retry(database, 'packet-review', identity, reason, resume_draft=True)
            continued += 1
        except Exception:
            pass  # no draft, no attempts left, or a capacity hold: the packet stays failed and visible
    return continued


EDITOR_PROVIDER_REASON = ('The provider ended the editor on a usage limit or model capacity, not on anything about '
                          'the work; the driver continues it, from its retained draft when there is one.')


def continue_provider_editors(database):
    """A parked editor the provider stopped is continued, from its draft when it kept one.

    The checked retry refuses while the channel's capacity hold lasts, so the packet stays parked and a later tick
    continues it. A fault, a verdict or a spent budget is not a provider stop and stays for the repair supervisor.
    """
    import card_agent_optimistic_execution as execution
    from card_agent_integrator_drop import awaiting_operator
    with closing(staging.connect(database)) as db:
        # A packet the integrator dropped from its batch waits for an operator, whatever stopped its editor before.
        parked = [row[0] for row in db.execute("SELECT id FROM packets WHERE status='parked'").fetchall()]
        parked = [identity for identity in parked if not awaiting_operator(db, identity)]
        found = [(identity, *execution.editor_provider_interrupted(db, identity)) for identity in parked]
    continued = 0
    for identity, interrupted, draft in found:
        if not interrupted:
            continue
        try:
            execution.retry(database, 'editor', identity, EDITOR_PROVIDER_REASON, resume_draft=draft)
            continued += 1
        except Exception:
            pass  # a capacity hold, no attempts left, or a changed packet: it stays parked and visible
    return continued


def continue_unfinished_foundation_editors(database):
    """A foundation editor that stopped unfinished with its draft is continued from that draft while it advances.

    `execution.foundation_editor_unfinished` decides; a stop that did not change the resumed draft, a third stop in
    a row after two of these continuations, a dropped packet or one past its attempt ceiling stays parked for the
    repair supervisor.
    """
    import card_agent_optimistic_execution as execution
    from card_agent_integrator_drop import awaiting_operator
    with closing(staging.connect(database)) as db:
        parked = [row[0] for row in db.execute("SELECT id FROM packets WHERE status='parked'").fetchall()]
        found = [identity for identity in parked
                 if not awaiting_operator(db, identity) and execution.foundation_editor_unfinished(db, identity)]
    continued = 0
    for identity in found:
        try:
            execution.retry(database, 'editor', identity, execution.FOUNDATION_EDITOR_REASON, resume_draft=True)
            continued += 1
        except Exception:
            pass  # a capacity hold, no attempts left, or a changed packet: it stays parked and visible
    return continued


def recover_then_dispatch(config, state):
    try:
        recovered = recover_failed(config['database'])
    except Exception as error:  # Recovery never stops ordinary dispatch.
        recovered = {'recovered_count': 0, 'held_count': 0, 'recovery_error': str(error)[:300]}
    try:
        recovered['continued_count'] = continue_stuck_reviews(config['database'])
    except Exception as error:
        recovered['continue_error'] = str(error)[:300]
    try:
        recovered['continued_editor_count'] = continue_provider_editors(config['database'])
    except Exception as error:
        recovered['continue_editor_error'] = str(error)[:300]
    try:
        recovered['continued_foundation_editor_count'] = continue_unfinished_foundation_editors(config['database'])
    except Exception as error:
        recovered['continue_foundation_editor_error'] = str(error)[:300]
    result = dispatch.tick(config['database'], state/'workers', config['max_workers'], launch_mode='systemd-user')
    return {**result, **{key: value for key, value in recovered.items() if key != 'status'}}


def tick(config, sequence):
    """Persist in-progress before work; independent bounded operation outcomes."""
    configuration(config)
    verify_pin(config)
    state = Path(config['state_dir'])
    report = {'contract':'card-optimistic-driver-v1', 'config':config,
              'process':dispatch.process_identity(os.getpid()), 'sequence':sequence,
              'started_at':time.time(), 'completed_at':None, 'operations':{}, 'managed':[]}
    path = state/'driver.json'
    if path.is_file():
        previous = json.loads(path.read_text())
        previous.pop('previous', None)
        if previous.get('completed_at') is not None:
            report['previous'] = previous
    write_status(path, report)
    calls = {
        'campaign':lambda: campaign.tick(config['database'], config['legacy'], config['owner_prefix'],
                                         class_admission=config.get('class_admission', True))
                   if config.get('admit_cohorts', True) else
                   {'status':'held','reason':'cohort admission is held by the driver configuration'},
        # Holding cohorts to drain the pipeline holds fix packets too.
        **({'discovery':lambda: discovery.tick(config['database'], config['discovery']['intake'],
                                               config['discovery']['max_fixes'], manifests=state/'discovery',
                                               legacy=config['legacy'])
                        if config.get('admit_cohorts', True) else
                        {'status':'held','reason':'cohort admission is held by the driver configuration'}}
           if config.get('discovery') else {}),
        # Migration has its own slots: holding cohorts to drain the pipeline holds it too.
        **({'migration':lambda: migration.tick(config['database'], config['migration']['intake'],
                                               config['migration']['max_migrations'], manifests=state/'migration',
                                               root=config['worktree'], legacy=config['legacy'])
                        if config.get('admit_cohorts', True) else
                        {'status':'held','reason':'cohort admission is held by the driver configuration'}}
           if config.get('migration') else {}),
        'dispatch':lambda: recover_then_dispatch(config, state)}
    # An operator who creates <state>/profile-next-tick gets one tick's operations profiled into <state>/profiles.
    flag = state/'profile-next-tick'
    profiling = flag.is_file()
    if profiling:
        flag.unlink()
        (state/'profiles').mkdir(exist_ok=True)
    for name, call in calls.items():
        began = time.time()
        try:
            if profiling:
                import cProfile
                profiler = cProfile.Profile()
                result = profiler.runcall(call)
                profiler.dump_stats(state/'profiles'/f'{sequence}-{name}.prof')
            else:
                result = call()
            summary = {k:result[k] for k in ('status','cohort','cards_charged','cohorts_charged',
                                               'recovered_count','held_count','continued_count',
                                               'continued_editor_count','continued_foundation_editor_count',
                                               'recovery_error','continue_error','continue_editor_error',
                                               'continue_foundation_editor_error',
                                               'class_sweep','in_flight','job_id','class','freed','kind','unit','refresh',
                                               'refresh_base','refresh_error') if k in result}
            if 'reason' in result:
                summary['reason'] = str(result['reason'])[:500]
            if 'launched' in result:
                summary['launched_count'] = len(result['launched'])
            if result.get('unlaunchable'):
                summary['unlaunchable_count'] = len(result['unlaunchable'])
            report['operations'][name] = {'ok':True, 'result':summary}
        except Exception as error:
            report['operations'][name] = {'ok':False, 'error':str(error)[:1500]}
        report['operations'][name]['seconds'] = round(time.time() - began, 1)
        write_status(path, report)
    operation = report['operations']['dispatch']
    if operation['ok'] and operation['result']['status'] == 'ticked':
        try:
            with closing(intake.readonly(config['database'])) as db:
                queued = db.execute(
                    "SELECT id,status FROM packets WHERE status IN ('queued','candidate') LIMIT 4097"
                ).fetchall()
                if len(queued) > 4096:
                    raise ValueError('managed queue exceeds bounded projection')
                unknown = {v['job_id'] for v in dispatch.status(config['database']) if v['status']=='unknown-launch'}
                managed, unapproved = [], []
                for row in queued:
                    if row['id'] in unknown:
                        continue
                    role = 'review' if row['status'] == 'candidate' else 'implement'
                    try:
                        managed.append(dispatch.approved(db, row['id'], role))
                    except ValueError as error:
                        # One unapproved packet is reported, not managed; it does not fail the driver's dispatch.
                        unapproved.append({'job_id': row['id'], 'role': role, 'error': str(error)[:300]})
                report['managed'] = managed
                if unapproved:
                    report['unapproved'] = unapproved[:64]
        except Exception as error:
            report['managed'] = []
            report['operations']['dispatch'] = {'ok':False, 'error':str(error)[:1500]}
    report['completed_at'] = time.time()
    report.pop('previous', None)
    write_status(path, report)
    return report


def run(config, *, once=False):
    configuration(config)
    verify_pin(config)
    state = Path(config['state_dir'])
    state.mkdir(parents=True, exist_ok=True)
    # A class sweep proves the corpus for minutes. The loop lets it run on a thread and keeps dispatching while
    # the campaign is held; a single tick waits, since its process would exit before a thread finished.
    from card_agent_capability_preparation import sweep_in_background
    sweep_in_background(not once)
    with flock(state/'driver.lock', blocking=False):
        sequence = 0
        while True:
            sequence += 1
            result = tick(config, sequence)
            if once:
                return result
            time.sleep(config['interval_seconds'])
