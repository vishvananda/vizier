"""Report whole-batch and first-validation clocks without resetting on repair.

Read-only telemetry. Missing historical preflight journals are reported as
missing; coordinator validation time is never substituted for the full clock.
"""

import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import time

import validation_timing


def summarize(history, spans, lineage, *, now):
    events = [event for event in history if event['payload'].get('batch', event['payload'].get('id')) in lineage]
    attempts = sorted((span for span in spans if span['name'] == 'full-preflight'
                       and span['binding'].get('batch') in lineage), key=lambda span: span['started_at'])
    frozen = [event['at'] for event in events if event['kind'] == 'batch-frozen']
    settled = [event['at'] for event in events if event['kind'] == 'batch-settled']
    finish = max(settled) if settled else now
    start = attempts[0]['started_at'] if attempts else None
    if (start is not None and start > finish) or (frozen and min(frozen) > finish):
        raise ValueError('timeline clocks are inconsistent; check host clock synchronization')
    return {'contract': 'card-validation-latency-v1', 'lineage': list(lineage),
            'status': 'settled' if settled else 'in-progress', 'observed_at': now,
            'first_validation_at': start, 'settled_at': max(settled) if settled else None,
            'validation_to_settlement_seconds': finish - start if start is not None else None,
            'batch_delivery_seconds': finish - min(frozen) if frozen else None,
            'clock_coverage': 'observed-journals-only',
            'known_missing_preflight_evidence': not attempts or any(
                event['kind'] == 'combined-validation-started' and event['at'] < start for event in events),
            'attempts': attempts, 'events': sorted(events, key=lambda event: (event['at'], event['id'])),
            'note': 'Wall-clock intervals include waiting, failed attempts, repair, review and retargeting. '
                    'This interval starts at the first supplied journal. A complete retained attempt inventory '
                    'is required to establish the actual first-validation clock; missing journals cannot prove an SLO.'}


def read(database, batch, journals, *, now=None):
    import card_agent_optimistic_retarget as retarget
    path = Path(database).resolve()
    with closing(sqlite3.connect(path.as_uri() + '?mode=ro', uri=True)) as db:
        db.row_factory = sqlite3.Row
        db.execute('PRAGMA query_only=ON')
        db.execute('BEGIN')
        row = db.execute('SELECT manifest FROM batches WHERE id=?', (batch,)).fetchone()
        if row is None:
            raise ValueError('unknown batch')
        lineage = retarget.require_history(db, json.loads(row['manifest']))
        history = [{'id': row['id'], 'at': row['at'], 'kind': row['kind'], 'payload': json.loads(row['payload'])}
                   for row in db.execute('SELECT id,at,kind,payload FROM history ORDER BY id')]
    spans = []
    seen = set()
    for journal in journals:
        for span in validation_timing.read(journal):
            if span['id'] in seen:
                raise ValueError('timing span supplied more than once')
            seen.add(span['id'])
            spans.append(span)
    return summarize(history, spans, lineage, now=time.time() if now is None else now)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--database', type=Path, required=True)
    parser.add_argument('--batch', required=True)
    parser.add_argument('--journal', type=Path, action='append', default=[])
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    value = read(args.database, args.batch, args.journal)
    encoded = json.dumps(value, indent=2) + '\n'
    if args.output:
        args.output.write_text(encoded)
    else:
        print(encoded, end='')


if __name__ == '__main__':
    main()
