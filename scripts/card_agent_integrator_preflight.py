"""Read-only batch authority checks available before the integrator ends a turn."""

from contextlib import ExitStack, closing, redirect_stdout
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import threading
import time

import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_execution as execution
import card_agent_reports as reports
from card_agent_optimistic_intake import readonly
from card_agent_optimistic_proposal import check
from card_agent_optimistic_retarget import require_history
from card_agent_resources import exclusive_check_lock
from card_agent_integrator_case_parse import check as parse_cases
import card_agent_integrator_characterization_preview as characterization_preview
import card_agent_integrator_card_sets as card_sets
import card_agent_integrator_narrow_reuse as narrow_reuse
import card_agent_integrator_conformance as conformance
from workflow_test_lane import binding as tooling_binding
import validation_timing as timing
from card_agent_paths import ROOT

CONTRACT = 'card-integrator-preflight-v1'


def semantic_risks(root, request):
    """Name diff shapes that need model reasoning before the expensive gate."""
    changed = staging.git(root, 'diff', '--no-renames', '--name-only', request['target'], '--').splitlines()
    engine = [path for path in changed if path.startswith((
        'crates/vizier-magic/src/game/', 'crates/vizier-magic-state/src/state/',
        'crates/vizier-rules/src/', 'crates/vizier-content-magic/src/',
        'crates/vizier-content-magic-compiler/src/'))]
    serialized = [path for path in changed if (
        path in ('crates/vizier-rules/src/model.rs', 'crates/vizier-rules/src/action_kind_tags.rs',
                 'crates/vizier-rules/src/captured_rule.rs', 'crates/vizier-content-magic/src/artifact.rs',
                 'crates/vizier-magic-state/src/state/topology.rs')
        or path.startswith(('crates/vizier-content-magic/src/artifact/', 'crates/vizier-magic-wire/src/')))]
    lifecycle_words = ('permission', 'exile', 'effect', 'zone', 'transition', 'duration')
    lifecycle = [path for path in engine if any(word in path.lower() for word in lifecycle_words)]
    payment = [path for path in engine if any(word in path.lower() for word in ('mana', 'payment', 'cost'))]
    analysis_artifacts = [path for path in changed if (
        path.startswith('fixtures/analysis/')
        and Path(path).suffix in ('.vzc', '.txt'))]
    risks = []
    if serialized:
        risks.append({
            'kind': 'serialized-contract', 'changed_paths': serialized,
            'required_review': 'Compare tags, enum meanings and operand arity with TASK.target. If a persisted '
                               'meaning changed, move every declared version boundary and add its contiguous '
                               'migration plus an old-artifact or old-checkpoint rejection test.',
        })
    if lifecycle:
        risks.append({
            'kind': 'object-lifecycle', 'changed_paths': lifecycle,
            'required_review': 'Prove concurrency, expiration, replacement, exact object incarnation, and '
                               'leave-and-reenter behavior. Lineage equality alone is not exact-incarnation proof.',
        })
    if payment:
        risks.append({
            'kind': 'payment-and-retained-state', 'changed_paths': payment,
            'required_review': 'Exercise optional/no-choice and repeated activations with different payments, '
                               'then spend part of the result after the linked subject moves. Prove leftover '
                               'resources remain restricted.',
        })
    if analysis_artifacts:
        risks.append({
            'kind': 'analysis-artifact-dependency', 'changed_paths': analysis_artifacts,
            'required_review': 'Trace each changed analysis artifact to every include_bytes! consumer and '
                               'observation snapshot. Regenerate or refresh dependent snapshots, including '
                               'embedded cardpack hashes, before the full gate.',
        })
    declared = request['manifest']['obligations'].values()
    focused = ('runtime_tests', 'foundation_cases', 'compiler_tests', 'roundtrip_tests')
    if engine and not any(item for obligation in declared for key in focused for item in obligation.get(key, [])):
        risks.append({
            'kind': 'focused-coverage-gap', 'changed_paths': engine,
            'required_review': 'The frozen packets declare card set cases but no focused engine/compiler '
                               'obligation. Add the missing focused regression in this integration turn; do '
                               'not send the packet back or treat the set case as lifecycle coverage.',
        })
    return {'changed_paths': changed, 'risks': risks,
            'instruction': 'Resolve each applicable risk with source inspection and a counterexample test before '
                           'starting --checks full. Validate reviewer repair advice against Oracle text and the '
                           'engine contract; the suggested repair is not the specification.'}


def admission_command(root):
    return [sys.executable, str(ROOT / 'scripts/check-build-cache.py'), '--root', str(root)]


def admit_build(root, directory):
    """Reject predictable host pressure before normalization consumes build time."""
    command = admission_command(root)
    with timing.span(directory / 'timeline.jsonl', 'build-admission',
                     binding={'command': command}), (directory / 'admission.log').open('w') as log:
        execution.bounded_run(command, cwd=root, stdout=log, stderr=subprocess.STDOUT,
                              check=True, timeout=120)


class MainAdvanced(ValueError):
    def __init__(self, request, live):
        super().__init__('main advanced during this integration; retain work for the new target')
        self.reply = {'continue_on_main': live['observed_main'],
                      'reason': f"main advanced from {request['target']} before the repair was submitted"}


def current_target(request, live):
    """The request's target is still main, or main moved only by the other lane's publications.

    With `parallel_lanes` a round keeps working on its frozen target when the
    other lane published (`moved_by_siblings`); the seal is retargeted and
    revalidated afterwards. Any other move asks for a checkpoint, as before.
    """
    if live['observed_main'] != request['target'] and not live.get('moved_by_siblings'):
        raise MainAdvanced(request, live)


def continuation(error):
    return {'status': 'held', 'failures': [], 'checkpoint_reply': error.reply,
            'next_action': 'Finish any in-progress merge and commit the retained work. Write checkpoint_reply '
                           'to a file outside the worktree, run --checks checkpoint --report PATH, then reply '
                           'with that JSON. The worker retains this unverified commit and resumes it on newer '
                           'main; the successor still needs its own full gate.'}


def require_request(config, db, request):
    integrator.require_repository(config, db)
    row = integrator.active_row(db, config, request.get('batch'))
    if (not row or row['id'] != request.get('batch') or row['status'] not in ('merging', 'conflict')
            or integrator.blocked(db, row['id'])):
        raise ValueError('this batch no longer has an active integration request')
    pending = integrator.open_request(db, row['id'])
    manifest = json.loads(row['manifest'])
    if (not pending or pending['round'] != request.get('round')
            or pending['head'] != request.get('head')
            or request.get('manifest_digest') != staging.digest(manifest)
            or request.get('target') != manifest['target'] or request.get('manifest') != manifest):
        raise ValueError('request changed; preserve work and obtain the current executor request')
    require_history(db, manifest)
    from card_agent_integrator_checkpoint import retained
    if retained(db, row['id']):
        raise ValueError('checkpoint already retained; wait for the current successor request')
    return row, pending, manifest


def handoff_findings(db, config, batch, manifest):
    """The handoff's refusals of this batch's frozen candidates, as preflight failures.

    `card_agent_optimistic_handoff.integration_proofs` is the check the handoff makes after the turn; it
    reads the staging history, the candidates' bundles and the runners' retained certifications, so it runs
    here, where the authority lives, and the worker receives its verdict with the rest of the context. With
    the failures it returns the claims the handoff will hold the merged tree to (`boundary_claims`, None for
    a batch it will not), which narrow applies to the integrator's tree (`boundary_findings`).
    """
    import card_agent_optimistic_handoff as handoff
    try:
        found, claims = handoff.integration_proofs(db, batch, manifest, config['repo'])
    except (ValueError, KeyError, TypeError, OSError) as error:
        return [{'check': 'handoff', 'message': HANDOFF_FROZEN + f'the frozen manifest: {error}'}], None
    return [{'check': 'handoff', 'job_id': job, 'message': HANDOFF_FROZEN + f'{job}: {error}'}
            for job, error in found if error is not None], claims


HANDOFF_FROZEN = ('The handoff after your turn verifies every frozen candidate and its packet review, and it '
                  'refuses this batch. A candidate is frozen when the batch is, so no change to your tree clears '
                  'this. Drop the packet it names (take its changes out, commit, check the reply with --checks '
                  'drop and reply with it) and integrate the rest; when every packet is refused, report the batch '
                  'blocked with this message so the repair supervisor fixes the review evidence or the tooling. '
                  'It refuses ')


