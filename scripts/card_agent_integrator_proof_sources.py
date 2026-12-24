"""Integration repair authority: the integrator may change the tree; the files that judge a batch stay pinned."""

import importlib.util
import json
from pathlib import Path
import re

import card_agent_characterization as legacy
from card_agent_git_objects import regular_many
import card_agent_optimistic as staging
from card_agent_paths import ROOT

# The files that judge a batch: what validates it, adopts its preflight evidence, seals, hands off, verifies
# and publishes it, and the policy those read. A batch may not change them; everything else, including the rest
# of scripts/ (unit tests, class and template tooling, increment and index scripts, the dashboard), the
# integrator may repair in its batch and lists in its report (card_agent_integrator_authority).
#
# GATE_IN_TREE is what the batch's own checkout executes: validation runs `scripts/verify.sh` and the
# architecture check relative to the checkout (card_agent_optimistic_execution.validation_commands), and the
# narrow checks run the checkout's runners. A batch that changed them would judge itself, so they stay the
# target's copy. The card-integration lane runs only when every card_agent_validation_scope.TRUSTED_INPUTS
# file equals the runtime's copy (require_report recomputes the stages with the runtime's verify.py); those
# are held here too, since a change would send the batch to the full-repository gate route instead.
GATE_IN_TREE = (
    'scripts/verify.sh', 'scripts/verify.py',            # the production gate and the report it writes
    'scripts/card_agent_validation_plan.py',             # stage order and prerequisites
    'scripts/card_agent_validation_scope.py',            # card-lane stage selection and its trusted inputs
    'scripts/card_agent_integrator_narrow_reuse.py',     # which narrow passes a gate stage may stand on
    'scripts/supported_pack.py',                         # which pack the gate's stages read
    'policy/card-validation-lanes.json',                 # the selection policy those two read
    'scripts/release_binding.py',                        # binds the gate report to the tested commit and tree
    'scripts/validation_limits.py', 'scripts/validation_timing.py',   # the gate's time budgets and timeline
    'scripts/run-rust-tests.py', 'scripts/rust_test_manifest.py',     # Rust runner and its binary manifest
    'scripts/rust_test_lanes.py', 'scripts/rust_test_object_store.py',  # primary/analysis lanes, stored binaries
    'scripts/rust_bot_test_lane.py',                    # separate bot ownership and execution
    'scripts/rust_build_inputs.py', 'scripts/rust_cargo_configuration.py',  # whether built test binaries are
    'scripts/rust_configured_tools.py', 'scripts/card_agent_build_freshness.py',  # current for the tree
    'scripts/card_agent_cache_guard.py',                 # imported by verify.py for build-cache admission
    'policy/required-analysis-tests.json',               # the analysis lane's required tests
    'scripts/run-python-tests.py', 'scripts/workflow_test_lane.py',   # Python runner and lane selection
    'policy/python-test-lanes.json',                     # which Python modules each lane runs
    'scripts/run-conformance.sh', 'compliance/run.py', 'compliance/runner',  # the corpus runner and checker
    'scripts/compliance_budget_remeasure.py',            # the cases a loaded host pushed over their CPU budget
    'scripts/check-card-scale-architecture.py',          # consolidation check, gate stage, version registrations
    'scripts/check-tools.sh',                           # the rest of TRUSTED_INPUTS
    'scripts/card_agent_validation_slot.py', 'scripts/card_agent_publication_prepare.py',
    'scripts/update-publication-artifacts.sh', 'scripts/build-client-wasm.sh',
    'scripts/card_agent_optimistic_scope_metadata.py', 'scripts/card_agent_packet_union.py',
    'scripts/card_agent_tools.py', 'scripts/card-agent-epoch-build.py', 'scripts/card_agent_git_objects.py',
)
# GATE_IN_RUNTIME is what the pinned runtime executes from its own checkout. The batch's copy never judges the
# batch itself, but once published it is the next runtime's judge, so a change is a workflow repair with its
# own receipt rather than a batch repair.
GATE_IN_RUNTIME = (
    'scripts/card_agent_optimistic_integrator.py', 'scripts/card-agent-optimistic-integrator.py',  # the steps
    'scripts/card_agent_optimistic.py',                  # prepare, seal and the batch record
    'scripts/card_agent_optimistic_proposal.py', 'scripts/card_agent_optimistic_scope.py',  # the report contract
    'scripts/card_agent_optimistic_retarget.py',         # lineage a sealed proposal must keep
    'scripts/card_agent_integrator_submission.py', 'scripts/card_agent_integrator_checkpoint.py',  # submit, retain
    'scripts/card_agent_integrator_drop.py',             # re-scopes a batch without the packets it drops
    'scripts/card_agent_integrator_cases_only.py',       # seals a batch without a model
    'scripts/card_agent_validation_publication.py',      # the cases-only and generated-path allowances
    'scripts/card-agent-integrator-preflight.py', 'scripts/card_agent_integrator_preflight.py',  # in-turn checks
    'scripts/card_agent_integrator_case_parse.py',       # their first stage, the changed cases' parse
    'scripts/card_agent_integrator_conformance.py',      # the cases through the gate's adapter, in narrow
    'scripts/card_agent_integrator_characterization_staleness.py',  # their prediction of the refresh's refusal
    'scripts/card_agent_integrator_characterization_preview.py',    # and of its verdict on moved hashes
    'scripts/card_agent_integrator_authority.py',        # this boundary's in-turn and submission checks
    'scripts/card_agent_integrator_attestation.py',      # binds the full preflight to the submitted report
    'scripts/card_agent_optimistic_execution.py',        # normalization, validation commands, the exact-tree gate
    'scripts/card_agent_test_inventory.py',              # expected test inventory from the frozen jobs
    'scripts/card_agent_baseline.py', 'scripts/card_agent_reports.py',  # gate report proof and evidence
    'scripts/card_agent_optimistic_vocabulary_admission.py',  # vocabulary authority a batch may carry
    'scripts/card_agent_optimistic_vocabulary_refresh.py',
    'scripts/card_agent_preflight_adoption.py', 'scripts/card_agent_preflight_bundle.py',  # adopting in-turn
    'scripts/card_agent_preflight_signing.py', 'scripts/card_agent_preflight_producers.py',  # evidence as
    'scripts/card_agent_preflight_report_rebinding.py', 'scripts/card_agent_preflight_executor.py',  # validation
    'scripts/card_agent_optimistic_handoff.py', 'scripts/card_agent_optimistic_publication.py',  # hand off,
    'scripts/card_agent_publish.py', 'scripts/card_agent_semantic_gate.py',  # verify and publish
    'scripts/card_agent_integrator_characterization.py', 'scripts/card_agent_integrator_proof_sources.py',
    'scripts/card_agent_characterization.py', 'scripts/card-agent-characterization-probe.rs',  # the
    'scripts/card_agent_integrator_probe.py', 'scripts/card_agent_process.py',  # characterization gate and its
    'scripts/card_agent_resources.py',                   # pinned tools (integrator_characterization.TOOLS)
    'scripts/card_agent_integrator_baseline.py', 'scripts/card_agent_integrator_baseline_prepare.py',  # target
    'scripts/card_agent_integrator_baseline_publish.py',  # baseline repairs and their publication
)
# Retained characterization instrumentation; the retained case/.check pairs are added from the baseline.
PROTECTED = (legacy.CHARACTERIZATION, *GATE_IN_TREE, *GATE_IN_RUNTIME)
# A batch that adds a Rust test must accept it into the canonical selection
# (scripts/accept-rust-test-selection.py rewrites `selected_tests`), so only the keys that say what the gate
# requires are pinned. A removed test is held by the report's test-loss check instead.
PROTECTED_KEYS = {'policy/required-tests.json': ('schema_version', 'canonical_stage', 'required', 'separate_lanes')}
BOUNDARIES = 'policy/compatibility-versions.json'
MIGRATIONS = 'policy/version-migrations.json'


