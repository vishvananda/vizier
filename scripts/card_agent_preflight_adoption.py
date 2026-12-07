"""Adopt completed executor validation without rebuilding on the coordinator."""

from contextlib import closing
import copy
import hashlib
import json
import os
from pathlib import Path
import tempfile
import uuid

import card_agent_integrator_attestation as attestation
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_preflight_bundle as bundle
import card_agent_preflight_producers as producers
import card_agent_reports as reports
from workflow_test_lane import binding as tooling_binding
from card_agent_paths import ROOT


RETAINED = 'preflight-evidence-retained'
ADOPTED = 'preflight-validation-adopted'
CONTRACT = 'card-preflight-adoption-v1'
def record_for(db, batch, proof):
    rows = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
                      "AND json_extract(payload,'$.attestation.preflight_sha256')=?",
                      (RETAINED, batch, proof['preflight_sha256'])).fetchall()
    records = [json.loads(row[0]) for row in rows]
    matches = [record for record in records if record['attestation'] == proof]
    if len(matches) != 1:
        raise ValueError('submission needs its unique retained signed preflight evidence')
    return matches[0]


def verify_import(record, producer, repo, *, adopted_tooling_digest=None):
    """Recheck stored bytes and current trusted tooling without executing them."""
    import card_agent_preflight_signing as signing
    if reports.describe(Path(record['archive']['path'])) != record['archive']:
        raise ValueError('retained preflight archive changed')
    envelope = record['envelope']
    manifest = envelope['manifest']
    signing.verify(bundle.encoded(manifest), envelope['signature'], producer['public_key'])
    if (manifest['producer'] != producer['producer'] or record['producer'] != producer['producer']
            or manifest['attestation'] != record['attestation']
            or set(record['paths']) != set(manifest['files'])
            or manifest['files'][manifest['result_path']]['sha256'] != record['attestation']['preflight_sha256']):
        raise ValueError('retained preflight changed its producer or attestation')
    for name, descriptor in manifest['files'].items():
        path = record['paths'][name]
        data = bundle.regular_bytes(path)
        if len(data) != descriptor['bytes'] or hashlib.sha256(data).hexdigest() != descriptor['sha256']:
            raise ValueError('retained imported preflight evidence changed')
    for name, digest in manifest['remote_files'].items():
        if hashlib.sha256(bundle.regular_bytes(name)).hexdigest() != digest:
            raise ValueError('retained authority-host preflight evidence changed')
    original = json.loads(bundle.regular_bytes(record['paths'][manifest['result_path']]))
    result = bundle.remap(original, record['paths'])
    request = producer['resource']['intent']['request']
    tools = tooling_binding(ROOT)
    if adopted_tooling_digest is not None:
        # Only require_history supplies this after authenticating the exact
        # already-adopted receipt. Current tooling must still be clean; this
        # checks historical validation, not a pass under newer tooling.
        tools = {**tools, 'input_digest': adopted_tooling_digest}
    proof = attestation.inspect_result(result, request, repo, result['report'],
        commit=record['attestation']['commit'], tools=tools,
        preflight_sha256=record['attestation']['preflight_sha256'],
        vocabulary_refresh=original['binding'].get('vocabulary_refresh'))
    if proof != record['attestation']:
        raise ValueError('imported preflight no longer binds its original signed result')
    bundle.require_groups(result['receipt'], bundle.remap(manifest['groups'], record['paths']))
    return result