def context(config, request):
    """Export live authority without accepting a proposal or running host builds."""
    config = integrator.configuration(config)
    digest = integrator.tested_tooling(config)
    with closing(readonly(config['database'])) as db:
        db.execute('BEGIN')
        row, pending, manifest = require_request(config, db, request)
        handoff, claims = handoff_findings(db, config, row['id'], manifest)
    from card_agent_optimistic_vocabulary_admission import resolve
    vocabulary = resolve(config['database'], request['batch'])
    if vocabulary:
        from card_agent_optimistic_vocabulary_refresh import expected
        encoded, record = expected(vocabulary)
        vocabulary = {'authority': vocabulary, 'baseline': encoded.decode(), 'record': record}
    siblings = None
    with integrator.operation_view(config):
        observed = integrator.publisher.remote_head(config['repo'], config['remote'])
        if config['parallel_lanes'] and observed != manifest['target']:
            from card_agent_integrator_lanes import siblings as moved_by
            siblings = moved_by(config, row['id'], manifest['target'], observed)
    return {'contract': CONTRACT, 'batch': row['id'], 'round': pending['round'],
            'head': pending['head'], 'manifest_digest': staging.digest(manifest),
            'target': manifest['target'], 'observed_main': observed, 'vocabulary': vocabulary,
            'executor_commit': staging.git(ROOT, 'rev-parse', 'HEAD'),
            'tooling_input_digest': digest, 'handoff': handoff, 'boundary_claims': claims,
            **({'moved_by_siblings': siblings} if siblings else {})}


def require_handoff(live):
    """Refuse what the handoff would refuse of the frozen candidates (`handoff_findings`)."""
    if found := live.get('handoff'):
        raise ValueError('\n'.join(item['message'] for item in found))


def authority(config, request, remote_authority):
    if not remote_authority:
        return context(config, request)
    import card_agent_optimistic_integrator_worker as worker
    config = worker.configuration(config)
    value = worker.remote(config, 'preflight-context', stdin=json.dumps(request), timeout=worker.context_timeout(request))
    expected = {key: request[key] for key in ('batch', 'round', 'head', 'target', 'manifest_digest')}
    if (value.get('contract') != CONTRACT or any(value.get(key) != item for key, item in expected.items())
            or not isinstance(value.get('observed_main'), str) or not integrator.SHA.fullmatch(value['observed_main'])
            or value.get('tooling_input_digest') != tooling_binding(ROOT)['input_digest']):
        raise ValueError('remote authority or tooling changed; retain work and use matching tested executor tooling')
    return value


def check_report(config, request, root, report, *, remote_authority=False):
    """Apply seal's live lineage and source contract without writing any state."""
    live = authority(config, request, remote_authority)
    current_target(request, live)
    require_handoff(live)
    result = check(root, request['manifest'], report, ancestors=(live['head'],))
    import card_agent_integrator_characterization as characterization
    base = request['manifest']['target']
    if ((root / characterization.legacy.BASELINE).exists()
            or staging.git(root, 'ls-tree', base, '--', characterization.legacy.BASELINE)):
        characterization.boundary(root, base, result['commit'], request['manifest'])
    return {**result, 'vocabulary_refresh': live['vocabulary']['record'] if live['vocabulary'] else None,
            **{key: live[key] for key in
            ('batch', 'round', 'head', 'target', 'executor_commit', 'tooling_input_digest')}}


def run(config, request, root, report, *, remote_authority=False):
    value = {'contract': CONTRACT, 'check': 'proposal', 'submitted': False}
    try:
        binding = check_report(config, request, root, report, remote_authority=remote_authority)
    except MainAdvanced as error:
        return {**value, **continuation(error)}
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        return {**value, 'status': 'failed', 'failures': [{'check': 'proposal', 'message': str(error)}],
                'next_action': 'Repair the reported cause and rerun this command within the same turn.'}
    return {**value, 'status': 'passed', 'binding': binding, 'failures': []}


def repair_authority():
    """What the plan tells the integrator it may change, and what it must list."""
    import card_agent_integrator_proof_sources as sources
    return {'gate': list(sources.PROTECTED), 'gate_keys': sources.PROTECTED_KEYS,
            'editable': 'Everything else, including the rest of scripts/: fix the tooling and tests you run into.',
            'report': 'List each file under scripts/ you changed in tooling_changes as {"path", "reason"}; a test file '
                      'that lost test functions also names them in "removed_tests".',
            'checks': '--checks narrow --report PATH reports a changed gate file, lost tests and unlisted tooling '
                      'changes and runs the Python tests you changed or touched, or that read a policy file you '
                      'changed; --checks full, final and the seal refuse them.'}


PLAN_NEXT_ACTION = ('Commit your repairs, write the report to a file outside the worktree, and run --checks narrow '
                    '--report PATH: with the report it also checks tooling_changes, lost tests and the '
                    'characterization baseline, and runs the Python tests your changes select, in minutes. '
                    'Then use --checks full and --checks final with the same report. '
                    'This plan grants no validation credit. A different candidate verifier '
                    'requires inspecting its own --list output before relying on this inventory.')


def characterization_baseline(root, base):
    """The characterization refresh's predicted refusal of HEAD's baseline (the staleness module), or None."""
    import card_agent_integrator_characterization_staleness as staleness
    try:
        return staleness.finding(root, base)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        return {'check': staleness.CHECK, 'message': f'cannot read the characterization baseline: {error}'}


def plan(config, request, root, report=None, *, remote_authority=False):
    """Expose prerequisites and budgets without normalizing or running builds."""
    import verify
    import card_agent_validation_plan as planner
    import card_agent_validation_scope as scope
    from card_agent_resources import verification_environment
    try:
        live = authority(config, request, remote_authority)
        current_target(request, live)
        selection = scope.describe(root, request['target'], working=True) if scope.supported(root) else None
        selected = verify.stages(card=selection is not None and selection['mode'] == 'native')
        if selection is not None:
            policy = planner.policy()
            selection = scope.decision(selected, selection, policy)
            selected = scope.select(selected, selection, policy)
        value = planner.describe(selected, root=root, base=request['target'],
                                 environment=verification_environment(), selection=selection)
        value['semantic_preflight'] = semantic_risks(root, request)
        if scope.supported(root):
            from card_agent_validation_slot import describe as build_slot_plan
            from card_agent_publication_prepare import plan as publication_plan
            value['build_cache'] = {**build_slot_plan(root), 'in_turn_preflight': (
                'The full preflight validates in this candidate checkout, on the Cargo target narrow and '
                'normalization built; the slot serves a vocabulary diagnostic checkout and independent validation.')}
            value['publication_preparation'] = publication_plan(root, request['target'])
            value['focused_packet_validation'] = {
                'mode': 'union-by-set-and-check-kind',
                'execution': 'One bound command prepares each set/check group and runs its exact case and Rust-test union.',
                'evidence': 'packet-union-report.json retains every original packet, card and evidence obligation.',
                'recovery': 'Read the named packet group in the retained log, repair its inputs, and rerun full preflight in this turn.',
                'computation_reuse': False,
            }
        verifier = root / 'scripts/verify.py'
        handoff = live.get('handoff') or []
        if handoff:
            value['status'] = 'failed'
        stale = characterization_baseline(root, request['target'])
        value['characterization_baseline'] = stale or {'check': 'characterization-baseline', 'status': 'current'}
        value.update(submitted=False, binding=live, failures=handoff,
                     early_build_admission={'command': admission_command(root), 'timeout_seconds': 120,
                         'ordering': 'Before snapshot preparation, normalization and packet builds.',
                         'repair': 'Inspect the retained admission.log and idle-cache cleanup plan; '
                                   'recover space, then rerun in this turn. No submission is consumed.'},
                     candidate_verifier_matches_executor=verifier.is_file() and not verifier.is_symlink()
                     and verifier.read_bytes() == (ROOT / 'scripts/verify.py').read_bytes(),
                     packet_obligations=request['manifest']['obligations'],
                     repair_authority=repair_authority(),
                     test_execution_budgets_seconds={'primary': verify.COLD_LIMIT_SECONDS,
                         'analysis_total': verify.analysis_lane.LIMIT_SECONDS,
                         'analysis_per_test': verify.analysis_lane.TEST_LIMIT_SECONDS},
                     next_action=(('First restore the characterization baseline: ' + stale['message'] + ' ')
                                  if stale else '') + PLAN_NEXT_ACTION)
        return value
    except MainAdvanced as error:
        return {'contract': planner.CONTRACT, 'validated': False, 'submitted': False, **continuation(error)}
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        return {'contract': planner.CONTRACT, 'status': 'failed', 'validated': False, 'submitted': False,
                'failures': [{'check': 'plan', 'message': str(error)}]}


