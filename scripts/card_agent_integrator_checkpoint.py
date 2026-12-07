"""Retain unverified integration work when main moves before a full gate passes.

This is neither a seal nor validation credit. Frozen assignments, reservations,
prior receipts and spent attempts remain unchanged. A successor must complete
normalization, the full gate and independent review on its new target.
"""

from contextlib import closing
import json
from pathlib import Path
import re
import tempfile

import card_agent_baseline as baseline
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator

CONTRACT = 'card-integrator-unverified-checkpoint-v1'
EVENT = 'integration-checkpoint-retained'


def report_value(report):
    if (not isinstance(report, dict) or set(report) != {'continue_on_main', 'reason'}
            or not isinstance(report['continue_on_main'], str)
            or not re.fullmatch('[0-9a-f]{40}', report['continue_on_main'])
            or not isinstance(report['reason'], str) or not 1 <= len(report['reason'].strip()) <= 2000):
        raise ValueError('checkpoint reply requires only continue_on_main (exact SHA) and a bounded reason')
    return report


def ancestors(request):
    manifest = request['manifest']
    return list(dict.fromkeys([request['head'], manifest['target'],
        *[manifest[key]['prior_commit'] for key in ('scope_amendment', 'target_reconciliation', 'packet_drop')
          if manifest.get(key) and manifest[key]['prior_commit']]]))


def check(root, request, report):
    report_value(report)
    if report['continue_on_main'] == request['target']:
        raise ValueError('checkpoint continuation requires a newer main target')
    if staging.git(root, 'status', '--porcelain'):
        raise ValueError('commit the retained checkpoint in a clean worktree first')
    if Path(staging.git(root, 'rev-parse', '--path-format=absolute', '--git-path', 'MERGE_HEAD')).exists():
        raise ValueError('finish the current merge before retaining its checkpoint')
    head = staging.git(root, 'rev-parse', 'HEAD')
    for previous in ancestors(request):
        baseline.ancestor(root, previous, head)
    return {'commit': head, 'tree': staging.git(root, 'rev-parse', 'HEAD^{tree}')}


def retained(db, batch):
    rows = integrator.payloads(db, EVENT, batch)
    if not rows:
        return None
    if len(rows) != 1:
        raise ValueError('batch has ambiguous unverified checkpoint history')
    value = rows[0][1]
    if value.get('digest') != staging.digest(value.get('checkpoint')):
        raise ValueError('retained unverified checkpoint digest changed')
    return value


def require_retained(db, batch, digest):
    value = retained(db, batch)
    if not value or value['digest'] != digest:
        raise ValueError('retarget lost its exact unverified checkpoint')
    checkpoint = value['checkpoint']
    row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    if (checkpoint.get('contract') != CONTRACT or checkpoint.get('status') != 'unverified'
            or checkpoint.get('publishable') is not False or checkpoint.get('batch_id') != batch
            or not row or checkpoint.get('manifest') != json.loads(row['manifest'])):
        raise ValueError('checkpoint cannot change its frozen batch or claim validation')
    report_value(checkpoint['report'])
    requests = [p for _, p in integrator.payloads(db, integrator.REQUESTED, batch)
                if p.get('round') == checkpoint['round']]
    if len(requests) != 1 or requests[0]['head'] != checkpoint['request_head']:
        raise ValueError('checkpoint lost the exact retained integration request')
    repo = staging.config(db)['repo']
    if baseline.commit(repo, checkpoint['commit']) != checkpoint['tree']:
        raise ValueError('checkpoint tree changed')
    request = {'head': checkpoint['request_head'], 'manifest': checkpoint['manifest']}
    for previous in ancestors(request):
        baseline.ancestor(repo, previous, checkpoint['commit'])
    return checkpoint


def result(value):
    checkpoint = value['checkpoint']
    return {'status': 'checkpointed', 'batch': checkpoint['batch_id'], 'round': checkpoint['round'],
            'commit': checkpoint['commit'], 'checkpoint_digest': value['digest'],
            'observed_main': checkpoint['observed_main'], 'validated': False}


