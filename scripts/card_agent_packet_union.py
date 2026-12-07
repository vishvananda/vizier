"""Run a frozen integration cohort's focused obligations once per check kind.

This composes fresh execution in one owned invocation, not cached test results.
Original packet attribution remains in the retained plan and report.

Implementation packets share one group: its check runs the cases once and
promotes and packs each set its cards touch, since a corpus-wide packet's cards
come from several sets. Parsed packets keep one group per set. A group lists
its `sets`; a report from before it had one set, its `set_code`.

Parsed groups run concurrently. Their increment gates share one set of source
checks (scope, formatting, architecture, and the corpus preparation and check
for each distinct pending list), made once on the clean source; each gate then
reads that prepared corpus view and runs its own cases, promotion and cardpack
check. Groups that write the same set never run at once, output is printed in
group order, and the earliest failing group is the one reported, as a serial
run reports it. `VIZIER_PACKET_UNION_WORKERS` bounds the threads.
"""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import card_agent_optimistic as staging
import card_agent_reports as reports
from card_agent_resources import check_environment, exclusive_check_lock
import card_derived
import card_set
import card_support
import release_binding
from card_agent_paths import ROOT


CONTRACT = 'card-packet-union-v1'
# A union group runs every packet's cases for its set. Its debug adapter
# spends about 1.5 s a case, so a 36-case group took 40 s in one process.
CASE_JOBS = 4
# Parsed groups and an implementation group's sets run on this many threads. Each runs one
# single-threaded case adapter or Python check at a time; Cargo builds share the slot's target lock,
# so no more than one compiles at once. Measured on Ralph (32 cores) on 2026-09-25.
WORKERS_VARIABLE = 'VIZIER_PACKET_UNION_WORKERS'
MAX_WORKERS = 32