def gate_path(path):
    """Whether `path` is one of the files that judge a batch."""
    return any(path == item or path.startswith(item + '/') for item in PROTECTED)


def gate_listing():
    """The gate, grouped by directory so the message stays readable."""
    groups = {}
    for item in PROTECTED:
        directory, _, name = item.rpartition('/')
        groups.setdefault(directory, []).append(name)
    return '; '.join(f'{directory}/{{{",".join(names)}}}' if len(names) > 1 else f'{directory}/{names[0]}'
                     for directory, names in groups.items())


def gate_message(changed):
    """What the integrator reads when it changed the gate: what, what to do, and the whole gate last."""
    return ('this integration changes files that judge a batch: ' + ', '.join(changed)
            + '. Restore them to TASK.target (git checkout TASK.target -- PATH, then commit). Everything else, '
            'including the rest of scripts/, you may fix in this batch and list in the report\'s tooling_changes. '
            'If the fix you need is in the gate itself, keep your work and report it blocked, naming the gate '
            'file and the change: that is a workflow repair. The gate (PROTECTED in '
            'scripts/card_agent_integrator_proof_sources.py): ' + gate_listing() + '; keys '
            + ', '.join(f'{path} {"/".join(keys)}' for path, keys in PROTECTED_KEYS.items())
            + '; and the retained characterization case/.check pairs.')


