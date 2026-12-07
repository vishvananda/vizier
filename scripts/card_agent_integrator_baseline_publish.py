"""Transport a separately validated/reviewed target repair through the single publisher."""

import base64
from contextlib import closing
import hashlib
import json
from pathlib import Path

import card_agent_integrator_baseline as baseline
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_integrator_worker as worker
import card_agent_optimistic_publication as publication
import card_agent_publish as publisher
import card_agent_reports as reports
import card_agent_store as store
from card_agent_integrator_lease import REQUEST_FIELDS

CONTRACT = 'card-integrator-target-baseline-publication-v1'
ENTITY = 'optimistic-target-baseline'
FILES = ('prepared.json', 'gate.json', 'review.json')
FILE_LIMIT = 8 * 1024 * 1024


def decode(value):
    if (not isinstance(value, dict) or set(value) != {'contract', 'request', 'artifacts'}
            or value['contract'] != CONTRACT or not isinstance(value['request'], dict)
            or set(value['request']) != set(REQUEST_FIELDS)
            or type(value['request']['round']) is not int or value['request']['round'] < 1
            or not isinstance(value['artifacts'], dict) or set(value['artifacts']) != set(FILES)):
        raise ValueError('baseline publication requires its exact request and three retained artifacts')
    decoded = {}
    for name in FILES:
        encoded = value['artifacts'][name]
        if not isinstance(encoded, str) or not 0 < len(encoded) <= (FILE_LIMIT * 4 // 3 + 4):
            raise ValueError('baseline publication artifact exceeds its bound')
        data = base64.b64decode(encoded, validate=True)
        if not 0 < len(data) <= FILE_LIMIT or not isinstance(json.loads(data), dict):
            raise ValueError('baseline publication artifacts must be bounded JSON objects')
        decoded[name] = data
    return decoded


def history_request(config, request):
    """Historical replay keeps exact request authority without reopening a batch."""
    with closing(staging.connect(config['database'])) as db:
        integrator.require_repository(config, db)
        row = db.execute('SELECT manifest FROM batches WHERE id=?', (request['batch'],)).fetchone()
        issued = [entry for _, entry in integrator.payloads(db, integrator.REQUESTED, request['batch'])
                  if entry['round'] == request['round']]
        if (not row or json.loads(row[0]) != request['manifest']
                or staging.digest(request['manifest']) != request['manifest_digest']
                or request['batch'] != request['manifest_digest'][:24]
                or request['manifest']['target'] != request['target']
                or len(issued) != 1 or issued[0]['head'] != request['head']):
            raise ValueError('baseline publication lost its exact frozen integration request')
        from card_agent_optimistic_retarget import require_history
        require_history(db, request['manifest'])


def record(owner, config, identity, batch, path, kind):
    encoded = publisher.read_json(path)
    descriptor = reports.describe(path)
    payload = {'digest': descriptor['sha256'], 'binding_digest': publisher.digest(encoded['binding'])}
    previous = owner.execute('SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? '
                             'AND event_type=?', (ENTITY, identity, kind)).fetchall()
    if previous and (len(previous) != 1 or json.loads(previous[0][0]) != payload):
        raise ValueError('baseline repair already has different publication evidence')
    if store.register_artifact(owner, path, 'application/json') != payload['digest']:
        raise ValueError('baseline publication artifact changed during retention')
    publication.artifact(owner, payload['digest'])
    if not previous:
        store.record_event(owner, ENTITY, identity, kind, payload)
    # These are not the card batch's publication events. They must not mint
    # acceptance, release its reservations, or prevent the later card retarget.
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        event = 'target-baseline-' + kind
        saved = {'batch': batch, 'repair': identity, **payload, 'artifact': descriptor}
        prior = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.repair')=?",
                           (event, identity)).fetchall()
        if prior and (len(prior) != 1 or json.loads(prior[0][0]) != saved):
            raise ValueError('baseline repair publication history changed')
        if not prior:
            staging.record(db, event, saved)