def checkpoint(config, request, root, report, *, remote_authority=False):
    """Check an explicitly unverified continuation without consuming a round."""
    from card_agent_integrator_checkpoint import check as check_checkpoint
    value = {'contract': CONTRACT, 'check': 'checkpoint', 'submitted': False, 'validated': False}
    try:
        live = authority(config, request, remote_authority)
        binding = check_checkpoint(root, request, report)
        if live['observed_main'] == request['target']:
            raise ValueError('main has not advanced; continue repairing within the current turn')
        if report['continue_on_main'] != live['observed_main']:
            return {**value, **continuation(MainAdvanced(request, live))}
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        return {**value, 'status': 'failed', 'failures': [{'check': 'checkpoint', 'message': str(error)}],
                'next_action': 'Retain your work, repair the reported cause and rerun this check within the same turn.'}
    return {**value, 'status': 'passed', 'binding': {**live, **binding}, 'failures': []}


def drop(config, request, root, report, *, remote_authority=False):
    """Check a drop reply (card_agent_integrator_drop) against the live request and this tree without submitting.

    Main need not be the target: a drop on a moved main is re-scoped first and the successor's round is then
    retargeted before it starts, so no checkpoint comes between."""
    from card_agent_integrator_drop import check as check_drop
    value = {'contract': CONTRACT, 'check': 'drop', 'submitted': False, 'validated': False}
    try:
        live = authority(config, request, remote_authority)
        binding = check_drop(root, request, report)
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        return {**value, 'status': 'failed', 'failures': [{'check': 'drop', 'message': str(error)}],
                'next_action': 'Repair the reply or the tree and rerun this check within the same turn.'}
    return {**value, 'status': 'passed', 'binding': {**binding, 'batch': live['batch'], 'round': live['round']},
            'failures': [],
            'next_action': 'Reply with exactly the checked drop JSON. The coordinator re-scopes the batch without '
                           'these packets and resumes you on the new batch; rerun narrow, full and final for its '
                           'TASK there.'}


def final(config, request, root, report, output_parent, *, remote_authority=False):
    value = run(config, request, root, report, remote_authority=remote_authority)
    value['check'] = 'final'
    if value['status'] != 'passed':
        return value
    from card_agent_integrator_attestation import latest
    try:
        value['attestation'] = latest(output_parent, request, root, report,
                                      vocabulary_refresh=value['binding'].get('vocabulary_refresh'))
    except (ValueError, OSError, KeyError, TypeError) as error:
        value.update(status='failed', failures=[{'check': 'final', 'message': str(error)}],
                     next_action='Repair the reported cause and rerun --checks full, then --checks final within this turn.')
    return value


NARROW_RECORD = 'narrow-checks-passed.json'
RUST_SOURCES = ('crates', 'Cargo.toml', 'Cargo.lock')
TESTS_MANIFEST = 'target/verify/rust-test-binaries.json'  # the full gate's own, so its compile stays warm
MAX_NAMED_FAILURES = 60
STAGE_OUTPUT_SHOWN = 3000
# The gate's own cheap deterministic stages, in its order. Every one runs even after a failure. A third item
# names the stage's Cargo target under the worktree when the gate builds it apart from the default target, so
# the gate's later run of the same stage on the normalized tree compiles incrementally on narrow's build.
ARCHITECTURE_CHECK = 'scripts/check-card-scale-architecture.py'
PUBLICATION_MEMBERSHIP = '--publication-membership'
NARROW_STAGES = (
    ('format', ('python3', 'scripts/check-rust-format.py')),
    ('card-scale-architecture', ('python3', ARCHITECTURE_CHECK, 'check', '--defer-middle-tier-refresh')),
    ('structure', ('cargo', 'check', '--locked', '-p', 'vizier-structure')),
    # The gate's dependency-policy stage, under a second: a kernel crate that starts depending on a game crate is
    # the one shared-owner defect clippy and the tests compile happily (design/agents/card-worker.md).
    ('dependency-policy', ('python3', 'scripts/check-dependencies.py')),
    # --keep-going reports every crate's lints in one run: batch ae266d4d (2026-09-29) met a too_many_lines error in
    # vizier-content-magic-compiler, and only in its next narrow, 35 minutes later, the two in vizier-magic that cargo never
    # reached once the first crate failed.
    ('clippy-all-features', ('cargo', 'clippy', '--locked', '--workspace', '--all-targets', '--all-features',
                             '--keep-going', '--', '-D', 'warnings'), 'target/verify-checks'),
)
# A Rust stage's finding names every compiler error block, not the output's tail of build progress.
RUST_DIAGNOSTIC_STAGES = frozenset({'clippy-all-features', 'structure', 'rust-test-build'})
DIAGNOSTICS_SHOWN = 12000


def diagnostics(text):
    """Every `error` block cargo printed, with its source snippet, and nothing of the build's progress."""
    blocks, block = [], None
    for line in text.splitlines():
        if re.match(r'error(\[[A-Za-z0-9_]+\])?: ', line) and not line.startswith('error: could not compile'):
            if block:
                blocks.append(block)
            block = [line]
        elif block is not None:
            if line.strip():
                block.append(line)
            else:
                blocks.append(block)
                block = None
    if block:
        blocks.append(block)
    if not blocks:
        return text[-STAGE_OUTPUT_SHOWN:]
    shown = f'{len(blocks)} error(s):\n' + '\n\n'.join('\n'.join(block) for block in blocks)
    return shown if len(shown) <= DIAGNOSTICS_SHOWN else shown[:DIAGNOSTICS_SHOWN] + '\n[truncated; the log has the rest]'


def narrow_stages(root):
    """NARROW_STAGES, with the architecture check reading the card names publication will write.

    The full gate checks the normalized tree, whose supported source publication has rewritten from the
    verified support records; narrow checks the batch tree, whose source no card packet may edit. Batch
    04cb4ce2 (2026-09-26) verified M10's Lifelink: narrow passed, and 55 minutes later the gate's check
    named crates/vizier-magic/src/game/lifelink.rs a card-shaped module. The flag makes narrow read the
    names the gate will, for about twenty seconds. A candidate whose check predates the flag keeps its old
    command rather than failing on an argument its check never had.
    """
    script = Path(root) / ARCHITECTURE_CHECK
    predicts = script.is_file() and PUBLICATION_MEMBERSHIP in script.read_text(encoding='utf-8', errors='replace')
    return tuple((name, command + (PUBLICATION_MEMBERSHIP,), *target) if predicts and ARCHITECTURE_CHECK in command
                 else (name, command, *target) for name, command, *target in NARROW_STAGES)


def rust_sources(root):
    """What the lock binds: a full preflight's own normalization commits regenerated
    fixtures, and that must not send a passing tree back through these checks."""
    return ' '.join(staging.git(root, 'rev-parse', f'HEAD:{path}') for path in RUST_SOURCES)


def test_execution(text, wall_seconds, measurements):
    """A passing test stage's execution evidence for the gate (`narrow_reuse.execution_evidence`), or None when
    its output names no test or its measurements cannot be read: the gate then runs the stage itself."""
    import verify
    selected = verify.selected_tests(text)
    found, failures = verify.load_measurements(Path(measurements))
    if not selected or failures:
        return None
    return {'selected_tests': list(selected), 'wall_seconds': wall_seconds, 'measurements': found}


BENCH_TEST = 'hash_key::tests::the_bench_boards_keys_are_what_they_were'
ACCEPT_COMMAND = ('python3 scripts/accept-rust-test-selection.py && git add policy/required-tests.json && '
                  "git commit -m 'Accept the Rust test selection'")
SELECTION_SHOWN = 40


