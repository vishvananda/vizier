"""Exact optimistic acceptance through the existing single trusted publisher.

No epoch or lane acceptance is manufactured. The legacy writer boundary prevents
new lane publisher acquisition during the short transport operation; retained
lane leases and reconciliation turns always take precedence. All Git effects use
card_agent_publish's shared ledger, locks, durable intent and normal push.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3

import card_agent_baseline as baseline
import card_agent_lane_publication_turn as turns
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_handoff as handoff
import card_agent_publish as publisher
import card_agent_reports as reports
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact


CONTRACT = 'card-optimistic-publication-v1'
ENTITY = 'optimistic-batch'


class PublicationHeld(ValueError):
    """The single publisher is another owner's turn; retry the publication, never block the batch on it."""


def fence_of(db, job_id):
    """The newest `legacy-canary-fence` row naming `job_id` among its jobs, or None.

    Publication read only the newest 1000 fence rows, which a whole-backlog batch's oldest packet can fall
    behind: every cohort, release and supersession records one.
    """
    row = db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence' AND EXISTS ("
                     "SELECT 1 FROM json_each(history.payload, '$.jobs') WHERE json_each.key=?) "
                     'ORDER BY id DESC LIMIT 1', (job_id,)).fetchone()
    return handoff.decoded(row[0]) if row else None


def cohort(database, batch):
    """The batch's packets and, by job id, each one's newest canary fence (`fence_of`)."""
    with closing(sqlite3.connect(Path(database).resolve().as_uri() + '?mode=ro', uri=True)) as db:
        db.row_factory = sqlite3.Row
        row = db.execute('SELECT manifest FROM batches WHERE id=?', (batch,)).fetchone()
        if not row:
            raise ValueError('unknown optimistic publication batch')
        manifest = handoff.decoded(row['manifest'])
        fences = {packet['job']['job_id']: fence_of(db, packet['job']['job_id']) for packet in manifest['packets']}
    return manifest['packets'], fences


def require_authority(db, database, batch, legacy, ledger, remote_digest=None):
    if not db.in_transaction:
        raise ValueError('optimistic publication requires the legacy writer boundary')
    if db.execute("SELECT 1 FROM lane_publications WHERE status='leased'").fetchone():
        raise PublicationHeld('single publisher belongs to a retained legacy lane lease')
    turns.require_owner(db)
    if turns.next_lane(db) is not None:
        raise PublicationHeld('an earlier ready legacy lane has the next publication turn')
    packets, fences = cohort(database, batch)
    for packet in packets:
        job = packet['job']
        fence = fences[job['job_id']]
        if (not fence or Path(fence['database']).resolve() != Path(legacy).resolve()
                or fence['jobs'][job['job_id']] != staging.digest(job)):
            raise ValueError('publication lacks the exact legacy cohort fence')
        cutover.require(db, fence)
    if remote_digest is not None:
        # Existing trusted receipts pin the shared ledger across separate Git
        # clones. Never silently select a new empty ledger to bypass an intent.
        for row in db.execute("SELECT payload_json FROM events WHERE event_type='publication-intended' ORDER BY id DESC"):
            saved = json.loads(row[0])
            path = artifact(db, saved['digest'])
            intent = publisher.read_json(path)
            if intent.get('binding', {}).get('remote_url_sha256') == remote_digest:
                if path.parent.resolve() != Path(ledger).resolve():
                    raise ValueError('publication must use the existing shared legacy publisher ledger')
                break


def binding(database, batch, legacy, repo, expected_main, remote, branch):
    url = publisher.remote_url(repo, remote, branch)
    publisher.exact_commit(repo, expected_main)
    accepted = handoff.proof(database, batch, repo, expected_main)
    if accepted['commit'] == expected_main:
        raise ValueError('publication requires a new accepted delivery')
    baseline.ancestor(repo, expected_main, accepted['commit'])
    proof = {'contract': CONTRACT, 'batch_id': batch, 'delivery_commit': accepted['commit'],
             'delivery_tree': accepted['tree'], 'publication_base': expected_main,
             'handoff': accepted}
    return {'database': str(Path(database).resolve()), 'legacy_database': str(Path(legacy).resolve()),
            'remote': remote, 'remote_url_sha256': hashlib.sha256(url.encode()).hexdigest(),
            'branch': branch, 'expected_main': expected_main, 'proof': proof}, url


def retain_event(db, database, batch, path, kind):
    encoded = publisher.read_json(path)
    descriptor = reports.describe(path)
    payload = {'digest': descriptor['sha256'], 'binding_digest': publisher.digest(encoded['binding'])}
    previous = db.execute('SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? '
                          'AND event_type=? ORDER BY id DESC LIMIT 1', (ENTITY, batch, kind)).fetchone()
    if previous and json.loads(previous[0]) != payload:
        raise ValueError('optimistic batch already has different publication evidence')
    if store.register_artifact(db, path, 'application/json') != payload['digest']:
        raise ValueError('publication receipt changed while retaining')
    artifact(db, payload['digest'])
    if not previous:
        store.record_event(db, ENTITY, batch, kind, payload)
    with closing(staging.connect(database)) as target, target:
        target.execute('BEGIN IMMEDIATE')
        old = target.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
                             'ORDER BY id DESC LIMIT 1', (kind, batch)).fetchone()
        value = {'batch': batch, **payload, 'artifact': descriptor}
        if old and json.loads(old[0]) != value:
            raise ValueError('staging publication receipt changed')
        if not old:
            staging.record(target, kind, value)


