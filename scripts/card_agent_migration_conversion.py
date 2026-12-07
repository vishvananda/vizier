"""A `template` migration: convert a card's hand-written set cases into its template instances, with no model
(design/migration-lane.md, the `template` row; design/compliance-templates.md, step 3).

A verified card whose whole text the class templates cover can be proved by the generator's cases instead of the
cases written for it by hand (`card_agent_template_conversion.plan` decides which, and only when the generated
cases cover every rule the hand cases covered and no other record cites them). Its packet carries the exact
conversion of each printing it converts (`card_agent_template_conversion.outputs`): the instances its support
record lists, the case files still written, and the hand case files it deletes. The owner decided on 2026-10-15
that converted hand cases are deleted; they are set cases, never foundation cases.

Like a class packet it runs no model: the editor (`run`) re-derives the conversion on its base, refuses one that
differs from the assignment, admits the cards through the generator's own compiled admission, writes the outputs,
and runs `check`, whose increment gate executes the new cases and promotes each record to cite them. Its role is
the foundation editor's, so its packet review is the no-model foundation review, which reruns `check` (and with
it `check_outputs`) on the exact candidate, and no model reviewer takes it. The diff stays inside the cases-only
allowance, so its batch integrates without a model turn.
"""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

import card_agent_contract as contract

KIND = 'template'
ROW_KEYS = {'hand_cases', 'case_ids', 'foundation_cases', 'files', 'instances', 'deleted'}
INSTANCE_KEYS = {'template', 'bindings'}
SHA = re.compile(r'[0-9a-f]{64}')
GENERATE_TIMEOUT = 15 * 60
GENERATE_CHILD = '''
import json, sys
request = json.loads(sys.stdin.read())
sys.path[:0] = request["path"]
import card_agent_migration_conversion as conversion
conversion.generate(request["root"], request["job"])
'''


def applies(job):
    return (job.get('job_kind') == contract.MIGRATION_KIND and isinstance(job.get('migration'), dict)
            and job['migration'].get('kind') == KIND)


def native(job):
    """Whether the editor runs no model: a conversion, unless a packet reviewer finishes it on a copy."""
    return applies(job) and job.get('execution_profile') != 'opus-packet-review'


def key(printing):
    return f"{printing['set']}:{printing['oracle_id']}"


def support_path(code, oracle_id):
    return f'fixtures/card-support/{code}/cards/{oracle_id[:2]}/{oracle_id}.json'


def evidence_path(code):
    return f'fixtures/cardpacks/sets/{code}-playtest.evidence'


def grouped(exemplars, outputs):
    """The conversion of one card's printings from each printing's own outputs (with its `hand_cases`).

    Reprints often cite one hand case filed under one set, and the printing of that set may write its own
    generated case at the same path: a hand file is deleted only when no printing writes it, and once."""
    written = {path for printing in exemplars for path in outputs[key(printing)]['files']}
    claimed, result = set(), {}
    for printing in exemplars:
        row = {name: value for name, value in outputs[key(printing)].items() if name != 'instance_only'}
        row['deleted'] = sorted(path for path in row['deleted'] if path not in written and path not in claimed)
        claimed |= set(row['deleted'])
        result[key(printing)] = row
    return result


def path_grant(exemplars, conversion):
    """Each printing's written files, deleted hand files and support record, and each set's playtest evidence."""
    exact = set()
    for printing in exemplars:
        row = conversion[key(printing)]
        exact |= set(row['files']) | set(row['deleted']) | {support_path(printing['set'], printing['oracle_id']),
                                                             evidence_path(printing['set'])}
    required = sorted(support_path(printing['set'], printing['oracle_id']) for printing in exemplars)
    return {'exact': sorted(exact), 'required': required, 'max_changed_files': len(exact)}