def selection_findings(root, selected, request):
    """The gate's comparison of the built selection with the accepted inventory (`verify.selection_failures`),
    the whole delta with its repair, and the Rust tests the frozen jobs declare; `(messages, record)`.

    The gate names only the first added and the first removed test, and `card_agent_test_inventory` and the
    packet union's exact test run refuse a declared test the selection lacks twenty minutes later.
    """
    import verify
    root = Path(root).resolve()
    primary, analysis = selected['primary'], selected['analysis']
    bots = selected.get('bot')
    messages = verify.selection_failures(primary, analysis, 'required Rust lanes', root=root, bot=bots)
    for index, message in enumerate(messages):
        if 'fingerprint' in message or 'unaccepted test' in message:
            messages[index] = message + '; a test you added is not in the accepted inventory. Run ' + ACCEPT_COMMAND
    chosen = set(primary) | set(analysis) | set(bots or ())
    record = {'selected': len(chosen)}
    accepted = json.loads((root / verify.TEST_SELECTION_RELATIVE).read_text(encoding='utf-8')).get('selected_tests')
    if isinstance(accepted, list):
        added, removed = sorted(chosen - set(accepted)), sorted(set(accepted) - chosen)
        record.update(added=added, removed=removed)
        if added or removed:
            def listed(names):
                return ', '.join(names[:SELECTION_SHOWN]) + (', ...' if len(names) > SELECTION_SHOWN else '')
            messages.append(
                f'the built selection differs from the accepted inventory: {len(added)} added'
                + (f' ({listed(added)})' if added else '') + f', {len(removed)} removed'
                + (f' ({listed(removed)})' if removed else '') + '. Accept the additions: ' + ACCEPT_COMMAND
                + ('. A removed accepted test is the test-loss rule\'s: restore it, or name it with its reason in the '
                   'report\'s tooling_changes removed_tests, then accept the selection in the same commit.' if removed else ''))
    try:
        from card_agent_test_inventory import declared_tests
        declared = declared_tests([packet['job'] for packet in (request or {}).get('manifest', {}).get('packets', [])])
    except (ValueError, KeyError, TypeError):
        declared = []
    record['declared_missing'] = missing = sorted(set(declared) - chosen)
    messages += [f'{name} is declared by a frozen job (compiler_tests, roundtrip_tests or runtime_tests) and is not '
                 'in the built selection; the test inventory and the packet union\'s exact test run refuse it. Add '
                 'the test, or restore its name, in this batch.' for name in missing[:SELECTION_SHOWN]]
    return messages, record


def bench_prediction(root, base, environment):
    """Publication preparation's verdict on moved bench board keys (`bench_board_keys.predict`), or why not."""
    import functools
    import bench_board_keys as bench
    from card_agent_resources import build_environment
    try:
        measured = functools.partial(bench.measure, environment=build_environment(environment))
        return bench.predict(Path(root), base, measured=measured)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        return {'status': 'unpredicted', 'reason': str(error)}


def executor_identity():
    """The trusted tooling's commit, which a reused stage must share: new tooling reruns every stage."""
    try:
        return staging.git(ROOT, 'rev-parse', 'HEAD')
    except Exception:
        return 'unidentified:' + str(ROOT.resolve())


# Narrow normalizes the tree it checks (2026-10-16). Batch 02fb90ddb8's round 1 ran narrow for 49 minutes, 27 of
# them normalization-0 and the card-sets check on a scratch copy, then full normalized the real tree (737 s) and
# the gate ran clippy, the test build, the corpus and card-sets again (793 s): normalization had rewritten 51 of
# the 92 paths the compile reads (the set packs and fixtures/cards) after narrow passed, so no Rust pass could
# stand in, and narrow's workspace tests had failed the twelve characterization shards the refresh re-records.
# Normalizing before the compile tier puts narrow's passes, full's normalization and the gate on one tree.
NORMALIZATION_CHECK = 'normalization'
# By stage, not position: the fallback path's bench board refresh follows publication, so the characterization
# refresh is the third stage or the fourth (`execution.normalization_stages`).
NORMALIZATION_FAILURE_CHECKS = {execution.PUBLICATION: 'publication-preparation',
                                execution.CHARACTERIZATION: 'characterization-refresh'}
CARD_SETS_CHECK = 'scripts/check-card-sets.sh'


def normalizes(request, live):
    """Whether narrow normalizes the batch tree itself: it has the frozen manifest normalization runs with, and
    live authority without a vocabulary refresh (full then validates a prepared source, not this tree)."""
    return bool((request or {}).get('manifest') and (request or {}).get('manifest_digest')
                and live is not None and not live.get('vocabulary'))


def restore_target_baseline(root, base):
    """Return the target's characterization baseline before narrow normalizes again, when an earlier
    normalization wrote HEAD's; the refresh re-records it on this tree. A baseline anything else wrote stays for
    the staleness finding to name (`characterization_baseline`). Returns the restore commit, or None."""
    import card_agent_integrator_characterization_staleness as staleness
    try:
        if staleness.finding(root, base) is None:
            return None
        commit = staleness.writer(root, base, 'HEAD')
        if commit is None:
            return None
        author, subject = staging.git(root, 'log', '-1', '--format=%an%x00%s', commit).split('\0', 1)
        if (author, subject) != staleness.NORMALIZATION:
            return None
        staging.git(root, 'restore', f'--source={base}', '--', staleness.legacy.BASELINE)
        staging.git(root, 'add', staleness.legacy.BASELINE)
        staging.git(root, '-c', 'user.name=Vizier Card Agent', '-c', 'user.email=card-agent@vizier.invalid',
                    'commit', '-q', '-m', 'Restore the target characterization baseline')
        return staging.git(root, 'rev-parse', 'HEAD')
    except (ValueError, OSError, subprocess.SubprocessError):
        return None   # the staleness finding below says what is wrong


def normalize_tree(root, output_parent, request, *, owned_groups=None):
    """Full's normalization, committed on the batch tree, so narrow's stages and the gate judge one tree.

    The same commands, reuse record and commits as `full_attempt` (`execution.normalize_publication`,
    `card_agent_normalization_reuse.Stages`): a later full attempt with the same tree adopts these stages, and a
    later narrow in the round adopts them when the tree is unchanged. Returns `(record, failure)`; the failure
    is the narrow finding for a stage that failed, with that stage's log tail."""
    from card_agent_normalization_reuse import Stages
    from card_agent_snapshots import materialize
    directory = Path(tempfile.mkdtemp(prefix='normalize-', dir=output_parent))
    record = {'directory': str(directory)}
    receipt = {'commit': staging.git(root, 'rev-parse', 'HEAD'), 'tree': staging.git(root, 'rev-parse', 'HEAD^{tree}'),
               'manifest': request['manifest']}
    stages = ()
    try:
        admit_build(root, directory)
        materialize(ROOT, root, 'integrator narrow normalization')
        stages = execution.tree_normalization_stages(request['manifest'], root)   # names a failed stage log
        with timing.span(directory / 'timeline.jsonl', 'narrow-normalization', binding={'commit': receipt['commit']}):
            execution.normalize_publication(receipt, root, directory,
                                            reuse=Stages(directory, request['manifest_digest'], owned=owned_groups))
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        logs = sorted(directory.glob('normalization-*.log'), key=lambda path: int(path.stem.rsplit('-', 1)[1]))
        index = int(logs[-1].stem.rsplit('-', 1)[1]) if logs else None
        tail = logs[-1].read_text(errors='replace')[-STAGE_OUTPUT_SHOWN:] if logs else str(error)[:STAGE_OUTPUT_SHOWN]
        stage = stages[index] if index is not None and index < len(stages) else None
        check = NORMALIZATION_FAILURE_CHECKS.get(stage, NORMALIZATION_CHECK)
        return {**record, 'status': 'failed', 'stage': index}, {'check': check, 'message': (
            f'normalization{"" if index is None else f"-{index}"} failed on this tree as it would in full'
            + (f' ({logs[-1]})' if logs else '') + '. Repair what the batch changed that it rejects, commit and rerun '
            'narrow; do not write regenerated artifacts, promotions or characterization hashes by hand. Tail: ' + tail)}
    return {**record, 'status': 'passed', 'proposal_commit': receipt['proposal_commit'], 'commit': receipt['commit'],
            'steps': [{'commit': step['commit'], **({'reused': step['reused']['from']} if step.get('reused') else {})}
                      for step in receipt['normalization']]}, None


def lint(root, output_parent, *, base=None, timeout=1800, environment=None):
    """Narrow's lint stages and clippy on HEAD as committed, without normalization, the test build or a long stage.

    The check for each repair before narrow: batch 8c81724f (2026-10-27) spent its first three narrow runs, 19:28
    to 20:56, on clippy findings that its own repairs had just introduced, each run behind a normalization. This
    runs the same commands as narrow's fast tier and reports every finding at once. Its passes go into narrow's
    reuse record like narrow's own, so a lint stage passed here is not run again; clippy's pass stands only while
    normalization leaves what the compile reads unchanged. It never stands in for narrow, which full requires.
    """
    output_parent = Path(output_parent).resolve()
    if output_parent.is_relative_to(Path(root).resolve()):
        raise ValueError('preflight evidence must be outside the candidate worktree')
    output_parent.mkdir(parents=True, exist_ok=True)
    value = {'contract': CONTRACT, 'check': 'lint', 'submitted': False}
    if staging.git(root, 'status', '--porcelain'):
        return {**value, 'status': 'failed', 'failures': [{'check': 'lint', 'message': 'commit the worktree first; this check binds committed sources'}]}
    failures, logs = [], []
    with (output_parent / 'lint.log').open('w') as out, redirect_stdout(out), exclusive_check_lock(output_parent / 'preflight.lock'):
        # The batch target as narrow records it, so each takes the other's passes.
        reuse = narrow_reuse.Passes(output_parent, root, base, executor_identity())
        value['reused'] = reuse.reused
        for name, command, *target in narrow_stages(root):
            if reuse.take(name):
                continue
            log = output_parent / f'lint-{name}.log'
            env = os.environ if environment is None else environment
            if target:
                env = {**env, 'CARGO_TARGET_DIR': str(Path(root) / target[0])}
            with log.open('w') as sink:
                code = subprocess.run(command, cwd=root, stdout=sink, stderr=subprocess.STDOUT, timeout=timeout,
                                      env=env).returncode
            logs.append(str(log))
            text = log.read_text(errors='replace')
            if code:
                failures.append({'check': name, 'message': diagnostics(text) if name in RUST_DIAGNOSTIC_STAGES
                                 else text[-STAGE_OUTPUT_SHOWN:]})
            else:
                reuse.passed(name)
    if not failures:
        return {**value, 'status': 'passed', 'failures': [], 'logs': logs,
                'next_action': 'Lint is clean on HEAD; run --checks narrow --report PATH.'}
    return {**value, 'status': 'failed', 'failures': failures, 'logs': logs,
            'next_action': 'Fix every finding, commit, and rerun --checks lint before narrow.'}