def workers(environment=None):
    value = (os.environ if environment is None else environment).get(WORKERS_VARIABLE)
    if value is None:
        return max(1, min(8, (os.cpu_count() or 1) // 4))
    if not value.isdigit() or not 1 <= int(value) <= MAX_WORKERS:
        raise ValueError(f'{WORKERS_VARIABLE} must be from 1 through {MAX_WORKERS}')
    return int(value)


def command(manifest, jobs, directory):
    data = (json.dumps({'contract': CONTRACT, 'manifest_digest': staging.digest(manifest),
                       'jobs': jobs}, sort_keys=True, indent=2) + '\n').encode()
    checksum = hashlib.sha256(data).hexdigest()
    path = directory / 'packet-union' / (checksum + '.json')
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        if path.is_symlink() or path.read_bytes() != data:
            raise ValueError('retained packet union inputs changed')
    else:
        with path.open('xb') as stream:
            stream.write(data)
    return (sys.executable, str(ROOT / 'scripts/card_agent_packet_union.py'),
            '--jobs', str(path), '--sha256', checksum,
            '--report', str(directory / 'packet-union-report.json'))


def promotion_arguments(manifest, jobs, directory):
    """The publication-preparation arguments that promote the union's cards first (`promote`), naming the
    same retained job inventory the union's validation command reads."""
    union = command(manifest, jobs, directory)
    return ('--promotions', union[union.index('--jobs') + 1], '--promotions-sha256', union[union.index('--sha256') + 1])


def read_jobs(path, checksum):
    """The job inventory a retained union input holds, refused if it moved or is not this contract's."""
    path = Path(path)
    if path.resolve() != path.absolute():
        raise ValueError('packet union input must not traverse a symlink')
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != checksum:
        raise ValueError('packet union input digest changed; regenerate the plan in this turn')
    value = json.loads(data)
    if value.get('contract') != CONTRACT:
        raise ValueError('unsupported packet union input contract')
    return value


def promote(root, jobs, *, tools=None, environment=None):
    """Write the promotions the union's validation would write, and their sets' cardpack evidence.

    The union's increment gates promote each newly proven card and refresh its set's evidence, then refuse
    when that changed the source (`require_source`): on a normalized tree they should find nothing to do. A
    card whose packet was reviewed before its family's foundation landed reaches the merged tree unpromoted,
    so the gate wrote its records and refused: batch fbcca4fd (2026-09-28) promoted four Food exemplars in
    `validation-0`, 45 minutes into its third full attempt, and the model committed them by hand and ran
    narrow and full again. Normalization now runs this first, as part of publication preparation, and
    commits what it writes. It claims no proof: validation's union still runs every one of these cases, and
    a case that fails there fails the batch, whatever the records say.

    Sets promote at once on the union's own worker count, one task per set, as the implementation
    obligations do: serially, 56 sets took 940 of batch 0e0dd60f's 1480 seconds of publication preparation.
    Most of that was the cardpack refresh, nine to 27 seconds a set, and every one of those 91 promotions
    found its record already promoted: a set whose records promotion leaves as they were has no evidence to
    refresh, and skips it.
    """
    tools = load_tools() if tools is None else tools
    environment = check_environment(root) if environment is None else environment
    value = plan(root, jobs, tools)
    promoted, tasks = [], []

    def run(code, members):
        command = ['python3', 'scripts/card_promotion.py', '--set-code', code]
        for case in sorted({case for _, names in members for case in names}):
            command += ['--passed-case', case]
        for oracle, names in members:
            command += ['--promote', f"{oracle}={','.join(names)}"]
        before = records(root, code, members)
        tools.checked(command, root, environment)
        if records(root, code, members) == before:
            tools.say(f'{code}: every promoted record was already promoted; no cardpack evidence to refresh')
            return
        # The increment gate refreshes the promoted cards' set evidence right after promoting them.
        tools.check_assigned_cardpack(root, code, members, environment)

    for group in value['groups']:
        for code, members in tools.promotions_by_set(group['set_code'], group['promotions']).items():
            if not members:
                continue
            tasks.append(({code}, lambda code=code, members=members: run(code, members)))
            promoted.append({'set_code': code, 'oracle_ids': [oracle for oracle, _ in members]})
    tools.run_ordered(tasks, workers(environment))
    return promoted


def records(root, code, members):
    """The bytes of the support records these promotions write, None for a record that is absent."""
    cards = card_set.set_context(card_support.canonical_set_code(code), root).cards
    paths = [card_support.shard_path(oracle, cards) for oracle, _ in members]
    return [path.read_bytes() if path.is_file() else None for path in paths]


def load_tools():
    spec = importlib.util.spec_from_file_location('packet_union_tools', ROOT / 'scripts/card_agent_tools.py')
    tools = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tools)
    return tools


def plan(root, jobs, tools):
    if not isinstance(jobs, list) or not jobs:
        raise ValueError('packet union requires the original nonempty job inventory')
    groups, packets = {}, []
    for job in jobs:
        if (not isinstance(job, dict) or job.get('schema_version') != 1
                or job.get('contract') not in (None, tools.contract.JOB_CONTRACT)
                or job.get('job_kind') not in tools.contract.JOB_KINDS
                or job['job_kind'] == 'investigation'):
            raise ValueError('packet union requires supported card implementation jobs')
        if any(packet['job_id'] == job['job_id'] for packet in packets):
            raise ValueError('packet union contains a duplicate job: ' + job['job_id'])
        tools.check_assigned_cases(root, job)
        promotions = tools.promotion_specs(job, root)
        declared = tools.declared_cases(job)
        mode = 'implementation' if tools.uses_implementation_check(job) else 'parsed'
        cases = sorted(set(declared) | {case for _, names in promotions for case in names})
        pending = set(tools.pending_cohort_cases(root, job))
        if mode == 'implementation':
            pending.update(tools.unindexed_set_cases(root, job, cases))
        rust = tools.declared_rust_tests(job) if job.get('contract') == tools.contract.JOB_CONTRACT else []
        packet = {'job_id': job['job_id'], 'set_code': job['set_code'], 'mode': mode,
                  'cards': [{'oracle_id': card['oracle_id'], 'case_id': card['case_id']}
                            for card in job['cards']],
                  'required_cases': cases, 'rust_tests': sorted(set(rust))}
        packets.append(packet)
        group = groups.setdefault(('', mode) if mode == 'implementation' else (job['set_code'], mode), {
            'set_code': job['set_code'], 'sets': set(), 'mode': mode, 'jobs': [], 'promotions': {},
            'cases': set(), 'pending': set(), 'rust_tests': set()})
        group['sets'].update(card_sets(job))
        group['jobs'].append(job['job_id'])
        group['cases'].update(cases if mode == 'implementation' else declared)
        group['pending'].update(pending)
        group['rust_tests'].update(rust)
        for oracle, names in promotions:
            # One entry per card and set: a conversion promotes one Oracle card's printings in several sets,
            # and merged into one entry they named no single set and ran under the migration set.
            sets = tuple(sorted({tools.contract.case_set(name) for name in names} - {None}))
            group['promotions'].setdefault((oracle, sets), set()).update(names)
    output = []
    for key in sorted(groups):
        group = groups[key]
        sets = sorted(group['sets'])
        # A group of card-less discovery fixes updates no set; it keeps their set code and promotes nothing.
        output.append({**group, 'set_code': sets[0] if sets else group['set_code'], 'sets': sets,
            'promotions': [[oracle, sorted(names)] for (oracle, _), names in sorted(group['promotions'].items())],
            **{field: sorted(group[field]) for field in ('jobs', 'cases', 'pending', 'rust_tests')}})
    return {'packets': packets, 'groups': output}


def card_sets(job):
    """The sets a job's cards update; a card without a recorded set is in the job's."""
    return {(card.get('source') or {}).get('set') or job['set_code'] for card in job['cards']}


def execute(root, jobs, *, tools=None):
    if os.environ.get('VIZIER_CARD_AGENT_EXECUTOR') != '1':
        raise ValueError('packet union requires the trusted integration executor')
    tools = load_tools() if tools is None else tools
    environment = check_environment(root)
    target = Path(environment.get('CARGO_TARGET_DIR', root / 'target'))
    target = target if target.is_absolute() else root / target
    pool = workers()
    with exclusive_check_lock(target / '.card-agent-check.lock'):
        source = release_binding.source(root)
        value = plan(root, jobs, tools)
        print('Packet union plan: ' + json.dumps(value, sort_keys=True), flush=True)
        # Formatting, the corpus check and the architecture check read only the
        # source and the pending cases, and every group must leave the source as
        # it found it; run them once per pending set, not once per group.
        source_checked = set()
        parsed = []
        for group in value['groups']:
            if group['mode'] != 'implementation':
                parsed.append(group)
                continue
            print('Checking packet union: ' + ', '.join(group['jobs']), flush=True)
            pending = tuple(group['pending'])
            tools.check_implementation_obligations(
                root, group['set_code'], group['promotions'], group['cases'], group['pending'],
                group['rust_tests'], environment, source_checks_passed=pending in source_checked,
                case_jobs=CASE_JOBS, set_workers=pool)
            source_checked.add(pending)
            require_source(root, source, group['jobs'])
        if parsed:
            check_parsed(root, parsed, environment, tools, pool, source)
        return {**value, 'source': source, 'passed': True}


def require_source(root, source, jobs):
    if release_binding.source(root) != source:
        raise ValueError('focused packet validation changed the normalized source for ' + ', '.join(jobs))


def check_parsed(root, groups, environment, tools, pool, source):
    """Check parsed groups against source checks made once, concurrently and reported in group order."""
    runs = [tools.parsed_gate_runs(root, group['set_code'], group['promotions'], group['cases'], group['pending'])
            for group in groups]
    pending = [[tools.increment_gate_pending(root, command, environment) for _, _, command in group_runs]
               for group_runs in runs]
    base = card_derived.output_root(root).parent
    base.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix='packet-union-', dir=base))
    try:
        prepared = tools.check_increment_sources(
            root, [lists for group_lists in pending for lists in group_lists], environment, directory)
        if prepared is None:
            # A systemic source: every run classifies and checks itself, one group at a time.
            for group in groups:
                print('Checking packet union: ' + ', '.join(group['jobs']), flush=True)
                tools.check_parsed_obligations(root, group['set_code'], group['promotions'], group['cases'],
                                               group['pending'], group['rust_tests'], environment)
                require_source(root, source, group['jobs'])
            return

        def check(group, group_runs, group_pending):
            tools.say('Checking packet union: ' + ', '.join(group['jobs']))
            if group['rust_tests']:
                tools.check_exact_rust_tests(root, group['rust_tests'], environment)
            for (code, members, command), declared in zip(group_runs, group_pending):
                digest = tools.pending_digest(declared)
                tools.checked([command[0], '--derived-root', str(prepared[digest]),
                               '--source-checks-passed', digest, *command[1:]], root, environment)
                if not members:
                    # A gate run that promotes nothing packs nothing; the check below
                    # refuses an empty assignment, as it did after every run.
                    tools.check_assigned_cardpack(root, code, members, environment)
                # Otherwise the gate has just run this set's assigned-card cardpack
                # check with these cards on this source; it is not run twice.
        tools.run_ordered([({code for code, _, _ in group_runs},
                            lambda group=group, group_runs=group_runs, group_pending=group_pending:
                                check(group, group_runs, group_pending))
                           for group, group_runs, group_pending in zip(groups, runs, pending)], pool)
        require_source(root, source, [job for group in groups for job in group['jobs']])
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def require_report(descriptor, manifest, commit, tree):
    try:
        return check_report(descriptor, manifest, commit, tree)
    except (KeyError, TypeError, AttributeError) as error:
        raise ValueError('packet union report has missing or malformed fields: ' + str(error)) from error