def evidence(conversion):
    return {'compiler_tests': [], 'roundtrip_tests': [], 'runtime_tests': [], 'performance_workloads': [],
            'set_cases': sorted({case for row in conversion.values() for case in row['case_ids']}),
            'foundation_cases': sorted({case for row in conversion.values() for case in row['foundation_cases']})}


def hand_paths(conversion):
    return sorted({f"compliance/cases/sets/{case.split('.')[1]}/{case.split('.', 2)[2]}.mtg"
                   for row in conversion.values() for case in row['hand_cases']})


def validate(job):
    """A conversion's assignment is exactly its outputs: grant, evidence and claim all derive from them."""
    value = job['migration']
    conversion, exemplars = value.get('conversion'), value['exemplars']
    if not isinstance(conversion, dict) or set(conversion) != {key(printing) for printing in exemplars}:
        raise ValueError('a conversion lists exactly the outputs of each printing it converts')
    if len({printing['oracle_id'] for printing in exemplars}) != 1:
        raise ValueError('a conversion converts the printings of one card')
    for printing in exemplars:
        row, code = conversion[key(printing)], printing['set']
        prefix = f'set.{code}.'
        if (not isinstance(row, dict) or set(row) != ROW_KEYS
                or any(not isinstance(row[name], list) for name in ('hand_cases', 'case_ids', 'foundation_cases',
                                                                     'deleted'))
                or not row['hand_cases'] or not row['case_ids']
                # A reprint's record may cite a hand case filed under another set.
                or any(not isinstance(case, str) or contract.case_set(case) is None for case in row['hand_cases'])
                or any(not isinstance(case, str) or not case.startswith(prefix) for case in row['case_ids'])
                or row['case_ids'] != sorted(set(row['case_ids']))
                or row['foundation_cases'] != sorted(set(row['foundation_cases']))
                or any(not isinstance(case, str) or not case.startswith('foundation.')
                       for case in row['foundation_cases'])):
            raise ValueError(f'conversion of {printing["name"]} in {code} has invalid cases')
        directory = f'compliance/cases/sets/{code}/'
        if (not isinstance(row['files'], dict)
                or any(not path.startswith(directory) or not path.endswith(('.mtg', '.check'))
                       or not isinstance(digest, str) or SHA.fullmatch(digest) is None
                       for path, digest in row['files'].items())
                or any(not isinstance(path, str) or not path.startswith('compliance/cases/sets/')
                       or path in row['files'] for path in row['deleted'])
                or not isinstance(row['instances'], dict) or not set(row['instances']) <= set(row['case_ids'])
                or any(not isinstance(item, dict) or set(item) != INSTANCE_KEYS
                       or not isinstance(item['template'], str) or not item['template'].startswith('foundation.')
                       or not isinstance(item['bindings'], dict)
                       or any(not (type(bound) is int or (isinstance(bound, str) and bound))
                              for bound in item['bindings'].values())
                       for item in row['instances'].values())):
            raise ValueError(f'conversion of {printing["name"]} in {code} has invalid outputs')
    if value['exemplar_cases'] != hand_paths(conversion):
        raise ValueError('a conversion names the hand cases it replaces')
    if job['path_grant'] != path_grant(exemplars, conversion):
        raise ValueError('a conversion grant is exactly its outputs, deletions and records')
    if job['evidence'] != evidence(conversion):
        raise ValueError("a conversion's evidence is exactly its outputs' cases")
    if job['claims']['semantic'] != [f"migration:{KIND}:{value['subject']}"] or job['dependencies']:
        raise ValueError('a conversion claims only its card')


def promotions(job):
    """[(Oracle ID, [foundation cases, set cases])] per printing: what each record cites once converted."""
    conversion = job['migration']['conversion']
    return [(printing['oracle_id'], [*conversion[key(printing)]['foundation_cases'],
                                     *conversion[key(printing)]['case_ids']])
            for printing in job['migration']['exemplars']]


def sets(job):
    return sorted({printing['set'] for printing in job['migration']['exemplars']})


