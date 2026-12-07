"""Cards implemented against cards available, overall and by set, read from the accepted base.

The legacy queue's `implementation_status` stopped following the cards once the staging route
took over integration: on 2026-09-28 it counted 91 verified Tenth Edition cards while the
repository's support records at main said 173. The records are the truth: each imported set has
`fixtures/card-support/<SET>/collection.json` (its name and release date) and one record per card
under `cards/`, whose `verification_status` is `verified` once the card's cases prove it.

The staging database names the accepted base (`staging_config.base`, which every settled batch
advances to the new main) and the repository holding it. `REMOTE_PROGRAM` runs on the staging host
over SSH and reads the records from that commit with one `git cat-file --batch`, so no checkout is
touched; `SetCoverage` keeps the result by commit and asks again only for the commit, so the
records are read once per main.
"""

import json
import shlex
import subprocess
import threading
import time

REMOTE_PROGRAM = r'''
import json, sqlite3, subprocess, sys

database, known = sys.argv[1], sys.argv[2]
connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True, timeout=5)
repo, base = connection.execute("SELECT repo, base FROM staging_config").fetchone()
connection.close()
commit = subprocess.run(["git", "-C", repo, "rev-parse", "--verify", base + "^{commit}"],
                        capture_output=True, text=True, check=True).stdout.strip()
if commit == known:
    print(json.dumps({"commit": commit, "unchanged": True}))
    sys.exit(0)
paths = subprocess.run(["git", "-C", repo, "ls-tree", "-r", "--name-only", commit, "--", "fixtures/card-support"],
                       capture_output=True, text=True, check=True).stdout.split("\n")
wanted = [path for path in paths if path.endswith("/collection.json")
          or (path.endswith(".json") and path.count("/") == 5 and path.split("/")[3] == "cards")]
batch = subprocess.run(["git", "-C", repo, "cat-file", "--batch"], capture_output=True, check=True,
                       input="".join(f"{commit}:{path}\n" for path in wanted).encode())
data, offset, sets, identities = batch.stdout, 0, {}, {}
for path in wanted:
    end = data.index(b"\n", offset)
    header = data[offset:end].split()
    if len(header) != 3:
        raise ValueError(f"cat-file could not read {path}")
    size = int(header[2])
    record = json.loads(data[end + 1:end + 1 + size])
    offset = end + 2 + size
    code = path.split("/")[2]
    entry = sets.setdefault(code, {"code": code, "name": code, "released_at": None, "cards": 0, "verified": 0})
    if path.endswith("/collection.json"):
        entry["name"] = record.get("set_name") or code
        entry["released_at"] = record.get("released_at")
        continue
    verified = record.get("verification_status") == "verified"
    entry["cards"] += 1
    entry["verified"] += verified
    oracle = record.get("oracle_id")
    if oracle:
        identities[oracle] = identities.get(oracle, False) or verified
print(json.dumps({"commit": commit, "cards": len(identities), "verified": sum(identities.values()),
                  "sets": sorted(sets.values(), key=lambda entry: (entry["released_at"] or "", entry["code"]))},
                 separators=(",", ":")))
'''


def valid(value):
    """The remote reply's shape, or ValueError: a count the page trusts must be a count."""
    if not isinstance(value, dict) or not isinstance(value.get("commit"), str):
        raise ValueError("set coverage reply has no commit")
    if value.get("unchanged"):
        return value
    count = lambda number: type(number) is int and number >= 0
    if not (count(value.get("cards")) and count(value.get("verified")) and isinstance(value.get("sets"), list)):
        raise ValueError("set coverage reply has no counts")
    for entry in value["sets"]:
        if (not isinstance(entry, dict) or not isinstance(entry.get("code"), str) or not isinstance(entry.get("name"), str)
                or not count(entry.get("cards")) or not count(entry.get("verified")) or entry["verified"] > entry["cards"]):
            raise ValueError("set coverage reply has a malformed set")
    return value


class SetCoverage:
    """Implemented and available cards at the accepted base, refreshed when the base moves."""

    def __init__(self, ssh, staging_database, interval=120, run=subprocess.run):
        self.ssh, self.database, self.interval, self.run = ssh, str(staging_database), interval, run
        self.lock = threading.Lock()
        self.value, self.checked = None, None

    def get(self):
        with self.lock:
            if self.checked is None or time.monotonic() - self.checked >= self.interval:
                try:
                    reply = valid(self.read())
                    if not reply.get("unchanged"):
                        self.value = reply
                except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
                    pass  # keep the last counts; they name the commit they were read at
                self.checked = time.monotonic()
            return self.value

    def read(self):
        known = self.value["commit"] if self.value else "-"
        command = shlex.join(["nice", "-n", "10", "python3", "-", self.database, known])
        if self.ssh:
            argv = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=5", self.ssh, command]
        else:
            argv = ["sh", "-c", command]
        result = self.run(argv, input=REMOTE_PROGRAM, text=True, capture_output=True, timeout=120, check=True)
        return json.loads(result.stdout)