def ingest(config, path):
    """Called on a complete coordinator-owned upload, before sealing a proposal."""
    config = integrator.configuration(config)
    envelope = bundle.envelope(path)
    token = envelope['manifest']['producer']
    with closing(staging.connect(config['database'])) as db:
        producer = producers.registered(db, token)
        previous = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
                              "AND json_extract(payload,'$.attestation.preflight_sha256')=?",
                              (RETAINED, producer['resource']['intent']['request']['batch'],
                               envelope['manifest']['attestation']['preflight_sha256'])).fetchall()
    request = producer['resource']['intent']['request']
    live = preflight.context(config, request)
    preflight.current_target(request, live)
    if previous:
        record = json.loads(previous[0][0])
        if (len(previous) != 1 or record['envelope'] != envelope
                or record['archive']['sha256'] != reports.describe(Path(path))['sha256']):
            raise ValueError('retained preflight transport identity changed')
        verify_import(record, producer, config['repo'])
        return reply(record)
    parent = Path(config['state_dir']).resolve() / 'preflight-evidence'
    imported = bundle.read(path, producer['public_key'], parent / ('import-' + uuid.uuid4().hex),
        remote_files=bundle.descriptors(live['vocabulary']['authority']) if live['vocabulary'] else {})
    proof = imported['envelope']['manifest']['attestation']
    record = {'contract': CONTRACT, 'batch': request['batch'], 'round': request['round'],
              'producer': token, 'attestation': proof,
              **{key: imported[key] for key in ('archive', 'envelope', 'paths', 'directory')}}
    result = verify_import(record, producer, config['repo'])
    if result['receipt']['manifest'] != request['manifest']:
        raise ValueError('preflight import changed the frozen obligations')
    attestation.require(proof, request, config['repo'], proof['commit'], result['report'],
                        tooling_digest=live['tooling_input_digest'],
                        vocabulary_refresh=live['vocabulary']['record'] if live['vocabulary'] else None)
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        preflight.require_request(config, db, request)
        rows = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
                          "AND json_extract(payload,'$.attestation.preflight_sha256')=?",
                          (RETAINED, request['batch'], proof['preflight_sha256'])).fetchall()
        if rows:
            if len(rows) != 1 or json.loads(rows[0][0])['envelope'] != record['envelope']:
                raise ValueError('retained preflight identity changed')
            record = json.loads(rows[0][0])
        else:
            staging.record(db, RETAINED, record)
    return reply(record)


def reply(record):
    return {'status': 'retained', 'batch': record['batch'], 'round': record['round'],
            'producer': record['producer'], 'preflight_sha256': record['attestation']['preflight_sha256']}


def upload(config, stream):
    """Stream bytes to retained storage; never tail, truncate or extract paths."""
    config = integrator.configuration(config)
    directory = Path(config['state_dir']).resolve() / 'preflight-evidence'
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(prefix='upload-', suffix='.tar', dir=directory, delete=False) as output:
        digest = hashlib.sha256()
        while data := stream.read(1024 * 1024):
            digest.update(data)
            output.write(data)
        output.flush()
        os.fsync(output.fileno())
        path = Path(output.name)
    retained = directory / (digest.hexdigest() + '.tar')
    try:
        os.link(path, retained)
    except FileExistsError:
        if reports.describe(retained)['sha256'] != digest.hexdigest():
            raise ValueError('retained upload changed; preserve the new upload for diagnosis')
    path.unlink()
    return ingest(config, retained)


def require_submission(config, request, report):
    with closing(staging.connect(config['database'])) as db:
        record = record_for(db, request['batch'], report['preflight'])
        producer = producers.registered(db, record['producer'])
    result = verify_import(record, producer, config['repo'])
    if result['report'] != attestation.without_attestation(report):
        raise ValueError('signed preflight differs from the submitted report')
    if producer['resource']['intent']['request'] != request:
        raise ValueError('signed preflight belongs to a different integration request')
    return record


def stopped(config, producer):
    resource = producer['resource']
    if resource['status'] == 'unmetered':
        return True  # Offline queues have no fleet; signed child census still applies.
    import card_agent_store as store
    import card_agent_fleet_resources as fleet
    with closing(store.connect(Path(config['legacy_database']))) as db:
        value = fleet.records(db).get(producer['producer'])
    if value is None or value['reservation'] != resource['reservation']:
        raise ValueError('preflight producer lost its original reservation')
    return value['release'] is not None