def accept(config, value):
    """Checked publication on the coordinator; no model or build runs here."""
    config = integrator.configuration(config)
    decoded = decode(value)
    request = value['request']
    identity = staging.digest({'request': request, 'files': {
        name: hashlib.sha256(data).hexdigest() for name, data in decoded.items()}})
    directory = Path(config['state_dir']) / 'target-baseline-publications' / identity
    directory.mkdir(parents=True, exist_ok=True)
    for name, data in decoded.items():
        path = directory / name
        if path.exists() or path.is_symlink():
            if path.is_symlink() or not path.is_file() or path.read_bytes() != data:
                raise ValueError('retained baseline publication input changed')
        else:
            publisher.retain(path, data)
    proposal, review = [publisher.read_json(directory / name) for name in ('prepared.json', 'review.json')]
    if proposal['target'] != request['target']:
        raise ValueError('baseline repair must start from this integration request target')
    repo, legacy, ledger = map(Path, (config['repo'], config['legacy_database'], config['ledger']))
    if not legacy.is_file() or legacy.resolve() == Path(config['database']).resolve():
        raise ValueError('baseline publication needs distinct existing staging and legacy coordinators')

    def binding(*, live):
        history_request(config, request)
        if live:
            with closing(staging.connect(config['database'])) as db:
                preflight.require_request(config, db, request)
                if staging.config(db)['paused']:
                    raise ValueError('owner pause blocks target baseline publication')
        integrator.tested_tooling(config)
        proof = baseline.reviewed(repo, proposal, directory / 'gate.json', review)
        url = publisher.remote_url(repo, config['remote'], publisher.BRANCH)
        return {'database': config['database'], 'legacy_database': config['legacy_database'],
                'remote': config['remote'], 'remote_url_sha256': hashlib.sha256(url.encode()).hexdigest(),
                'branch': publisher.BRANCH, 'expected_main': request['target'],
                'proof': {'contract': CONTRACT, 'batch_id': request['batch'], 'repair': identity,
                          'delivery_commit': proposal['commit'], 'delivery_tree': proposal['tree'],
                          'publication_base': proposal['target'], 'reviewed_baseline': proof}}, url

    with integrator.operation_lock(config, wait_seconds=120):
        bound, _ = binding(live=False)
        if receipt := publisher.retained_receipt(ledger, bound):
            # The transport already completed. Verify/restore both journals,
            # even if the card batch has since continued on another main tip.
            with closing(store.connect(legacy)) as owner, owner:
                owner.execute('BEGIN IMMEDIATE')
                for path, kind in zip(publisher.paths(ledger, bound),
                                      ('publication-intended', 'publication-completed'), strict=True):
                    record(owner, config, identity, request['batch'], path, kind)
            return receipt
        with closing(store.connect(legacy)) as owner, owner:
            owner.execute('BEGIN IMMEDIATE')
            return publisher._publish(repo, ledger, request['target'], lambda: binding(live=True),
                lambda remote_digest=None: publication.require_authority(owner, config['database'],
                    request['batch'], legacy, ledger, remote_digest),
                lambda path, kind: record(owner, config, identity, request['batch'], path, kind))


def send(config, request, repo, proposal_path, gate_path, review_path):
    """Local trusted transport pushes only the reviewed child, then asks its coordinator."""
    config = worker.configuration(config)
    proposal = publisher.read_json(proposal_path)
    receipt = publisher.read_json(review_path)
    if proposal['target'] != request['target']:
        raise ValueError('baseline publication belongs to another target')
    baseline.reviewed(repo, proposal, gate_path, receipt)
    artifacts = {}
    for name, path in zip(FILES, (proposal_path, gate_path, review_path), strict=True):
        publisher.read_json(path)
        artifacts[name] = base64.b64encode(path.read_bytes()).decode()
    value = {'contract': CONTRACT, 'request': {key: request[key] for key in REQUEST_FIELDS}, 'artifacts': artifacts}
    decode(value)
    # Git effects on main remain exclusively in the checked publisher above.
    worker.git(repo, 'push', '--quiet', worker.remote_url(config),
               f"{proposal['commit']}:refs/vizier/target-baseline/{proposal['commit']}")
    return worker.remote(config, 'baseline-publish', stdin=json.dumps(value))