def narrow(root, output_parent, *, timeout=5400, environment=None, request=None, report=None, live=None, base=None,
           owned_groups=None):
    """Run the gate's cheap deterministic stages and every primary Rust test, and report it all at once.

    The full preflight prepares publication for about five minutes and stops at
    its first failure. Batches 9824c9ae and 53ecb6fc each ran it five or six
    times, and every failed run failed in workspace-tests on a different single
    test, because the runner stops at the first one: ten minutes and a dozen
    model calls per failing test. Before that, 53ecb6fc met its formatting,
    architecture, file-size and clippy findings one command at a time over an
    hour. This check does no preparation, never stops early, and records the
    Rust sources it passed on so that `full` can refuse sources it has not seen pass.

    Given the request, it also reports the integration authority findings (a changed gate file, a test file
    that lost tests the report does not name, and with a report an unlisted tooling change) and runs the
    Python test modules the batch changed or touched, which the gate's engine lane alone would miss. Given the
    live authority context (`live_context`), it reports the handoff's refusals of the frozen candidates too.

    Given the batch's base (`base`, or the request's target) and the live context's `boundary_claims`, it first
    holds the tree's diff from the base to the batch's serialized boundary claims, as the handoff will hold the
    proposal (`boundary_findings`). Given the base, it then parses every compliance case the batch changed
    (`card_agent_integrator_case_parse`), then runs the changed cases and the frozen jobs' declared cases through
    the adapter the gate will run them with, and, once otherwise passing, the whole corpus
    (`card_agent_integrator_conformance`), and runs full's normalization-0 (promotions and publication preparation) on a
    scratch copy of HEAD followed by the gate's card-sets check (`card_agent_integrator_card_sets`). A moved
    characterization hash or bench board key in the workspace
    tests is reported as the verdict full's refresh or publication's would give it
    (`card_agent_integrator_characterization_preview`, `bench_board_keys.predict`).

    Given the request's frozen manifest and the live context (`normalizes`), narrow runs full's normalization on
    the batch tree itself once the Git-only lint tier is clean, and commits it as full does (`normalize_tree`):
    the compile tier, the cases, the gate's card-sets check and the corpus then run on the normalized tree, the
    tree the gate checks, so their passes stand in for the gate's stages (`card_agent_integrator_narrow_reuse`)
    and the characterization shards pass as the refresh re-recorded them. The scratch-copy preview and the
    shard classification above are the fallback for a run that cannot normalize. `owned_groups` is the
    executor's census of the process groups it ran earlier in the round; a retained normalization stage is
    adopted only from among them.
    """
    import re
    output_parent = Path(output_parent).resolve()
    if output_parent.is_relative_to(root.resolve()):
        raise ValueError('preflight evidence must be outside the candidate worktree')
    output_parent.mkdir(parents=True, exist_ok=True)
    value = {'contract': CONTRACT, 'check': 'narrow', 'submitted': False}
    if staging.git(root, 'status', '--porcelain'):
        return {**value, 'status': 'failed', 'failures': [{'check': 'narrow', 'message': 'commit the worktree first; this check binds committed sources'}]}
    sources = rust_sources(root)
    runner = root / 'scripts/run-rust-tests.py'
    runner_text = runner.read_text(encoding='utf-8')
    keep_going = ('--keep-going',) if '--keep-going' in runner_text else ()
    lists_selection = '--list-selection' in runner_text
    stages = narrow_stages(root) + (('rust-test-build', ('python3', str(runner), '--compile-only', TESTS_MANIFEST)),)
    # The Git-only lint tier runs before normalization; the compile tier reads what normalization rewrites.
    lint_stages = tuple(item for item in stages if item[0] not in narrow_reuse.RUST_CHAIN)
    compile_stages = tuple(item for item in stages if item[0] in narrow_reuse.RUST_CHAIN)
    failures, logs = [], []
    base = base or (request or {}).get('target')
    normalizing = bool(base) and normalizes(request, live)
    normalized = False
    with (output_parent / 'narrow.log').open('w') as out, redirect_stdout(out), exclusive_check_lock(output_parent / 'preflight.lock'):
        def stage(name, command, target=None, env=None):
            log = output_parent / f'narrow-{name}.log'
            env = environment if env is None else env
            if target is not None:
                env = {**(os.environ if env is None else env), 'CARGO_TARGET_DIR': str(root / target)}
            with log.open('w') as sink:
                code = subprocess.run(command, cwd=root, stdout=sink, stderr=subprocess.STDOUT, timeout=timeout,
                                      env=env).returncode
            logs.append(str(log))
            return code, log.read_text(errors='replace')
        # A stage whose last pass in this round is at a commit HEAD differs from only in paths it does not read is
        # reused rather than run again (card_agent_integrator_narrow_reuse).
        reuse = narrow_reuse.Passes(output_parent, root, base, executor_identity())
        value['reused'] = reuse.reused
        # The corpus as the normalized copy runs it, when HEAD's set candidates lack cards the batch compiles.
        scratch_conformance = []
        if normalizing and (restored := restore_target_baseline(root, base)):
            # Narrow's own earlier normalization wrote HEAD's baseline and an input changed since: the target's
            # is the one the refresh re-records, so it is restored here rather than named for the model to restore.
            value['baseline_restored'] = restored
            reuse.rebind()
        if base and (stale := characterization_baseline(root, base)):
            failures.append(stale)
        if base and (claims := (live or {}).get('boundary_claims')) is not None:
            failures += boundary_findings(root, base, claims)
        if base:
            def check_cases(tree, env, deferred=False):
                """Parse the changed cases in `tree`, then run them; with `deferred`, only a card name the tree
                does not know yet is held back, for the normalized scratch copy to judge."""
                parsed, value['case_parse'] = parse_cases(tree, base, output_parent / 'narrow-case-parse.log',
                                                          environment=env, timeout=timeout)
                logs.append(value['case_parse']['log'])
                if deferred and parsed and all(UNKNOWN_CARD in item['message'] for item in parsed):
                    value['case_parse'].update(status='deferred', deferred=[item['message'] for item in parsed])
                    return True
                failures.extend(parsed)
                if not parsed:
                    reuse.passed('case-parse')
                    # The changed cases and the frozen jobs' declared cases, executed through the adapter the gate
                    # runs them with; the build warms the gate's adapter stage (card_agent_integrator_conformance).
                    ran, value['changed_cases'] = conformance.check_changed(
                        tree, base, request, output_parent / 'narrow-changed-cases.log',
                        environment=env, timeout=timeout)
                    failures.extend(ran)
                    logs.append(value['changed_cases']['log'])
                    if not ran:
                        reuse.passed('changed-cases')
                return False

            def normalized_checks(scratch, env):
                """The held-back cases, and then the corpus, on the normalized copy: batch ae266d4d (2026-09-29)
                passed the deferred case parse, then failed narrow's corpus on HEAD with the same unknown names, and
                its model refreshed the candidates by hand to get past it."""
                scratch_cases.append(check_cases(scratch, env))
                if not any(item.get('check') == 'case-parse' for item in failures) and base:
                    scratch_conformance.append(conformance.check_all(
                        scratch, base, output_parent / 'narrow-conformance.log', environment=env, timeout=timeout))

            scratch_cases = []

            def card_sets_preview(deferred):
                after = normalized_checks if deferred else None
                try:
                    found, value['card_sets'] = card_sets.preview(root, base, output_parent, request=request,
                                                                  environment=environment, timeout=timeout,
                                                                  after=after)
                except Exception as error:   # a predictor that cannot run never fails narrow; the gate still decides
                    found, value['card_sets'] = [], {
                        'status': 'unavailable',
                        'reason': f'{type(error).__name__}: {error}'[:STAGE_OUTPUT_SHOWN],
                        'note': 'the scratch-copy normalization could not run here; full\'s normalization and the '
                                'gate\'s card-sets check still run on the normalized tree'}
                failures.extend(found)
                if value['card_sets'].get('log'):
                    logs.append(value['card_sets']['log'])
                if value['card_sets'].get('status') == 'passed':
                    reuse.passed('card-sets')
                if deferred and not scratch_cases:
                    # Normalization failed or could not run, so the held-back names were never judged: its finding
                    # comes first; without one, the names are reported as HEAD parsed them.
                    held = value['case_parse']['deferred']
                    value['case_parse']['status'] = 'deferred-unjudged'
                    if not found:
                        failures.extend({'check': 'case-parse', 'message': message} for message in held)

            def card_sets_check():
                """The gate's card-sets check on the normalized tree, the command the gate runs on the same tree;
                its pass stands in for the gate's stage (`card-sets-gate`)."""
                from card_agent_resources import verification_environment
                code, text = stage('card-sets', (str(root / CARD_SETS_CHECK),), env=verification_environment(base=environment))
                value['card_sets'] = {'status': 'failed' if code else 'passed', 'tree': 'normalized',
                                      'log': str(output_parent / 'narrow-card-sets.log')}
                if not code:
                    reuse.passed('card-sets-gate')
                    return
                refusals = [(match['set'], match.group(0)) for match in card_sets.REFUSAL.finditer(text)]
                if refusals:
                    value['card_sets']['refusals'] = [line for _, line in refusals]
                    failures.extend({'check': card_sets.CHECK, 'message': card_sets.repair(set_code, line)}
                                    for set_code, line in refusals)
                else:
                    failures.append({'check': card_sets.CHECK, 'message': (
                        'the gate\'s card-sets check fails on the normalized tree; its log is '
                        f'{value["card_sets"]["log"]}. Tail: ' + text[-STAGE_OUTPUT_SHOWN:])})

        failures += (live or {}).get('handoff') or []
        built = True

        def run_stage(name, command, *target):
            nonlocal built
            code, text = stage(name, command, *target)
            if code:
                built = built and name != 'rust-test-build'
                failures.append({'check': name, 'message': diagnostics(text) if name in RUST_DIAGNOSTIC_STAGES
                                 else text[-STAGE_OUTPUT_SHOWN:]})
            else:
                reuse.passed(name)
        for name, command, *target in lint_stages:
            if not reuse.take(name):
                run_stage(name, command, *target)
        if normalizing and not failures:
            # Full's normalization, on this tree, before the stages that read what it rewrites.
            value['normalization'], failed = normalize_tree(root, output_parent, request, owned_groups=owned_groups)
            if failed:
                failures.append(failed)
            else:
                normalized = True
                reuse.rebind()
        elif normalizing:
            value['normalization'] = {'status': 'skipped', 'reason': 'the lint tier found something first'}
        value['normalized'] = normalized
        # The Rust chain shares one build, so it is reused whole or run whole.
        rust_reused = reuse.take(*narrow_reuse.RUST_CHAIN)
        for name, command, *target in compile_stages:
            if not rust_reused:
                run_stage(name, command, *target)
        if built and lists_selection and not rust_reused:
            # What the gate would select costs nothing to ask once the binaries exist, and asking here turns the
            # commonest twenty-minute full-preflight failure into a narrow one. A candidate built before this
            # existed keeps its old behaviour rather than failing on an argument its runner never had.
            code, text = stage('test-selection', ('python3', str(runner), '--list-selection', TESTS_MANIFEST))
            if code:
                failures.append({'check': 'test-selection', 'message': text[-STAGE_OUTPUT_SHOWN:]})
            else:
                try:
                    selected = json.loads(text.strip().splitlines()[-1])
                    messages, value['test_selection'] = selection_findings(root, selected, request)
                except (OSError, ValueError, KeyError, IndexError, ImportError) as error:
                    messages = [f'selection unreadable: {error}']
                failures += [{'check': 'test-selection', 'message': message} for message in messages]
                if not messages:
                    reuse.passed('test-selection')
        # The fast tier ends here: format, architecture, structure, clippy, the test build and the selection delta,
        # about eight minutes warm. Batch 66954988 (2026-10-04) ran six ~60-minute narrow passes, each surfacing one
        # finding this tier reports, with the corpus stages below re-run every time; a fast-tier finding now ends
        # the run, and the long stages run only on a tree the fast tier accepts.
        fast_failed = bool(failures)
        # The long stages share no build: the case chain runs through the adapter, the card-sets preview builds in
        # its own checkout, the Python tests need no Cargo, and the workspace tests hold the candidate target. On
        # 2026-10-09 the four ran one after another, 170 + 223 + 188 + 162 seconds a run, over twelve rounds; now
        # the chain, the Python tests and the workspace tests run beside each other, and the run takes the longest.
        beside = []

        def beside_the_tests(name, work):
            """Run `work` on a thread; `finish_beside` joins it and raises what it raised, as a stage run would."""
            outcome = {}

            def guarded():
                try:
                    work()
                except BaseException as error:   # re-raised on the main thread after the join
                    outcome['error'] = error
            thread = threading.Thread(target=guarded, name=f'narrow-{name}', daemon=True)
            thread.start()
            beside.append((thread, outcome))

        def finish_beside():
            for thread, outcome in beside:
                thread.join()
            for _, outcome in beside:
                if 'error' in outcome:
                    raise outcome['error']
            beside.clear()
        if fast_failed:
            value['tier'] = 'fast'
            value['skipped'] = [name for name in ('case-parse', 'changed-cases', 'card-sets', 'changed-python-tests',
                                                  'workspace-tests', 'required-analysis-tests', 'conformance')]
        elif base:
            def case_chain():
                if normalized:
                    # HEAD is the normalized tree: the cases parse against the refreshed candidates, and the gate's
                    # card-sets check runs on the tree the gate will check.
                    if not reuse.take('case-parse', 'changed-cases'):
                        check_cases(root, environment)
                    if not reuse.take('card-sets-gate'):
                        card_sets_check()
                    return
                # A case naming a card the batch newly compiles parses only once normalization has refreshed the
                # set candidates the adapter compiles in (fixtures/cards/sets/*/candidates.jsonl); batch d4851496
                # (2026-09-28) met five. Those cases are parsed and run again on the preview's normalized copy.
                deferred = False
                if not reuse.take('case-parse', 'changed-cases'):
                    deferred = check_cases(root, environment, deferred=card_sets.applies(root, base, request))
                # Full's normalization-0 and the gate's card-sets check, on a scratch copy of HEAD
                # (card_agent_integrator_card_sets); a few minutes here instead of a failed full attempt. The copy
                # builds in its own checkout and target: batch ae266d4d's narrow runs (2026-09-29) spent about 14
                # of their 32 minutes in it before it ran beside the workspace tests.
                if deferred or not reuse.take('card-sets'):
                    card_sets_preview(deferred)
            beside_the_tests('cases', case_chain)
        python_tests = {}
        if not fast_failed and request is not None and request.get('manifest'):
            def python_chain():
                python_tests['found'], python_tests['cost'] = authority_findings(root, request, report, output_parent, logs)
            beside_the_tests('python-tests', python_chain)
        named = canceled = 0
        if built and not rust_reused and not fast_failed:
            # With the selection and the per-test times the gate's run records, a clean pass stands in for the
            # gate's workspace-tests (narrow_reuse.TEST_STAGES): batch 8c81724f's gate (2026-10-27) ran the 5,305
            # primary tests for 1,331 s at the commit narrow had just passed them at.
            measurements = output_parent / 'narrow-workspace-tests.measurements.jsonl'
            measurements.unlink(missing_ok=True)
            started = time.monotonic()
            code, text = stage('workspace-tests', ('python3', str(runner), '--run-only', TESTS_MANIFEST, '--lane', 'primary', *keep_going),
                               env={**(os.environ if environment is None else environment),
                                    'VIZIER_TIMING_FILE': str(measurements)})
            if not code:
                reuse.passed('workspace-tests', execution=test_execution(text, time.monotonic() - started, measurements))
            if code:
                from card_agent_evidence import reported_failures
                ran, skipped = reported_failures(text.splitlines())
                names = [re.match(r'test (\S+) ', line).group(1) for line in ran]
                named, canceled = len(names), len(skipped)
                failures += [{'check': 'workspace-tests', 'message': name} for name in names[:MAX_NAMED_FAILURES]]
                if not names:  # a runner fault: the tail says which
                    failures.append({'check': 'workspace-tests', 'message': text[-STAGE_OUTPUT_SHOWN:]})
                elif base and not normalized:
                    # What full's refresh and publication's bench key refresh would make of the moved hashes. On a
                    # normalized tree the refresh has re-recorded the baseline already: a shard that still fails is a
                    # failure, as any other test's.
                    if preview := characterization_preview.preview(root, base, text, failures):
                        value['characterization_preview'] = preview
                    if any(BENCH_TEST in name for name in names):
                        value['bench_board_keys'] = bench_prediction(root, base, environment)
                        if finding := value['bench_board_keys'].get('finding'):
                            failures.append(finding)
                    # Shard failures the preview accepted as full's re-recording, and nothing else, are the
                    # gate's pass: the stage passed for reuse too.
                    if (not any(item.get('check') in ('workspace-tests', characterization_preview.CHECK) for item in failures)
                            and (value.get('characterization_preview') or {}).get('verdict') == 'rerecorded'
                            and named <= MAX_NAMED_FAILURES and not canceled
                            and not any(BENCH_TEST in name for name in names)):
                        reuse.passed('workspace-tests')
        finish_beside()   # the case chain's and the Python tests' findings decide whether the last two stages run
        if python_tests:
            failures += python_tests['found']
            value['python_tests'] = python_tests['cost']
        if built and not failures:
            # The last two stages the gate reaches, and between them a third of its long failures. The analysis
            # lane reuses the manifest narrow just built; the corpus runs through the adapter the changed-cases
            # stage built, the one the gate runs it with. Only a narrow that is otherwise passing pays for the
            # corpus, and that is the run that precedes a full preflight.
            if not reuse.take('required-analysis-tests'):
                code, text = stage('required-analysis-tests', ('python3', str(runner), '--run-only', TESTS_MANIFEST,
                                                               '--lane', 'analysis', '--process-mode', 'isolated',
                                                               '--report-only'))
                if code:
                    failures.append({'check': 'required-analysis-tests', 'message': text[-STAGE_OUTPUT_SHOWN:]})
                else:
                    reuse.passed('required-analysis-tests')
            if base and not reuse.take('conformance'):
                if scratch_conformance:
                    ran, value['conformance'] = scratch_conformance[0]
                    value['conformance']['tree'] = 'normalized copy'
                else:
                    ran, value['conformance'] = conformance.check_all(root, base, output_parent / 'narrow-conformance.log',
                                                                      environment=environment, timeout=timeout)
                failures += ran
                logs.append(value['conformance']['log'])
                if not ran:
                    reuse.passed('conformance')
    unreported = (' This run had no report, so it did not check tooling_changes: pass --report PATH to this '
                  'check before --checks full.') if request is not None and report is None else ''
    sources = rust_sources(root)   # unchanged by normalization, read again all the same
    if not failures:
        (output_parent / NARROW_RECORD).write_text(json.dumps({'sources': sources, 'commit': staging.git(root, 'rev-parse', 'HEAD')}) + '\n')
        return {**value, 'status': 'passed', 'sources': sources, 'failures': [], 'logs': logs,
                **({'note': unreported.strip()} if unreported else {})}
    if value.get('tier') == 'fast':
        return {**value, 'status': 'failed', 'sources': sources, 'failures': failures, 'failed_tests': named,
                'canceled_tests': canceled, 'logs': logs,
                'next_action': 'The fast tier (format, architecture, structure, clippy, test build, test selection) '
                               'found these, so the long stages were skipped: ' + ', '.join(value['skipped']) + '. '
                               'Fix them all, check each repair narrowly, commit, then rerun --checks narrow --report PATH; '
                               'the long stages run once the fast tier passes.' + unreported}
    return {**value, 'status': 'failed', 'sources': sources, 'failures': failures, 'failed_tests': named,
            'canceled_tests': canceled, 'logs': logs,
            'next_action': 'This is every finding, not the first. A failing test\'s panic follows its FAILED line in the '
                           'workspace-tests log. Fix them all, check each repair narrowly, commit, then rerun --checks narrow '
                           '--report PATH once.' + unreported}