def check_outputs(root, job, read=None):
    """Every assigned output is its assigned bytes, every deleted hand file is gone, and every record lists exactly
    its instances. `read(path)` gives a path's bytes or None when absent (a worktree by default)."""
    root = Path(root)

    def worktree(relative):
        path = root / relative
        return path.read_bytes() if path.is_file() else None

    read = read or worktree
    conversion = job['migration']['conversion']
    for printing in job['migration']['exemplars']:
        row = conversion[key(printing)]
        for relative, expected in row['files'].items():
            actual = read(relative)
            if actual is None or hashlib.sha256(actual).hexdigest() != expected:
                raise ValueError('converted case differs from the assigned content: ' + relative)
        present = [relative for relative in row['deleted'] if read(relative) is not None]
        if present:
            raise ValueError('a converted hand case is still present: ' + ', '.join(present))
        record = read(support_path(printing['set'], printing['oracle_id']))
        listed = {value['case_id']: {'template': value['template'], 'bindings': value['bindings']}
                  for value in (json.loads(record).get('instances') or [])} if record is not None else None
        expected = {case: {'template': value['template'], 'bindings': dict(sorted(value['bindings'].items()))}
                    for case, value in row['instances'].items()}
        if listed != expected:
            raise ValueError('support record instances differ from the assigned conversion: '
                             + support_path(printing['set'], printing['oracle_id']))


def fresh_conversion(root, job, index=None):
    """(the job's conversion as this tree derives it, {printing key: candidate row}).

    The same derivation as the planner's, from the job's assigned hand cases: the editor refuses a job whose
    conversion differs from it on the base, and the integrator's drift predictor compares it on a new target."""
    import card_agent_template_conversion as conversion
    import card_class_cases as classes

    root = Path(root)
    index = classes.foundation_cases(root) if index is None else index
    assigned = job['migration']['conversion']
    rows, fresh = {}, {}
    for printing in job['migration']['exemplars']:
        row = conversion.candidates(root, printing['set']).get(printing['oracle_id'])
        if row is None:
            raise ValueError(f"{printing['name']} has no candidate row in {printing['set']}")
        hand = assigned[key(printing)]['hand_cases']
        fresh[key(printing)] = {**conversion.outputs(root, printing['set'], row, hand, index), 'hand_cases': hand}
        rows[key(printing)] = row
    return grouped(job['migration']['exemplars'], fresh), rows


def derive(root, jobs):
    """{job id: {'conversion': the tree's derivation} or {'error': why it has none}} for conversion jobs.

    The integrator's drift predictor (`card_agent_conversion_drift`) calls this in a child interpreter of the
    integration target's own tree, so a target whose generator renders a frozen conversion differently is found
    before the batch is frozen or retargeted onto it. The frozen hashes stay the contract (`check_outputs`); this
    only says whether the target still derives them. Keep the name and shape: the runtime that calls it may be
    older than the tree it evaluates."""
    import card_class_cases as classes

    root = Path(root)
    index = classes.foundation_cases(root)
    found = {}
    for job in jobs:
        try:
            found[job['job_id']] = {'conversion': fresh_conversion(root, job, index)[0]}
        except Exception as error:  # a refusal of this job on this tree, not a failure of the predictor
            found[job['job_id']] = {'error': f'{type(error).__name__}: {error}'[:2000]}
    return found


