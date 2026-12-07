#!/usr/bin/env python3
"""Release one stranded fleet reservation from the host that can prove it.

A remote packet review holds its fleet reservation on the staging host, but it
owned its process groups on the reviewer's host, and only that host can take a
current census of them. The staging host also cannot reach the reviewer, so the
operator drives the exchange from the reviewer instead:

1. ask the staging host which exact start and attempt the token binds,
2. take that attempt's census here, where its groups were owned,
3. hand the census back, where the reservation is checked and released.

Every binding is re-derived from trusted staging history in step 3, so this
host only supplies the observation it is uniquely able to make.
"""

import argparse
import json
from pathlib import Path
import platform
import re
import shlex
import subprocess
import sys

# The census is taken with this checkout's own census contract, so the driver
# resolves its modules from its own directory rather than the caller's.
sys.path.insert(0, str(Path(__file__).resolve().parent))

import card_agent_optimistic_resource_recovery as recovery


def ssh_command(host, argv, *, input=None, text=True, timeout=300, check=True):
    return subprocess.run(
        ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", host, shlex.join(argv)],
        input=input, text=text, capture_output=True, timeout=timeout, check=check,
    )


def staging(host, executor, database, *command):
    """Run one checked staging command against the deployed executor."""
    result = ssh_command(host, ["python3", str(Path(executor) / "scripts/card-agent-optimistic.py"),
                                "--database", str(database), *command])
    return json.loads(result.stdout)


def checked_host(value):
    if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.@-]{0,200}", value) is None:
        raise ValueError("stranded recovery needs a named SSH staging host")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ssh", required=True)
    parser.add_argument("--executor", type=Path, required=True)
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--token", required=True)
    parser.add_argument("--reason", required=True)
    parser.add_argument("--state-dir", type=Path, required=True, action="append")
    args = parser.parse_args()
    host = checked_host(args.ssh)
    if not args.reason.strip() or len(args.reason) > 500:
        raise ValueError("stranded recovery requires a bounded reason")
    request = staging(host, args.executor, args.database, "stranded-request", args.token)
    census = recovery.census_observation(request, args.state_dir)
    remote = f"/tmp/vizier-stranded-proof-{request['start_event']}.json"
    try:
        ssh_command(host, ["sh", "-c", 'cat > "$1"', "stranded-proof", remote],
                    input=json.dumps(census).encode(), text=False)
        released = staging(host, args.executor, args.database, "recover-stranded", args.token,
                           "--reason", args.reason, "--proof", remote)
    finally:
        ssh_command(host, ["sh", "-c", 'rm -f "$1"', "stranded-proof", remote], check=False)
    print(json.dumps({"census_host": platform.node(), "staging_host": host, **released}, indent=2))


if __name__ == "__main__":
    main()