BOUNDARY_CHECK = 'serialized-boundaries'
BOUNDARY_REPAIR = ('\nThe handoff applies this rule to the merged tree after the full gate and returns the batch to '
                   'you; this stage read it from Git now. You may change a serialized boundary no packet claims, '
                   'as long as the change follows the admission rules of its row in '
                   'policy/serialized-boundaries.json: move each version the row names by exactly one, append one '
                   'policy/version-migrations.json record per moved version from its target value to the new one '
                   'whose compatibility_test names tests in the tree, keep every proto field and enum value with '
                   'its number, and move no other version. Repair the change to follow them; keep it if the batch '
                   'needs it.')


def boundary_findings(root, base, claims):
    """The handoff's merged-tree boundary refusal (`merged_proof`), predicted on this tree from Git alone.

    The diff from the batch target to the working tree (committed, as narrow requires) is held to the claims the
    live authority computed as the handoff does (`integration_proofs`: the union of the packets' claims, with
    a grandfathered candidate's paths excused) and to the boundaries it opens beyond them. A pure read. Batch
    db501953 (2026-09-27) built a Phyrexian life payment through the wire crate, the client protocol and
    policy/version-migrations.json, which only the handoff would have refused, after a 60-minute full gate.
    """
    import card_agent_optimistic_handoff as handoff
    import card_agent_serialized_admission as serialized
    changed = staging.git(root, 'diff', '--no-renames', '--name-only', base, '--').splitlines()
    try:
        handoff.merged_obligations(base, claims, changed, serialized.TreeReader(root, base))
    except ValueError as error:
        return [{'check': BOUNDARY_CHECK, 'message': handoff.MERGED_REFUSED + str(error) + BOUNDARY_REPAIR}]
    return []


