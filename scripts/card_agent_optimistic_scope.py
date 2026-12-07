"""Add bounded compliance witnesses without rewriting frozen candidate grants."""
from contextlib import closing
import copy
import json
from pathlib import PurePosixPath, Path
import re

import card_agent_contract as contract
import card_agent_optimistic as staging

KEY = 'scope_amendment'
# The union grant an amended batch may hold: each packet's exact grant, at most the largest any job holds
# (card_agent_contract.OPEN_GRANT_MAX_FILES), for a full batch. It was 32 paths while a batch held one to four
# packets, and refused any amendment of a whole-backlog batch.
MAX_UNION_PATHS = staging.MAX_BATCH_PACKETS * contract.OPEN_GRANT_MAX_FILES


def paths(manifest):
    grant = {p for item in manifest['packets'] for p in item['job']['path_grant']['exact']}
    amendment = manifest.get(KEY)
    if amendment:
        grant.update(amendment['paths'])
    return grant


def check_additions(manifest, cases):
    if not isinstance(cases, list) or not 1 <= len(cases) <= 2:
        raise ValueError('scope amendment permits one or two added compliance witnesses')
    additions = []
    cards = {c['oracle_id']: (p['job'], c) for p in manifest['packets'] for c in p['job']['cards']}
    ids = set()
    for item in cases:
        if not isinstance(item, dict) or set(item) != {'oracle_id', 'case_id', 'path', 'obligation'}:
            raise ValueError('invalid additive witness')
        if item['oracle_id'] not in cards or not isinstance(item['obligation'], str) or not 1 <= len(item['obligation'].strip()) <= 2000:
            raise ValueError('witness must preserve an owned card obligation')
        job, card = cards[item['oracle_id']]
        prefix = str(PurePosixPath(card['case_path']).with_suffix('')) + '-'
        if (not isinstance(item['path'], str) or not item['path'].startswith(prefix)
                or not re.fullmatch(r'[a-z0-9-]+\.mtg', item['path'][len(prefix):])
                or item['case_id'] != 'set.' + card['source']['set'] + '.' + PurePosixPath(item['path']).stem
                or item['case_id'] in ids):
            raise ValueError('added cases must be paired fixtures for their exact assigned card')
        ids.add(item['case_id'])
        additions.extend([item['path'], str(PurePosixPath(item['path']).with_suffix('.check'))])
    if (len(set(additions)) != len(additions) or set(additions) & paths(manifest)
            or len(paths(manifest) | set(additions)) > MAX_UNION_PATHS):
        raise ValueError('scope addition overlaps or exceeds the bounded union grant')
    return sorted(additions)


def require_history(db, manifest):
    amendment = manifest.get(KEY)
    if not amendment:
        return
    old = db.execute('SELECT * FROM batches WHERE id=?', (amendment['prior_batch'],)).fetchone()
    if not old or old['status'] != 'scope-superseded':
        raise ValueError('amended scope lost its retained predecessor')
    original = json.loads(old['manifest'])
    receipt = json.loads(old['receipt'])
    if (KEY in original or {k:v for k,v in manifest.items() if k != KEY} != original
            or staging.digest(original) != amendment['prior_manifest_digest']
            or staging.digest(receipt) != amendment['prior_receipt_digest']
            or receipt.get('proposal_commit', receipt['commit']) != amendment['prior_commit']
            or check_additions(original, amendment['cases']) != amendment['paths']):
        raise ValueError('amended scope changed original lineage or obligations')
    found = db.execute("SELECT payload FROM history WHERE kind='consolidation-scope-amended'").fetchall()
    if not any(json.loads(r[0]) == {'batch':staging.digest(manifest)[:24], 'amendment':amendment} for r in found):
        raise ValueError('scope amendment lacks its exact operator receipt')


def report_scope(manifest, report, root, proposal):
    amendment = manifest.get(KEY)
    if not amendment:
        return
    if report.get('scope_obligations') != amendment['cases']:
        raise ValueError('consolidation must seal all additive scope obligations')
    staging.git(root, 'merge-base', '--is-ancestor', amendment['prior_commit'], proposal)
    changed = set(staging.git(root, 'diff', '--name-only', manifest['target'], proposal).splitlines())
    if not set(amendment['paths']) <= changed:
        raise ValueError('consolidation must implement every added fixture pair')


def amend(database, batch, request, worktree):
    if not isinstance(request, dict) or set(request) != {'approved_by','reason','cases','expected_receipt_digest'}:
        raise ValueError('scope amendment requires an exact reviewed request')
    for key in ('approved_by','reason'):
        if not isinstance(request[key], str) or not 1 <= len(request[key].strip()) <= 2000:
            raise ValueError('scope amendment requires a named approver and bounded reason')
    worktree = Path(worktree).resolve()
    if worktree.exists():
        raise ValueError('scope successor requires a new consolidation worktree')
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        cfg = staging.config(db)
        if cfg['paused']:
            raise ValueError('owner pause blocks scope amendments')
        old = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if not old or old['status'] not in {'review-required','validation-failed','awaiting-review','review-rejected','review-failed'}:
            raise ValueError('scope amendment requires an idle sealed proposal')
        manifest = json.loads(old['manifest'])
        from card_agent_optimistic_retarget import require_history as require_lineage
        require_lineage(db,manifest)
        receipt = json.loads(old['receipt'])
        if KEY in manifest or staging.digest(receipt) != request['expected_receipt_digest']:
            raise ValueError('scope amendment already consumed or proposal changed')
        for packet in manifest['packets']:
            row = db.execute('SELECT * FROM packets WHERE id=?',(packet['job']['job_id'],)).fetchone()
            if not row or row['status'] != 'consolidating' or json.loads(row['job']) != packet['job'] or json.loads(row['candidate']) != packet['candidate']:
                raise ValueError('scope amendment lost frozen candidate lineage')
            for card in packet['job']['cards']:
                reservation = db.execute('SELECT packet FROM reservations WHERE key=?',('oracle:'+card['oracle_id'],)).fetchone()
                if not reservation or reservation[0] != packet['job']['job_id']:
                    raise ValueError('scope amendment lost card reservation')
        from card_agent_optimistic_cutover import check_start
        for packet in manifest['packets']:
            check_start(database, packet['job']['job_id'])
        additions = check_additions(manifest,request['cases'])
        if staging.git(cfg['repo'],'ls-tree','--name-only',manifest['target'],'--',*additions):
            raise ValueError('additive witness paths must not overwrite existing baseline files')
        amendment = {'prior_batch':batch, 'prior_manifest_digest':staging.digest(manifest),
            'prior_receipt_digest':staging.digest(receipt), 'prior_commit':receipt.get('proposal_commit',receipt['commit']),
            'approved_by':request['approved_by'], 'reason':request['reason'], 'cases':request['cases'],
            'paths':additions}
        successor = {**copy.deepcopy(manifest), KEY:amendment}
        identity = staging.digest(successor)[:24]
        db.execute("INSERT INTO batches VALUES(?,?,'frozen',?,NULL)",(identity,json.dumps(successor),str(worktree)))
        db.execute("UPDATE batches SET status='scope-superseded' WHERE id=?",(batch,))
        staging.record(db,'consolidation-scope-amended',{'batch':identity,'amendment':amendment})
        staging.record(db,'batch-frozen',{'id':identity,'manifest_digest':staging.digest(successor)})
        return {'batch':identity,'prior_batch':batch,'status':'frozen','paths':amendment['paths']}
