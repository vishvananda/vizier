"""Start a pinned pipeline service only with its complete workflow test receipt."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys

import workflow_test_lane as lane
from card_agent_paths import ROOT

SERVICES = {
    'driver': 'card-agent-optimistic-driver.py',
    'coordinator': 'card-agent-optimistic-integrator.py',
    'worker': 'card-agent-optimistic-integrator-local.py',
    'packet-reviewer': 'card-agent-optimistic-packet-review-local.py',
    'editor-host': 'card-agent-optimistic-editor-remote.py',
    'supervisor': 'card-agent-repair-watch.py',
}


def prepare(root, receipt, commit, service, arguments):
    """Validate before exec; an engine-only descendant can reuse the receipt."""
    root, receipt = Path(root).resolve(), Path(receipt).resolve()
    if (not isinstance(commit, str) or not re.fullmatch('[0-9a-f]{40}', commit)
            or lane.git(root, 'rev-parse', 'HEAD') != commit):
        raise ValueError('service requires its exact deployed executor commit')
    lane.require_receipt(receipt, root)
    if service not in SERVICES:
        raise ValueError('unknown tested workflow service')
    script = root / 'scripts' / SERVICES[service]
    if script.is_symlink() or not script.is_file():
        raise ValueError('service entry point must be a regular file in the tested executor')
    if service == 'coordinator':
        # Every integration submission must consume the policy exposed by its
        # preflight authority, including when launched after a host restart.
        if arguments.count('--config') != 1 or arguments.index('--config') == len(arguments) - 1:
            raise ValueError('tested coordinator requires one explicit --config path')
        path = Path(arguments[arguments.index('--config') + 1])
        if not path.is_absolute():
            raise ValueError('tested coordinator config must use an absolute path')
        config = json.loads(path.read_text())
        if (config.get('require_preflight') is not True
                or config.get('workflow_receipt') != str(receipt)):
            raise ValueError('tested coordinator must require final preflight and this workflow receipt')
    source = lane.binding(root)
    command = [sys.executable, str(script), *arguments]
    return command, {'contract': 'tested-workflow-runtime-v1', 'executor_commit': commit,
                     'tooling_input_digest': source['input_digest'], 'service': service,
                     'workflow_receipt': str(receipt),
                     'workflow_receipt_sha256': hashlib.sha256(receipt.read_bytes()).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--receipt', type=Path, required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--service', choices=SERVICES, required=True)
    parser.add_argument('arguments', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    arguments = args.arguments[1:] if args.arguments[:1] == ['--'] else args.arguments
    command, record = prepare(ROOT, args.receipt, args.commit, args.service, arguments)
    print(json.dumps(record, sort_keys=True), flush=True)
    os.chdir(ROOT)
    os.execv(command[0], command)