def live_context(config, request, *, remote_authority=False):
    """The live authority context for `narrow`, or None: narrow's own checks do not depend on it."""
    try:
        return authority(config, request, remote_authority)
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError):
        return None


def authority_findings(root, request, report, output_parent, logs, *, log_name='narrow-changed-python-tests.log'):
    """The integration authority checks, and the Python tests this batch changed or touched, as failures,
    with what the tests cost (`affected_tests(before_gate=True)`: the policy readers of both lanes)."""
    import time
    import card_agent_integrator_authority as repairs
    import verify
    try:
        head = staging.git(root, 'rev-parse', 'HEAD')
        failures = [{'check': check, 'message': message}
                    for check, message in repairs.findings(root, request['manifest'], head, report)]
        tests = repairs.affected_tests(root, request['target'], head, before_gate=True)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        return [{'check': 'authority', 'message': str(error)}], None
    cost = {'modules': tests, 'module_count': len(tests), 'seconds': 0.0,
            'budget_seconds': verify.COLD_LIMIT_SECONDS}
    if tests:
        log = Path(output_parent) / log_name
        started = time.monotonic()
        failures += repairs.run_tests(root, tests, log)
        cost['seconds'] = round(time.monotonic() - started, 1)
        logs.append(str(log))
        if cost['seconds'] > cost['budget_seconds']:
            cost['note'] = 'the selected Python modules took longer than the primary test budget'
    return failures, cost


def require_narrow_passed(root, output_parent):
    """Refuse the ten-minute full preflight on Rust sources the narrow checks have not passed."""
    record = Path(output_parent).resolve() / NARROW_RECORD
    tree = rust_sources(root)
    passed = json.loads(record.read_text())['sources'] if record.is_file() else None
    if passed == tree:
        return None
    return {'contract': CONTRACT, 'check': 'full', 'status': 'failed', 'submitted': False, 'failures': [{
        'check': 'full', 'message': ('--checks narrow has not passed on these committed Rust sources'
                                     + (' (it last passed before crates/ or the Cargo files changed)' if passed else '')
                                     + '; run it first. It needs no report, parses and runs the changed cases, runs format, '
                                       'architecture, structure, clippy, every Rust test and the conformance corpus without '
                                       'stopping, and reports every finding at once.')}]}