def adopt(config, batch):
    config = integrator.configuration(config)
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if not row or row['status'] != 'review-required':
            raise ValueError('seal the proposal before adopting its preflight')
        original = json.loads(row['receipt'])
        record = record_for(db, batch, original['review']['preflight'])
        producer = producers.registered(db, record['producer'])
    if not stopped(config, producer):
        return {'status': 'held', 'reason': 'waiting for the preflight producer turn to finish and release ownership'}
    result = verify_import(record, producer, config['repo'])
    checked = result['receipt']
    if (original['review'] != {**result['report'], 'preflight': record['attestation']}
            or original['manifest'] != checked['manifest']
            or original['commit'] != record['attestation']['commit']):
        raise ValueError('sealed proposal differs from its signed preflight')
    receipt = copy.deepcopy(original)
    receipt.update({key: checked[key] for key in ('commit', 'tree', 'normalization', 'validation')})
    receipt['proposal_commit'] = original['commit']
    for key in ('vocabulary', 'characterization'):
        if key in checked:
            receipt[key] = checked[key]
    receipt['preflight_adoption'] = {'contract': CONTRACT, 'producer': producer['producer'],
        'preflight_sha256': record['attestation']['preflight_sha256'], 'archive': record['archive'],
        'normalization_base': checked.get('proposal_commit', original['commit'])}
    receipt['status'] = 'validated-consolidation'
    receipt['publishable'] = False
    # This repeats only the retained evidence contract, never normalization or a gate.
    import card_agent_optimistic_handoff as handoff
    handoff.validation_proof(receipt, config['repo'])
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        current = db.execute('SELECT status,receipt FROM batches WHERE id=?', (batch,)).fetchone()
        if current['status'] != 'review-required' or json.loads(current['receipt']) != original:
            raise ValueError('proposal changed during preflight adoption')
        db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?", (json.dumps(receipt), batch))
        staging.record(db, ADOPTED, {'batch': batch, 'producer': producer['producer'],
            'preflight_sha256': record['attestation']['preflight_sha256'], 'receipt_digest': staging.digest(receipt)})
        staging.record(db, 'combined-validation-passed', {'batch': batch, 'receipt_digest': staging.digest(receipt),
                                                       'source': 'signed-preflight-adoption'})
    return receipt


def require_history(db, receipt, repo):
    """Publication rechecks signed input evidence, not just an adoption flag."""
    proof = receipt['preflight_adoption']
    record = record_for(db, receipt['batch_id'], receipt['review']['preflight'])
    producer = producers.registered(db, record['producer'])
    validated = {key: value for key, value in receipt.items() if key != 'independent_review'}
    legacy = copy.deepcopy(validated)
    legacy['status'] = 'requires-combined-validation'
    legacy['publishable'] = False
    accepted_digests = {staging.digest(validated), staging.digest(legacy)}
    records = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=?",
                         (ADOPTED, receipt['batch_id'])).fetchall()
    if not any(json.loads(row[0]) == {'batch': receipt['batch_id'], 'producer': producer['producer'],
               'preflight_sha256': proof['preflight_sha256'], 'receipt_digest': digest}
               for row in records for digest in accepted_digests):
        raise ValueError('publication changed its signed preflight or lacks its immutable adoption history')
    result = verify_import(record, producer, repo,
                           adopted_tooling_digest=record['attestation']['tooling_input_digest'])
    expected = {'contract': CONTRACT, 'producer': producer['producer'],
        'preflight_sha256': record['attestation']['preflight_sha256'], 'archive': record['archive'],
        'normalization_base': result['receipt'].get('proposal_commit', receipt['proposal_commit'])}
    if proof != expected:
        raise ValueError('publication changed its signed preflight adoption')
    for key in ('commit', 'tree', 'normalization', 'validation', 'vocabulary', 'characterization'):
        if receipt.get(key) != result['receipt'].get(key):
            raise ValueError('publication differs from its signed preflight: ' + key)