def publish(database, batch, legacy, repo, ledger_dir, *, expected_main,
            remote='origin', branch=publisher.BRANCH):
    """Publish only an exact validated handoff, retaining recoverable receipts."""
    database, legacy, repo, ledger = map(Path, (database, legacy, repo, ledger_dir))
    if not legacy.is_file() or database.resolve() == legacy.resolve():
        raise ValueError('publication requires distinct existing staging and legacy coordinators')
    with closing(store.connect(legacy)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        return publisher._publish(repo, ledger, expected_main,
            lambda: binding(database, batch, legacy, repo, expected_main, remote, branch),
            lambda remote_digest=None: require_authority(db, database, batch, legacy, ledger, remote_digest),
            lambda path, kind: retain_event(db, database, batch, path, kind))


def verify_receipt(database, batch, legacy, repo, ledger_dir, *, expected_main,
                   remote='origin', branch=publisher.BRANCH):
    """Read historical exact delivery evidence without requiring today's tip."""
    value, _ = binding(database, batch, legacy, repo, expected_main, remote, branch)
    return verify_bound_receipt(value, ledger_dir)


def verify_bound_receipt(value, ledger_dir):
    """Check durable transport evidence for an already verified exact binding."""
    batch, legacy = value['proof']['batch_id'], value['legacy_database']
    receipt = publisher.retained_receipt(Path(ledger_dir), value)
    if receipt is None:
        return None
    _, path = publisher.paths(Path(ledger_dir), value)
    expected = {'digest': store.sha256(path), 'binding_digest': publisher.digest(value)}
    with closing(sqlite3.connect(Path(legacy).resolve().as_uri() + '?mode=ro', uri=True)) as db:
        db.row_factory = sqlite3.Row
        row = db.execute('SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? '
                         "AND event_type='publication-completed' ORDER BY id DESC LIMIT 1", (ENTITY, batch)).fetchone()
        if not row:
            return None
        if json.loads(row[0]) != expected:
            raise ValueError('publication receipt differs from the durable legacy event')
        artifact(db, expected['digest'])
    return receipt


def settle(database, batch, legacy, repo, ledger_dir, *, expected_main,
           remote='origin', branch=publisher.BRANCH):
    """Release delivered staging capacity and advance only future admissions.

    Never changes legacy inventory, assignments, attempts, manifests or receipts.
    Repeating a settled operation verifies historical proof without rewinding base.
    """
    database, legacy, repo, ledger = map(Path, (database, legacy, repo, ledger_dir))
    if not legacy.is_file() or not database.is_file() or database.resolve() == legacy.resolve():
        raise ValueError('settlement requires distinct existing staging and legacy coordinators')
    with publisher.locked(ledger, repo), closing(store.connect(legacy)) as owner, owner:
        owner.execute('BEGIN IMMEDIATE')
        with closing(staging.connect(database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            receipt = verify_receipt(database, batch, legacy, repo, ledger,
                                     expected_main=expected_main, remote=remote, branch=branch)
            if receipt is None:
                raise ValueError('settlement requires a durable verified publication receipt')
            prior = db.execute("SELECT payload FROM history WHERE kind='batch-settled' "
                               "AND json_extract(payload,'$.batch')=?", (batch,)).fetchall()
            if prior:
                if len(prior) != 1:
                    raise ValueError('duplicate settlement history')
                from card_agent_optimistic_reassessment_transport import ADMISSION
                settled = json.loads(prior[0][0])
                ADMISSION.release_settled(owner, db, settled)
                from card_agent_optimistic_vocabulary_admission import release_settled as release_vocabulary
                release_vocabulary(owner, db, settled)
                return settled
            value = receipt['binding']
            target = value['proof']['delivery_commit']
            observed = publisher.remote_head(repo, remote, branch)
            if observed != target:
                # Main may move on after the push and before this settles; the delivery must still be on it.
                staging.git(repo, 'fetch', '--quiet', remote, branch)
                try:
                    baseline.ancestor(repo, target, observed)
                except Exception as error:
                    raise ValueError('settlement requires the delivered commit on the observed main') from error
            cfg = staging.config(db)
            baseline.ancestor(repo, cfg['base'], target)
            row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
            manifest = json.loads(row['manifest'])
            packets = [p['job']['job_id'] for p in manifest['packets']]
            _, path = publisher.paths(ledger, value)
            descriptor = reports.describe(path)
            completion = db.execute("SELECT payload FROM history WHERE kind='publication-completed' "
                                    "AND json_extract(payload,'$.batch')=? ORDER BY id DESC LIMIT 1",
                                    (batch,)).fetchone()
            if not completion or json.loads(completion[0]) != {
                    'batch': batch, 'digest': descriptor['sha256'],
                    'binding_digest': publisher.digest(value), 'artifact': descriptor}:
                raise ValueError('settlement requires retained staging publication completion')
            settled = {'batch': batch, 'binding': value, 'publication': descriptor,
                       'ledger': str(ledger.resolve()), 'packets': packets,
                       'previous_base': cfg['base'], 'next_base': target}
            # The tooling and tests the integrator repaired in this batch, for after-the-fact audit.
            if tooling := json.loads(row['receipt'] or '{}').get('review', {}).get('tooling_changes'):
                settled['tooling_changes'] = tooling
            for identity in packets:
                db.execute('DELETE FROM reservations WHERE packet=?', (identity,))
                db.execute("UPDATE packets SET status='released' WHERE id=?", (identity,))
            db.execute("UPDATE batches SET status='settled' WHERE id=?", (batch,))
            db.execute('UPDATE staging_config SET base=?', (target,))
            staging.record(db, 'batch-settled', settled)
            from card_agent_optimistic_reassessment_transport import ADMISSION
            ADMISSION.release_settled(owner, db, settled)
            from card_agent_optimistic_vocabulary_admission import release_settled as release_vocabulary
            release_vocabulary(owner, db, settled)
            return settled