def generate(root, job):
    """Convert the printings in a clean worktree of the base, refusing a conversion that differs from the job."""
    import card_agent_draft as draft
    import card_class_cases as classes

    root = Path(root)
    validate(job)
    if draft.changed_paths(root, job['base_commit']):
        raise ValueError('a conversion requires a clean accepted worktree')
    assigned = job['migration']['conversion']
    index = classes.foundation_cases(root)
    fresh, rows = fresh_conversion(root, job, index)
    for printing in job['migration']['exemplars']:
        if fresh[key(printing)] != assigned[key(printing)]:
            raise ValueError(f"the conversion of {printing['name']} in {printing['set']} differs on this base")
    typed = classes.admission(root, list({row['oracle_id']: row for row in rows.values()}.values()))
    refused = sorted({row['name'] for row in rows.values() if not typed.get(row['oracle_id'])})
    if refused:
        raise ValueError('class admission refused ' + ', '.join(refused) + '; their hand cases stay')
    for printing in job['migration']['exemplars']:
        row, code = assigned[key(printing)], printing['set']
        generated = classes.cases(root, code, rows[key(printing)], index) or {}
        for case_id, (stem, mtg, check) in generated.items():
            if case_id in row['instances']:
                continue
            for suffix, text in (('.mtg', mtg), ('.check', check)):
                path = root / f'compliance/cases/sets/{code}/{stem}{suffix}'
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding='utf-8')
        for relative in row['deleted']:
            (root / relative).unlink()
        if row['instances']:
            classes.write_instances(root, code, printing['oracle_id'], row['instances'])
    check_outputs(root, job)


def generate_in_tree(root, job):
    """`generate` with the worktree's own class generator, in a child interpreter of its scripts.

    The planner derives a conversion with its base's own `migration-template-convert.py`, and the drift predictor
    re-derives it with the target's, so the editor must render it with the base's too. A publication can teach
    the class generator a new shape before the runtime moves: incident e96ccaea (2026-10-23) planned Warrior's
    Honor on main 03cc78fd5 as the new spell-pump-controlled class, and runtime e50bac068's `coverage` found no
    template for it and crashed the editor on `None.proofs`. Keep `generate(root, job)`: the base may be older
    than this runtime, and newer.
    """
    root = Path(root)
    request = {'root': str(root), 'path': [str(root / 'scripts'), str(root / 'compliance/runner')], 'job': job}
    try:
        result = subprocess.run((sys.executable, '-I', '-c', GENERATE_CHILD), input=json.dumps(request),
                                capture_output=True, text=True, cwd=root, timeout=GENERATE_TIMEOUT)
    except subprocess.TimeoutExpired as error:
        raise ValueError(f'the conversion generator of {root} exceeded {GENERATE_TIMEOUT} s') from error
    if result.returncode != 0:
        lines = (result.stderr or result.stdout).strip().splitlines()
        raise ValueError('the base tree refused the conversion: ' + (lines[-1] if lines else
                                                                    f'exit {result.returncode}'))


def completed_result(job):
    """The conversion's completed result. Its grant is exact, so it reports exactly the job's claims."""
    names = ', '.join(sorted({printing['name'] for printing in job['migration']['exemplars']}))
    message = f'Convert the hand-written cases of {names} to template instances'
    if len(message) > 72:   # the result contract's subject bound
        message = 'Convert hand-written card cases to template instances'
    return {'contract': contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': job['job_id'],
            'decision': 'completed',
            'summary': f'Converted the hand-written cases of {names} to template instances.'[:2048],
            'case_ids': job['evidence']['foundation_cases'] + job['evidence']['set_cases'],
            'test_filters': [], 'changed_semantics': list(job['claims']['semantic']),
            'changed_serialization': list(job['claims']['serialized_boundaries']),
            'remaining_clauses': [], 'commit_message': message, 'reason': ''}


def run(paths, job, runner, keep_worktree):
    """The no-model editor of a conversion: generate, then the ordinary check and gates, then the candidate."""
    runner.write_state(paths, 'converting-cases')
    generate_in_tree(paths['worktree'], job)
    environment = runner.agent_environment(paths, job)
    for command in ('check', 'gates'):
        runner.run_tools(paths, environment, command)
    runner.persist_tool_state(paths)
    result = completed_result(job)
    runner.contract.parse_result(result, job)
    paths['result'].write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    return runner.package_completed(paths, job, environment, result, keep_worktree,
                                    {'generated_without_model': True}, executor_checked=True)