def retain(config, batch, number, commit, report):
    config = integrator.configuration(config)
    report_value(report)
    if not isinstance(commit, str) or not integrator.SHA.fullmatch(commit) or type(number) is not int or number < 1:
        raise ValueError('checkpoint needs an exact commit and a positive round')
    staging.commit(config['repo'], commit)
    with integrator.operation_lock(config, wait_seconds=120):
        with closing(staging.connect(config['database'])) as db:
            integrator.require_repository(config, db)
            previous = retained(db, batch)
            if previous:
                checkpoint = require_retained(db, batch, previous['digest'])
                if (checkpoint['round'], checkpoint['commit'], checkpoint['report']) != (number, commit, report):
                    raise ValueError('retained checkpoint belongs to another exact commit or report')
                return result(previous)
            row = integrator.active_row(db, config, batch)
            pending = integrator.open_request(db, batch)
            if (not row or row['id'] != batch or row['status'] not in ('merging', 'conflict')
                    or not pending or pending['round'] != number or integrator.blocked(db, batch)):
                raise ValueError('checkpoint requires the current open integration request')
            manifest = json.loads(row['manifest'])
            boundary = dict(staging.config(db))
            if boundary['paused']:
                raise ValueError('owner pause blocks checkpoint retention')
            from card_agent_optimistic_retarget import require_history
            require_history(db, manifest)
        main = integrator.remote_main(config)
        if main == manifest['target']:
            raise ValueError('main has not advanced; continue repairing within the current turn')
        baseline.ancestor(config['repo'], manifest['target'], report['continue_on_main'])
        baseline.ancestor(config['repo'], report['continue_on_main'], main)
        tools = integrator.tested_tooling(config)
        request = {'head': pending['head'], 'target': manifest['target'], 'manifest': manifest}
        parent = Path(config['state_dir']) / 'checkpoint-checks'
        parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=parent) as directory:
            root = Path(directory) / 'source'
            staging.git(config['repo'], 'worktree', 'add', '--quiet', '--detach', str(root), commit)
            try:
                checked = check(root, request, report)
            finally:
                staging.git(config['repo'], 'worktree', 'remove', str(root))
        checkpoint = {'contract': CONTRACT, 'status': 'unverified', 'publishable': False,
            'batch_id': batch, 'round': number, 'manifest': manifest, 'request_head': pending['head'],
            **checked, 'report': report, 'observed_main': main, 'tooling_input_digest': tools}
        value = {'batch': batch, 'checkpoint': checkpoint, 'digest': staging.digest(checkpoint)}
        with closing(staging.connect(config['database'])) as db, db:
            db.execute('BEGIN IMMEDIATE')
            current = integrator.active_row(db, config, batch)
            if (not current or dict(current) != dict(row) or dict(staging.config(db)) != boundary
                    or integrator.blocked(db, batch) or integrator.open_request(db, batch) != pending
                    or retained(db, batch)):
                raise ValueError('integration request changed before checkpoint retention')
            staging.record(db, EVENT, value)
        return result(value)


def advance(config, row, value):
    import card_agent_optimistic_retarget as retarget
    import uuid
    main = integrator.remote_main(config)
    # A drifted conversion member dissolves the batch before its checkpoint continues (card_agent_conversion_drift);
    # the unverified checkpoint is not carried, as a dissolution never carries one.
    import card_agent_conversion_drift as conversion_drift
    dissolved = conversion_drift.before_retarget(config, row['id'], main)
    if dissolved is not None:
        return {**dissolved, 'discarded_checkpoint': value['digest']}
    request = {'expected_checkpoint_digest': value['digest'], 'expected_main': main,
               'approved_by': 'staging-integrator', 'reason': value['checkpoint']['report']['reason']}
    directory = Path(config['state_dir']) / 'worktrees' / uuid.uuid4().hex
    successor = retarget.retarget(config['database'], row['id'], request, directory, config['remote'])
    staging.prepare(config['database'], successor['batch'])
    return {**integrator.step_integrate(config, successor['batch']), 'retargeted_from': row['id'],
            'continued_checkpoint': value['digest']}