def require_validation(validation, manifest, repo, commit, tree):
    """Preflight and publication enforce the same complete focused-check strategy."""
    import card_agent_validation_scope as scope
    if not isinstance(validation, dict):
        raise ValueError('combined validation needs its retained check records')
    required = scope.supported_commit(repo, commit)
    checks = validation.get('checks')
    expected = 4 if required else len(manifest['packets']) + 3
    if not isinstance(checks, list) or len(checks) != expected:
        raise ValueError('combined validation checks are incomplete')
    if required:
        if 'packet_union' not in validation:
            raise ValueError('validation requires the complete packet union report')
        require_report(validation['packet_union'], manifest, commit, tree)
    elif 'packet_union' in validation:
        raise ValueError('packet union requires matching committed execution tooling')
    return checks


def check_report(descriptor, manifest, commit, tree):
    path = Path(descriptor['path'])
    if reports.describe(path) != descriptor:
        raise ValueError('packet union report bytes changed')
    value = json.loads(path.read_text())
    expected = {packet['job']['job_id']: packet['job'] for packet in manifest['packets']}
    if (value.get('contract') != CONTRACT or value.get('manifest_digest') != staging.digest(manifest)
            or value.get('passed') is not True or not isinstance(value.get('packets'), list)
            or value.get('source', {}).get('commit') != commit or value.get('source', {}).get('tree') != tree
            or [packet.get('job_id') for packet in value['packets']] != list(expected)):
        raise ValueError('packet union report does not cover the frozen manifest')
    for packet in value['packets']:
        job = expected[packet['job_id']]
        if (packet['set_code'] != job['set_code'] or packet['cards'] != [
                {'oracle_id': card['oracle_id'], 'case_id': card['case_id']} for card in job['cards']]):
            raise ValueError('packet union report lost original card attribution')
        evidence = job.get('evidence', {})
        mode = ('implementation' if job.get('contract') and (job['job_kind'] in ('compiler-cluster', 'typed-foundation')
                or job.get('path_grant', {}).get('roots') or job.get('allowed_roots')) else 'parsed')
        required = set(evidence.get('foundation_cases', []) + evidence.get('set_cases', []))
        required.update(card['case_id'] for card in job['cards'])
        oracles = {card['oracle_id'] for card in job['cards']}
        required.update(case['case_id'] for case in (manifest.get('scope_amendment') or {}).get('cases', [])
                        if case['oracle_id'] in oracles)
        required_rust = sorted(set(evidence.get('compiler_tests', []) + evidence.get('roundtrip_tests', [])
                                   + evidence.get('runtime_tests', []))) if job.get('contract') else []
        if (packet['mode'] != mode or not required.issubset(packet['required_cases'])
                or packet['rust_tests'] != required_rust):
            raise ValueError('packet union report lost original evidence obligations')
    require_group_coverage(value)
    return value


