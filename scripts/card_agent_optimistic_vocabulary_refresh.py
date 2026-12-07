"""Baseline refresh from host-admitted, recomputed complete vocabulary proof."""
import copy
import json
from pathlib import Path

import card_agent_characterization as legacy
import card_agent_optimistic as staging
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_vocabulary_admission as admission
import card_agent_reports as reports

CONTRACT='card-optimistic-vocabulary-refresh-v1'


def expected(authority):
    evidence=authority['plan']['evidence']; source=evidence['source']
    repo=Path(source['source'])
    original=legacy.blob(repo,source['base_commit'],legacy.BASELINE)
    if legacy.blob(repo,source['source_commit'],legacy.BASELINE)!=original:
        raise ValueError('vocabulary source must retain original characterization bytes')
    baseline=legacy.baseline_value(original)
    handoff.retained(evidence['trace_index'])
    index=json.loads(Path(evidence['trace_index']['path']).read_bytes())
    if index.get('contract')!='card-vocabulary-offline-trace-v1' or len(index.get('cases',[]))!=24:
        raise ValueError('complete source trace index required')
    refreshed=copy.deepcopy(baseline)
    for old,new,result in zip(baseline['cases'],index['cases'],refreshed['cases'],strict=True):
        if any(old[k]!=new.get(k) for k in (*legacy.IDENTITY,'command_trace_hash')):
            raise ValueError('vocabulary refresh changed case identity or commands')
        result['event_chain_hash']=new['event_chain_hash']
    encoded=(json.dumps(refreshed,indent=2)+'\n').encode()
    legacy.baseline_value(encoded)
    return encoded, {'contract':CONTRACT,'authority_digest':staging.digest(authority),
        'base_commit':source['base_commit'],'source_commit':source['source_commit'],
        'before_sha256':legacy.digest(original),'after_sha256':legacy.digest(encoded),'case_count':24}


def normalize(database,batch,receipt,root,directory,authority):
    """Reuse the exact prepared source; all normal card/gate checks still run."""
    if admission.resolve(database,batch)!=authority:
        raise ValueError('vocabulary authority changed before refresh')
    encoded,record=expected(authority)
    apply_refresh(receipt,root,directory,authority,encoded,record)
    verify(database,batch,receipt,root)


def apply_refresh(receipt,root,directory,authority,encoded,record):
    """Apply bytes recomputed by the authority host; this does not grant admission."""
    source=authority['plan']['evidence']['source']
    if (receipt['commit']!=source['proposal_commit'] or receipt['manifest']['target']!=source['base_commit']
            or staging.git(root,'rev-parse','HEAD')!=source['source_commit']
            or staging.git(root,'status','--porcelain')):
        raise ValueError('vocabulary normalization requires the exact prepared proposal')
    # The preparation ran the artifact stages alone: two, or three on the fallback path (its bench board refresh).
    import card_agent_optimistic_execution as execution
    try:
        execution.require_normalization(source['normalization'],receipt['manifest'],root,receipt['commit'],final=False)
    except ValueError as error:
        raise ValueError(f'vocabulary normalization requires the exact prepared proposal: {error}') from error
    path=Path(root)/legacy.BASELINE
    if path.is_symlink() or legacy.digest(path.read_bytes())!=record['before_sha256']:
        raise ValueError('vocabulary baseline changed before refresh')
    path.write_bytes(encoded)
    from card_agent_optimistic_execution import module
    module('card-agent-epoch-build').commit_changes(root,'Refresh proven additive card vocabulary')
    artifact=Path(directory)/'vocabulary-refresh.json'
    with artifact.open('x') as stream: json.dump(record,stream,indent=2)
    saved=reports.describe(artifact)
    receipt['proposal_commit']=receipt['commit']
    receipt['commit']=staging.git(root,'rev-parse','HEAD')
    receipt['tree']=staging.git(root,'rev-parse','HEAD^{tree}')
    receipt['normalization']=[*source['normalization'],{'command':['host-vocabulary-refresh',CONTRACT],
        'log':saved,'commit':receipt['commit']}]
    receipt['vocabulary']={'authority':authority,'artifact':saved}


def verify(database,batch,receipt,repo):
    saved=receipt['vocabulary']
    authority=admission.resolve(database,batch)
    if authority is None or saved.get('authority')!=authority:
        raise ValueError('vocabulary refresh lacks its host-resolved authority')
    encoded,record=expected(authority)
    verify_refresh(receipt,repo,authority,encoded,record)


def verify_refresh(receipt,repo,authority,encoded,record):
    """Check the exact materialized tree against the resolved refresh evidence."""
    saved=receipt['vocabulary']
    if saved.get('authority')!=authority:
        raise ValueError('vocabulary refresh differs from resolved authority')
    handoff.retained(saved['artifact'])
    if json.loads(Path(saved['artifact']['path']).read_bytes())!=record:
        raise ValueError('vocabulary refresh artifact differs from recomputed proof')
    source=authority['plan']['evidence']['source']
    changed=staging.git(repo,'diff','--name-only',source['source_commit'],receipt['commit']).splitlines()
    if (changed!=[legacy.BASELINE] or legacy.blob(repo,receipt['commit'],legacy.BASELINE)!=encoded
            or staging.git(repo,'merge-base',source['source_commit'],receipt['commit'])!=source['source_commit']
            or receipt['proposal_commit']!=source['proposal_commit']
            or receipt['manifest']['target']!=source['base_commit']
            or receipt['normalization']!=[*source['normalization'],{'command':['host-vocabulary-refresh',CONTRACT],
                'log':saved['artifact'],'commit':receipt['commit']}]):
        raise ValueError('final vocabulary tree or normalization differs from exact admitted proof')
