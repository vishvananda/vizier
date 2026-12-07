"""Prepare exact sealed-proposal inputs; never grant compatibility or acceptance."""
from contextlib import closing
import copy
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_resources as resources
import card_agent_optimistic_retarget as retarget
import card_agent_reports as reports

PREFIX = 'vocabulary-proof-source'
MAX_PREPARATIONS = 3


def checked_proposal(db, batch, expected_digest):
    if staging.config(db)['paused']:
        raise ValueError('owner pause blocks proof preparation')
    row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    if not row or row['status'] not in {'review-required', 'validation-failed'}:
        raise ValueError('proof preparation requires an idle sealed proposal')
    receipt, manifest = json.loads(row['receipt']), json.loads(row['manifest'])
    if (staging.digest(receipt) != expected_digest or receipt['manifest'] != manifest
            or receipt['batch_id'] != batch or staging.digest(manifest)[:24] != batch
            or receipt['status'] != 'requires-combined-validation'):
        raise ValueError('exact sealed proposal changed')
    retarget.require_history(db, manifest)
    root = Path(row['worktree'])
    if (staging.git(root, 'rev-parse', 'HEAD') != receipt['commit']
            or staging.git(root, 'rev-parse', 'HEAD^{tree}') != receipt['tree']
            or staging.git(root, 'status', '--porcelain')):
        raise ValueError('sealed proposal source changed')
    original = handoff.proposal_proof({**receipt, 'proposal_commit': receipt['commit']}, manifest, root)
    if original != receipt:
        raise ValueError('proposal no longer matches its sealed proof')
    history = [(r['id'], r['kind'], json.loads(r['payload'])) for r in db.execute('SELECT * FROM history ORDER BY id')]
    frozen = handoff.event(history, 'batch-frozen', batch, {'manifest_digest': staging.digest(manifest)})
    handoff.event(history, 'consolidation-sealed', batch, {'receipt_digest': expected_digest}, frozen)
    packets = [handoff.packet_proof(db, history, p, manifest, root, receipt['commit']) for p in manifest['packets']]
    return row, receipt, packets


def normalize(receipt, root, directory):
    from card_agent_snapshots import materialize
    materialize(execution.ROOT, root, 'optimistic vocabulary proof preparation')
    # Only generator-owned publication metadata and test inventory are prepared.
    # Characterization, full validation and review remain independent gates.
    commands = execution.artifact_normalization_commands(receipt, directory, root)
    return execution.run_normalization(commands, root, directory)


