"""The dashboard snapshot as served: fields the page reads, encoded once per build.

The page (card-dashboard/dashboard.js and status.mjs) and the workshop publisher
read only part of what the snapshot readers produce. Carrying the rest made the
snapshot over 4 MB, long enough on a slow link for the page's request to give up.
Each field removed here is one neither reads; a field not named stays.
"""

from __future__ import annotations

from dataclasses import dataclass
import gzip
import json
import os
from pathlib import Path
import tempfile
import zlib

from card_agent_dashboard_publish import RETIRED

# Top-level records of the retired route, which the publisher leaves out for the same reason.
UNREAD_DATA = frozenset(RETIRED)
# The page reads a job's id, kind, status, created_at, closed_at, closure_seconds, failure_reason,
# waiting_on, cost and a packet's attempts; the publisher reads its route.
UNREAD_JOB = frozenset(('cards', 'cost_card_ids', 'cost_candidate_ids', 'cost_cards', 'cost_source_job_ids',
                        'phase_durations', 'phase_seconds', 'phase', 'validations', 'validation_lease_expires_at',
                        'validation_worker', 'age_seconds', 'updated_at', 'lane', 'set_code', 'sets', 'retry_count',
                        'wave_id', 'subject', 'lease_expires_at', 'expired_lease', 'profile', 'worker'))
# A packet's attempt lists each attempt's start and what ran it.
ATTEMPT_EXECUTION = ('profile', 'model', 'reasoning_effort', 'no_model', 'not_launched')
UNREAD_CARD = frozenset(('inventory_status',))
# A packet's executions become its job's attempts before this; the page reads those instead.
UNREAD_PACKET = frozenset(('executions', 'elapsed_seconds', 'profile', 'editor_profile', 'artifact_status',
                           'model_repair', 'templates', 'generated', 'started_at', 'last_stage'))

RESTART_NOTE = ('Showing the snapshot saved before the dashboard restarted; '
                'it refreshes once the first live read completes.')


def _attempt(attempt: dict) -> dict:
    execution = attempt.get('execution') or {}
    return {'started_at': attempt.get('started_at'),
            'execution': {key: execution[key] for key in ATTEMPT_EXECUTION if key in execution}}


def _job(job: dict, packets: set) -> dict:
    kept = {key: value for key, value in job.items() if key not in UNREAD_JOB}
    # The page lists attempts only in a packet's details, found by the packet's id.
    if job.get('id') in packets and isinstance(job.get('attempts'), list):
        kept['attempts'] = [_attempt(a) if isinstance(a, dict) else a for a in job['attempts']]
    else:
        kept.pop('attempts', None)
    return kept


def served(envelope: dict) -> dict:
    """A copy of the envelope without what the page and the publisher never read."""
    staging = envelope.get('staging')
    staged = staging.get('data') if isinstance(staging, dict) else None
    packets = staged.get('packets') if isinstance(staged, dict) else None
    ids = {p.get('id') for p in packets if isinstance(p, dict)} if isinstance(packets, list) else set()
    result = dict(envelope)
    if isinstance(packets, list):
        result['staging'] = {**staging, 'data': {**staged, 'packets': [
            {key: value for key, value in p.items() if key not in UNREAD_PACKET} if isinstance(p, dict) else p
            for p in packets]}}
    data = envelope.get('data')
    if isinstance(data, dict):
        data = {key: value for key, value in data.items() if key not in UNREAD_DATA}
        if isinstance(data.get('jobs'), list):
            data['jobs'] = [_job(job, ids) if isinstance(job, dict) else job for job in data['jobs']]
        if isinstance(data.get('cards'), list):
            data['cards'] = [{key: value for key, value in card.items() if key not in UNREAD_CARD}
                             if isinstance(card, dict) else card for card in data['cards']]
        result['data'] = data
    return result


@dataclass(frozen=True)
class Payload:
    """One snapshot's JSON, plain and gzip, so no request compresses it again."""
    identity: bytes
    gzip: bytes

    @classmethod
    def of(cls, envelope: dict) -> 'Payload':
        identity = json.dumps(envelope, separators=(',', ':')).encode()
        return cls(identity, gzip.compress(identity, compresslevel=6, mtime=0))


def accepts_gzip(header: str | None) -> bool:
    """Whether an Accept-Encoding header admits gzip (an explicit q=0 refuses it)."""
    for item in (header or '').split(','):
        name, *params = [part.strip() for part in item.split(';')]
        if name.lower() != 'gzip':
            continue
        for param in params:
            key, _, value = param.partition('=')
            if key.strip().lower() == 'q':
                try:
                    return float(value) > 0
                except ValueError:
                    return False
        return True
    return False


def save(path: Path, payload: Payload) -> None:
    """Replace the saved snapshot atomically: a reader sees the old file or the new one, never part."""
    handle, temporary = tempfile.mkstemp(prefix=f'.{path.name}.', dir=path.parent)
    try:
        with os.fdopen(handle, 'wb') as file:
            file.write(payload.gzip)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise


def load(path: Path, revision: str) -> Payload | None:
    """The saved snapshot, marked as from before the restart; None when there is none to use."""
    try:
        envelope = json.loads(gzip.decompress(path.read_bytes()))
    except FileNotFoundError:
        return None
    except (OSError, EOFError, ValueError, zlib.error) as error:
        print(f'snapshot cache {path} unreadable: {type(error).__name__}: {error}', flush=True)
        return None
    if not isinstance(envelope, dict) or envelope.get('data') is None:
        return None
    # The page shows an envelope's error as a notice; the first live build replaces it. The saved
    # revision names the files before the restart, which would offer a reload for nothing.
    return Payload.of({**envelope, 'error': RESTART_NOTE, 'ui_revision': revision})
