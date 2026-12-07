#!/usr/bin/env python3
"""Trusted review wrapper for a configured executor host.

Only this wrapper creates stop evidence from its own process observations. Model
results never authorize release. `send` retries retained transport, not a model.
"""
import argparse
import importlib.util
import json
from pathlib import Path
import platform
import re
import shlex
import subprocess
import sys

import card_agent_optimistic as staging
import card_agent_optimistic_remote_review as remote
from card_agent_process import OperationalFailure, observe_groups, inspect_group
from card_agent_publish import read_json
import card_agent_review as review
from card_agent_paths import ROOT

def bound_result(prepared, result):
    # Validate attribution, not approval: a real repair/refusal must reach the
    # remote semantic gate as a rejection, never become a transport retry.
    if (not isinstance(result,dict) or result.get('policy') != review.POLICY
            or result.get('job_digest') != prepared['job_digest']
            or result.get('commit') != prepared['commit'] or result.get('tree') != prepared['tree']):
        raise ValueError('local review receipt differs from the prepared exact job/tree')
    review.parse_result(result.get('result'),prepared['job'])


def run_local(prepared, directory, *, runner=None):
    job = prepared['job']
    review.parse_job(job)
    if review.digest(job) != prepared['job_digest'] or not prepared.get('fleet_resource'):
        raise ValueError('local transport requires the exact prepared resource-bound job')
    directory = Path(directory).resolve()
    if directory.exists():
        raise ValueError('local review needs a new directory; use send to retry retained transport')
    if runner is None:
        spec = importlib.util.spec_from_file_location('optimistic_local_reviewer',ROOT/'scripts/card-agent-review.py')
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        runner = module.run
    result, error = None, None
    with observe_groups() as observations:
        try:
            result = runner(job,directory)
            bound_result(prepared,result)
        except Exception as caught:
            error = caught
    # Probe the actual locally owned model groups again, not an outer SSH or
    # review wrapper group. Unknown operational cleanup stays reserved.
    groups = [inspect_group(item['pgid']) for item in observations]
    uncertain = isinstance(error,(OperationalFailure,OSError))
    reservation = prepared['fleet_resource']['reservation']
    stopped = {'contract':remote.STOP_CONTRACT,'job_digest':prepared['job_digest'],
               'token':reservation['token'],'owner':reservation['owner'],
               'host':platform.node(),'executor':staging.git(ROOT,'rev-parse','HEAD'),
               'stopped':not uncertain and all(g['stopped'] for g in groups),
               'groups':groups,'no_child_started':not groups}
    transport = {'job_digest':prepared['job_digest'],'result':result if error is None else None,
                 'error':str(error)[:1500] if error else None,'stopped_evidence':stopped}
    if error is not None and (directory/'failure.json').is_file():
        failure = read_json(directory/'failure.json')
        if (failure.get('contract') != 'card-review-failure-v1' or failure.get('kind') != 'invalid-result'
                or failure.get('job_digest') != prepared['job_digest']):
            raise ValueError('retained review output failure differs from the prepared job')
        transport['output_failure'] = failure
        transport['error'] = failure['reason'][:1500]
    directory.mkdir(parents=True,exist_ok=True)
    with (directory/'remote-transport.json').open('x') as stream:
        json.dump(transport,stream,indent=2)
    return transport


def send(prepared, directory, *, ssh, repo, database, batch):
    if (not isinstance(ssh,str) or re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.@-]{0,200}',ssh) is None
            or not Path(repo).is_absolute() or not Path(database).is_absolute()):
        raise ValueError('trusted transport requires a named SSH host and absolute remote paths')
    value = read_json(Path(directory)/'remote-transport.json')
    if value['job_digest'] != prepared['job_digest']:
        raise ValueError('retained transport belongs to another prepared review')
    start = {'job_digest':prepared['job_digest'],'fleet_resource':prepared['fleet_resource']}
    # An uncertain process can still report failure/result, but cannot release.
    proof = value['stopped_evidence']
    if proof['stopped']:
        remote.checked_stop(proof,start)
    if value['result'] is not None:
        bound_result(prepared,value['result'])
    elif not isinstance(value['error'],str) or not value['error']:
        raise ValueError('retained transport lacks its exact result or failure')
    program = ("import json,sys;sys.path.insert(0,sys.argv[1]);"
        "import card_agent_optimistic_remote_review as r;v=json.load(sys.stdin);"
        "stop=v['stopped_evidence'] if v['stopped_evidence']['stopped'] else None;"
        "result=(r.accept_review(sys.argv[2],sys.argv[3],v['result'],stopped_evidence=stop) "
        "if v['result'] is not None else r.fail_review(sys.argv[2],sys.argv[3],v['error'],"
        "job_digest=v['job_digest'],stopped_evidence=stop,output_failure=v.get('output_failure')));print(json.dumps(result))")
    command = shlex.join(['python3','-c',program,str(Path(repo)/'scripts'),str(database),batch])
    result = subprocess.run(['ssh','-o','BatchMode=yes','-o','ConnectTimeout=5',ssh,command],
                            input=json.dumps(value),text=True,capture_output=True,timeout=60,check=True)
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command',choices=('run','send'))
    parser.add_argument('prepared',type=Path)
    for name in ('state-dir','repo','database'):
        parser.add_argument('--'+name,type=Path,required=True)
    for name in ('ssh','batch'):
        parser.add_argument('--'+name,required=True)
    args = parser.parse_args()
    prepared = read_json(args.prepared)
    if args.command == 'run':
        run_local(prepared,args.state_dir)
    print(json.dumps(send(prepared,args.state_dir,ssh=args.ssh,repo=args.repo,
                          database=args.database,batch=args.batch),indent=2))


if __name__ == '__main__':
    main()