@resources.metered('diagnostic')
def prepare(database, batch, directory, *, expected_receipt_digest, reason):
    if not isinstance(reason, str) or not reason.strip() or len(reason) > 2000:
        raise ValueError('bounded proof preparation requires an operator reason')
    directory = Path(directory).resolve()
    if directory.exists():
        raise ValueError('proof preparation requires a new retained directory')
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row, receipt, packets = checked_proposal(db, batch, expected_receipt_digest)
        prior = [json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=?', (PREFIX + '-started',))
                 if json.loads(r[0]).get('receipt_digest') == expected_receipt_digest]
        if len(prior) >= MAX_PREPARATIONS:
            raise ValueError('retained proof preparation allowance exhausted')
        binding = {'batch': batch, 'receipt_digest': expected_receipt_digest,
                   'proposal_commit': receipt['commit'], 'proposal_tree': receipt['tree'],
                   'base_commit': receipt['manifest']['target'], 'directory': str(directory),
                   'packets': packets, 'reason': reason, 'attempt': len(prior) + 1,
                   'allowance': MAX_PREPARATIONS, 'acceptance_authority': False,
                   **resources.resource_binding()}
        staging.record(db, PREFIX + '-started', binding)
    try:
        directory.mkdir(parents=True, exist_ok=False)
        with (directory / 'proposal.json').open('x') as artifact:
            json.dump(receipt, artifact, indent=2)
        root = directory / 'source'
        staging.git(Path(row['worktree']), 'worktree', 'add', '--detach', str(root), receipt['commit'])
        retained = normalize(copy.deepcopy(receipt), root, directory)
        if staging.git(root, 'status', '--porcelain'):
            raise ValueError('prepared source is not clean')
        source_commit = staging.git(root, 'rev-parse', 'HEAD')
        for ancestor in (receipt['commit'], binding['base_commit']):
            staging.git(root, 'merge-base', '--is-ancestor', ancestor, source_commit)
        result = {**binding, 'source': str(root), 'source_commit': source_commit,
                  'source_tree': staging.git(root, 'rev-parse', 'HEAD^{tree}'),
                  'normalization': retained, 'proposal': reports.describe(directory / 'proposal.json'),
        'remaining_gates': ['vocabulary compatibility authority', 'characterization',
                            'full validation', 'publication', 'settlement']}
        with closing(staging.connect(database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            checked_proposal(db, batch, expected_receipt_digest)
            with (directory / 'prepared.json').open('x') as artifact:
                json.dump(result, artifact, indent=2)
            artifact = reports.describe(directory / 'prepared.json')
            staging.record(db, PREFIX + '-completed', {**result, 'artifact': artifact})
            event_id = db.execute('SELECT last_insert_rowid()').fetchone()[0]
        return {**result, 'preparation_event': event_id, 'preparation_artifact': artifact}
    except BaseException as error:
        with closing(staging.connect(database)) as db, db:
            staging.record(db, PREFIX + '-failed', {**binding, 'error': str(error)[:1500]})
        raise


def verify(database, batch, event_id, *, historical=False):
    """Recheck coordinator-recorded preparation; caller files are not anchors."""
    with closing(staging.connect(database)) as db:
        event = db.execute('SELECT * FROM history WHERE id=? AND kind=?',
                           (event_id, PREFIX + '-completed')).fetchone()
        if not event:
            raise ValueError('missing trusted proof preparation event')
        saved = json.loads(event['payload'])
        if saved['batch'] != batch:
            raise ValueError('proof preparation belongs to another batch')
        if not historical:
            checked_proposal(db, batch, saved['receipt_digest'])
        handoff.retained(saved['artifact'])
        value = json.loads(Path(saved['artifact']['path']).read_bytes())
        if value != {key: item for key, item in saved.items() if key != 'artifact'}:
            raise ValueError('prepared artifact differs from coordinator history')
        handoff.retained(value['proposal'])
        if historical:
            # Validation changes the batch receipt, but cannot rewrite the
            # original seal, candidate grants or prepared executable source.
            proposal = json.loads(Path(value['proposal']['path']).read_bytes())
            row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
            if (not row or row['status'] in {'scope-superseded', 'target-superseded', 'dissolved', 'drop-superseded'}
                    or json.loads(row['manifest']) != proposal['manifest']
                    or staging.digest(proposal) != saved['receipt_digest']):
                raise ValueError('historical preparation lost its exact unsuperseded proposal')
            manifest = proposal['manifest']
            retarget.require_history(db, manifest)
            root = Path(row['worktree'])
            if handoff.proposal_proof({**proposal, 'proposal_commit': proposal['commit']}, manifest, root) != proposal:
                raise ValueError('historical proposal proof changed')
            history = [(r['id'], r['kind'], json.loads(r['payload'])) for r in db.execute('SELECT * FROM history ORDER BY id')]
            frozen = handoff.event(history, 'batch-frozen', batch, {'manifest_digest': staging.digest(manifest)})
            handoff.event(history, 'consolidation-sealed', batch, {'receipt_digest': saved['receipt_digest']}, frozen)
            packets = [handoff.packet_proof(db, history, p, manifest, root, proposal['commit'], row['status']=='settled') for p in manifest['packets']]
            if packets != value['packets']:
                raise ValueError('historical preparation candidate lineage changed')
        for step in value['normalization']:
            handoff.retained(step['log'])
        source = Path(value['source'])
        if (staging.git(source, 'rev-parse', 'HEAD') != value['source_commit']
                or staging.git(source, 'rev-parse', 'HEAD^{tree}') != value['source_tree']
                or staging.git(source, 'status', '--porcelain')):
            raise ValueError('prepared execution source changed')
        for ancestor in (value['proposal_commit'], value['base_commit']):
            staging.git(source, 'merge-base', '--is-ancestor', ancestor, value['source_commit'])
        return {**value, 'preparation_event': event_id, 'preparation_artifact': saved['artifact']}
