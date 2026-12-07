"""Publish the dashboard's snapshot to the site, for the workshop page on vizier.fyi.

The site cannot reach the pipeline's hosts, so this server pushes what it already
serves locally. The published copy leaves out the retired route's job, build and
workset records, which the page does not read and which are three quarters of it.
"""

import gzip
import json
import os
from pathlib import Path
import stat
import sys
import threading
import time
import urllib.error
import urllib.request

MAX_BYTES = 1_048_576  # Meta refuses anything larger
RETIRED = ('builds', 'build_stages', 'worksets', 'epochs', 'lanes', 'canary', 'worker_metrics',
           'quarantine', 'reassessments', 'control')


def trimmed(envelope: dict) -> dict:
    data = envelope.get('data')
    if not isinstance(data, dict):
        return envelope
    kept = {key: value for key, value in data.items() if key not in RETIRED}
    # The page looks a card's packet up by job id; only staging's packets are live work.
    kept['jobs'] = [job for job in data.get('jobs', []) if job.get('route') == 'staging']
    # Every delivered card is in the ledger, so the ledger is most of the snapshot. Whole seconds are all the
    # page shows, and it times an integrated card by its closure, never its age.
    kept['cards'] = [lean(card) for card in data.get('cards', [])]
    trimmed_envelope = {**envelope, 'data': kept}
    staging = envelope.get('staging')
    if isinstance(staging, dict) and isinstance(staging.get('data'), dict):
        # The old delivered packets only feed the card ledger, which `data.cards` already carries, and the page
        # finds a delivered packet's cards there by job id. Publishing them twice put the snapshot over MAX_BYTES
        # (1.16 MB, 2026-10-28).
        kept_staging = {key: value for key, value in staging['data'].items() if key != 'delivered_packets'}
        if isinstance(kept_staging.get('packets'), list):
            kept_staging['packets'] = [delivered(packet) for packet in kept_staging['packets']]
        trimmed_envelope['staging'] = {**staging, 'data': kept_staging}
    return trimmed_envelope


def delivered(packet):
    if not isinstance(packet, dict) or packet.get('stage') != 'delivered':
        return packet
    return {key: value for key, value in packet.items() if key != 'oracle_ids'}


def lean(card: dict) -> dict:
    kept = {key: round(value) if key in ('closure_seconds', 'age_seconds') and isinstance(value, float) else value
            for key, value in card.items()}
    if kept.get('phase') == 'Closed':
        kept.pop('age_seconds', None)
    return kept


def body(envelope: dict) -> bytes:
    value = gzip.compress(json.dumps(trimmed(envelope), separators=(',', ':')).encode(), compresslevel=9, mtime=0)
    if len(value) > MAX_BYTES:
        raise ValueError(f'published snapshot is {len(value)} bytes, over the {MAX_BYTES} byte limit')
    return value


def token(path: Path) -> str:
    """A bearer token from a private file: never an argument, never the environment."""
    info = os.stat(path)
    if not stat.S_ISREG(info.st_mode) or info.st_mode & 0o077 or info.st_uid != os.getuid():
        raise ValueError('publish token file must be a private regular file owned by this user')
    value = path.read_text(encoding='utf-8').strip()
    if len(value) < 24 or not value.isascii() or any(char.isspace() for char in value):
        raise ValueError('publish token is too short or malformed')
    return value


def publish(url: str, bearer: str, payload: bytes, *, opener=urllib.request.urlopen) -> dict:
    request = urllib.request.Request(url, data=payload, method='PUT', headers={
        'authorization': 'Bearer ' + bearer, 'content-type': 'application/json', 'content-encoding': 'gzip',
        # The site's edge refuses the default Python agent string.
        'user-agent': 'vizier-card-dashboard/1'})
    with opener(request, timeout=30) as response:
        return json.loads(response.read(65536))


def run(snapshot, url: str, token_file: Path, interval: int, *, stop: threading.Event | None = None,
        send=publish, log=lambda line: print(line, file=sys.stderr, flush=True)) -> None:
    """Publish forever. A failure is one log line and the next attempt, never a crash of the server."""
    stop = stop or threading.Event()
    failing = None
    while not stop.is_set():
        try:
            envelope = snapshot()
            # A snapshot the local page would show as unavailable is not worth replacing a good one with.
            if envelope.get('data') is not None:
                send(url, token(token_file), body(envelope))
                if failing is not None:
                    log('workshop publish recovered')
                failing = None
        except (OSError, ValueError, KeyError, TypeError, urllib.error.URLError) as error:
            reason = f'{type(error).__name__}: {str(error)[:200]}'
            if reason != failing:
                log('workshop publish failed: ' + reason)
            failing = reason
        stop.wait(interval)