def full(config, request, root, report, output_parent, *, remote_authority=False, owned_groups=None):
    """Run the executor's normalization and full checks while retaining the turn.

    Normal batch normalization commits visible changes in the agent's worktree.
    A legacy vocabulary admission fixes its proposal SHA; use its prepared source
    in a diagnostic worktree, exactly as the independent validator does.
    `owned_groups` is the executor's census of the process groups its earlier
    attempts in this round ran; a retained normalization stage is adopted only
    from among them, so a caller without that census normalizes from scratch.
    """
    output_parent = Path(output_parent).resolve()
    if output_parent.is_relative_to(root.resolve()):
        raise ValueError('preflight evidence must be outside the candidate worktree')
    output_parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix='check-', dir=output_parent))
    binding = {key: request[key] for key in ('batch', 'round', 'head', 'target', 'manifest_digest')}
    journal = directory / 'timeline.jsonl'
    with timing.span(journal, 'full-preflight', binding=binding) as measured:
        value = full_attempt(config, request, root, report, output_parent, directory,
                             remote_authority=remote_authority, owned_groups=owned_groups)
        measured['status'] = value['status']
    value['timing'] = reports.describe(journal)
    (directory / 'result.json').write_text(json.dumps(value, indent=2) + '\n')
    return value


# The adapter's refusal of a card its compiled-in set candidates do not list yet (crates/vizier-compliance).
UNKNOWN_CARD = 'unknown canonical card name'


class CasesUnparsed(ValueError):
    NEXT_ACTION = ('Nothing past the report check ran. Each named case fails to parse in the compliance runner or '
                   'adapter the gate runs it with, and the message is theirs (the adapter\'s grammar is '
                   'crates/vizier-compliance/src/parse). Fix every named case, commit and rerun --checks full; a case '
                   'repair needs no new --checks narrow.')

    def __init__(self, findings):
        super().__init__('\n'.join(item['message'] for item in findings))
        self.findings = findings


class NormalizedCasesUnparsed(CasesUnparsed):
    NEXT_ACTION = ('Normalization ran and refreshed the set candidates, and each named case still fails to parse in '
                   'the adapter the gate runs it with: a card name the batch does not compile, or a case the grammar '
                   'refuses. Fix every named case, commit and rerun --checks full.')


class BaselineStale(ValueError):
    NEXT_ACTION = ('Nothing past the report check ran. Run the finding\'s command, which restores TASK.target\'s '
                   'characterization baseline and commits it, then rerun --checks full; the refresh re-records it. '
                   'Never write the hashes yourself: only the target\'s or the ones normalization proves are accepted.')

    def __init__(self, finding):
        super().__init__(finding['message'])
        self.finding = finding


def full_attempt(config, request, root, report, output_parent, directory, *, remote_authority=False,
                 owned_groups=None):
    value = {'contract': CONTRACT, 'check': 'full', 'submitted': False, 'directory': str(directory)}
    receipt = None
    from card_agent_integrator_lease import CapacityHeld, owned, require_parent
    try:
        with (directory / 'preflight.log').open('w') as log, redirect_stdout(log), exclusive_check_lock(output_parent / 'preflight.lock'), ExitStack() as stack:
            # First, in seconds, the checks that read only Git: the report against HEAD (its tooling_changes, lost
            # tests and gate files) and the characterization refresh's predicted refusal. Narrow binds only the Rust
            # sources, so a test or report edited after it passed reaches here; batch a9a5978c met both 3 and 18
            # minutes into its full runs.
            with timing.span(directory / 'timeline.jsonl', 'report-and-baseline', binding={'base': request['target']}):
                original = check_report(config, request, root, report, remote_authority=remote_authority)
                if stale := characterization_baseline(root, request['target']):
                    raise BaselineStale(stale)
            # Then the cases, parsed in a minute or a few: a case edited after narrow passed fails here.
            with timing.span(directory / 'timeline.jsonl', 'case-parse', binding={'base': request['target']}):
                parsed, value['case_parse'] = parse_cases(root, request['target'], directory / 'case-parse.log')
                # A card the batch newly compiles is known only once normalization has refreshed the set
                # candidates; those cases are parsed again on the normalized tree, below.
                deferred = bool(parsed) and all(UNKNOWN_CARD in item['message'] for item in parsed)
                if parsed and not deferred:
                    raise CasesUnparsed(parsed)
            if request.get('integration_resource'):
                resource = require_parent(config, request, remote_authority=remote_authority)
            else:
                resource = stack.enter_context(owned(config, request, output_parent / 'resource.json',
                    stage='preflight', remote_authority=remote_authority))
            if resource['status'] == 'held':
                raise CapacityHeld(resource)
            value['resource'] = resource
            admit_build(root, directory)
            receipt = {'commit': original['commit'], 'tree': original['tree'],
                       'manifest': request['manifest'], 'review': report}
            from card_agent_snapshots import materialize
            live = authority(config, request, remote_authority)
            current_target(request, live)
            vocabulary = live['vocabulary']
            checked_root = root
            if vocabulary:
                checked_root = directory / 'source'
                source = vocabulary['authority']['plan']['evidence']['source']['source_commit']
                staging.git(root, 'worktree', 'add', '--detach', str(checked_root), source)
            materialize(ROOT, checked_root, 'integrator in-turn preflight')
            if vocabulary:
                from card_agent_optimistic_vocabulary_refresh import apply_refresh, verify_refresh
                encoded = vocabulary['baseline'].encode()
                apply_refresh(receipt, checked_root, directory, vocabulary['authority'], encoded, vocabulary['record'])
                verify_refresh(receipt, checked_root, vocabulary['authority'], encoded, vocabulary['record'])
            else:
                from card_agent_normalization_reuse import Stages
                execution.normalize_publication(receipt, checked_root, directory,
                                                reuse=Stages(directory, request['manifest_digest'], owned=owned_groups))
            if deferred:
                with timing.span(directory / 'timeline.jsonl', 'case-parse-normalized',
                                 binding={'base': request['target']}):
                    parsed, value['case_parse_normalized'] = parse_cases(
                        checked_root, request['target'], directory / 'case-parse-normalized.log')
                    if parsed:
                        raise NormalizedCasesUnparsed(parsed)
            # The gate stages narrow already ran on a tree this one differs from only in paths they do not read
            # (card_agent_integrator_narrow_reuse.gate_reuse); the gate verifies each claim against the same record.
            # Every full attempt of 2026-10-09 ran clippy (115 s), the test build (194 s) and the corpus (536 s)
            # again after a normalization that had touched only the characterization baseline.
            reused = narrow_reuse.gate_reuse(output_parent, checked_root, request['target'], executor_identity())
            value['gate_reuse'] = reused
            # The candidate checkout's target holds narrow's build; only the diagnostic checkout needs a slot.
            execution.check_normalized(receipt, checked_root, directory, build_slot=checked_root is not root,
                                       reuse={'stages': reused, 'evidence': str(output_parent / narrow_reuse.RECORD)}
                                       if reused else None)
            # The Python tests the batch changed or touched, on the normalized tree: the gate ran the engine lane.
            import card_agent_integrator_authority as repairs   # `authority` is this module's live-authority call
            tests = repairs.affected_tests(checked_root, request['target'], staging.git(checked_root, 'rev-parse', 'HEAD'))
            failed = repairs.run_tests(checked_root, tests, directory / 'changed-python-tests.log') if tests else []
            value['changed_python_tests'] = tests
            if failed:
                raise ValueError('changed Python tests failed on the normalized tree; fix them, commit and rerun: '
                                 + '\n'.join(item['message'] for item in failed))
            proposed_report = {**report, 'target': staging.git(root, 'rev-parse', 'HEAD')}
            final = check_report(config, request, root, proposed_report, remote_authority=remote_authority)
            if authority(config, request, remote_authority)['vocabulary'] != vocabulary:
                raise ValueError('vocabulary authority changed during preflight; retain work and obtain current authority')
            # No late independent review follows a validated batch since packets are reviewed before
            # integration (2026-09-15), so its evidence job is not built here: a whole-backlog batch exceeds
            # that contract's 16 items of 32,000 characters (128 sixteen-card packets need items over 32 KiB).
            value.update(status='passed', binding=final, original_binding=original,
                         report=proposed_report, receipt=receipt, failures=[])
    except MainAdvanced as error:
        value.update(continuation(error))
        if receipt:
            value['receipt'] = receipt
    except CasesUnparsed as error:
        value.update(status='failed', failures=error.findings, next_action=error.NEXT_ACTION)
    except BaselineStale as error:
        value.update(status='failed', failures=[error.finding], next_action=BaselineStale.NEXT_ACTION)
    except CapacityHeld as error:
        value.update(status='held', resource=error.resource, failures=[],
                     next_action='Retain the current work and retry this preflight after capacity or owned-process recovery is available.')
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        value.update(status='failed', failures=[{
            'check': 'full', 'message': str(error), 'command': list(error.cmd) if isinstance(error, subprocess.CalledProcessError) else None,
        }], next_action='Read the retained logs, repair the cause in the current worktree, commit, and rerun within this turn.')
        if receipt:
            value['receipt'] = receipt
    value['logs'] = [reports.describe(path) for path in sorted(directory.rglob('*.log'))]
    return value