def require_group_coverage(value):
    packets = {packet['job_id']: packet for packet in value['packets']}
    observed = []
    for group in value['groups']:
        if not group['jobs'] or group['mode'] not in ('parsed', 'implementation'):
            raise ValueError('packet union has an invalid execution group')
        covered = set(group['cases']) | {case for _, names in group['promotions'] for case in names}
        promotions = {}
        for oracle, names in group['promotions']:
            promotions.setdefault(oracle, set()).update(names)
        expected_rust = set()
        for identity in group['jobs']:
            if identity not in packets:
                raise ValueError('packet union group contains an unassigned job')
            packet = packets[identity]
            # A group's sets are the sets of its cards. A card-less job (a discovery fix, set XDS) has no card to
            # place it in one: batch 118d37d1 (2026-10-07) was refused here after its whole gate had passed.
            placed = not packet['cards'] or packet['set_code'] in group.get('sets', [group['set_code']])
            if (not placed or group['mode'] != packet['mode']
                    or not set(packet['required_cases']).issubset(covered)
                    or any(card['case_id'] not in promotions.get(card['oracle_id'], []) for card in packet['cards'])):
                raise ValueError('packet union group omitted required case coverage')
            expected_rust.update(packet['rust_tests'])
            observed.append(identity)
        if sorted(expected_rust) != group['rust_tests']:
            raise ValueError('packet union group changed required Rust test coverage')
    if sorted(observed) != sorted(packets):
        raise ValueError('packet union must execute each packet in exactly one group')


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--jobs', type=Path, required=True)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--report', type=Path, required=True)
    args = parser.parse_args(arguments)
    value = read_jobs(args.jobs, args.sha256)
    root = Path(subprocess.check_output(('git', 'rev-parse', '--show-toplevel'), text=True).strip()).resolve()
    result = execute(root, value['jobs'])
    result.update(contract=CONTRACT, manifest_digest=value['manifest_digest'], jobs_sha256=args.sha256)
    from card_agent_integrator_lease import save
    save(args.report, result)
    print(f"Packet union passed: {len(result['packets'])} packets, {len(result['groups'])} check groups")
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(str(error), file=sys.stderr)
        raise SystemExit(1) from error