def changed_keys(root, base, source):
    """Pinned keys of a partly protected policy file that differ between `base` and `source`."""
    changed = []
    for path, keys in PROTECTED_KEYS.items():
        if not legacy.git(root, 'diff', '--no-renames', '--name-only', base, source, '--', path):
            continue
        before, after = (json.loads(legacy.blob(root, commit, path)) if legacy.git(root, 'ls-tree', commit, '--', path)
                         else {} for commit in (base, source))
        changed += [f'{path} {key}' for key in keys if before.get(key) != after.get(key)]
    return changed


def regular(root, commit, path, *, executable=False):
    mode = r'100(?:644|755)' if executable else '100644'
    entry = legacy.git(root, 'ls-tree', commit, '--', path)
    if not re.fullmatch(mode + r' blob [0-9a-f]{40}\t' + re.escape(path), entry):
        raise ValueError('integration proof requires an existing regular file: ' + path)
    return legacy.blob(root, commit, path)


def require_manifest(root, base, source, manifest):
    if not isinstance(manifest, dict) or manifest.get('target') != base or not manifest.get('packets'):
        raise ValueError('integration proof requires the frozen batch manifest and its exact target')
    ancestors = [base, *[item['candidate']['commit'] for item in manifest['packets']]]
    for key in ('target_reconciliation', 'scope_amendment', 'packet_drop'):
        if manifest.get(key) and manifest[key]['prior_commit']:
            ancestors.append(manifest[key]['prior_commit'])
    for ancestor in dict.fromkeys(ancestors):
        legacy.git(root, 'merge-base', '--is-ancestor', ancestor, source)
    return {'manifest_digest': staging.digest(manifest), 'target': base, 'source': source}


def require_sources(root, base, source, baseline):
    cases = legacy.baseline_case_paths(baseline)
    changed = legacy.git(root, 'diff', '--no-renames', '--name-only', base, source,
                         '--', *PROTECTED, *cases).splitlines()
    changed += changed_keys(root, base, source)
    if changed:
        raise ValueError('integration changed protected proof instrumentation or retained case assertions: '
                         + gate_message(changed))
    for commit in (base, source):
        regular_many(root, commit, (legacy.CHARACTERIZATION, *cases))


def versions(root, base, source):
    """Keep registered history and run the pinned contiguous migration checker."""
    old = json.loads(regular(root, base, BOUNDARIES))['boundaries']
    current = json.loads(regular(root, source, BOUNDARIES))['boundaries']
    previous = json.loads(regular(root, base, MIGRATIONS))
    migrations = json.loads(regular(root, source, MIGRATIONS))
    by_id = {item['id']: item for item in current}
    for item in old:
        if item['id'] not in by_id or by_id[item['id']]['baseline'] != item['baseline']:
            raise ValueError('integration must retain the registered version baseline: ' + item['id'])
    if any(item not in migrations for item in previous):
        raise ValueError('integration must retain existing version migration records')
    path = ROOT / 'scripts/check-card-scale-architecture.py'
    spec = importlib.util.spec_from_file_location('integrator_version_policy', path)
    policy = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(policy)
    actual = policy.version_inventory(root)
    failures = policy.version_failures({'versions': actual}, current, migrations)
    values = {item['constant']: item['value'] for item in actual}
    if ('MTG_SCHEMA_VERSION' in values and 'MTG_WIRE_SCHEMA_VERSION' in values
            and values['MTG_SCHEMA_VERSION'] != values['MTG_WIRE_SCHEMA_VERSION']):
        failures.append('MTG_SCHEMA_VERSION and MTG_WIRE_SCHEMA_VERSION must advance together')
    if failures:
        raise ValueError('integration version registration: ' + '; '.join(failures))
    return {'declarations': actual, 'boundaries_sha256': legacy.digest(regular(root, source, BOUNDARIES)),
            'migrations_sha256': legacy.digest(regular(root, source, MIGRATIONS))}
