"""What the PlayerView discovery sweeps found and which fixes came from them, for the dashboard.

The sweep worker (`card_agent_discovery_sweep`) runs bounded games at the staging base on a timer and
ingests every failure into the discovery intake, where failures with the same stage, error kind,
subject and source card fold into one issue family. The dashboard reads, on the staging host, the
intake's families with their occurrence counts and the bases they were seen at, the sweep ledger's
recent runs, and the staging packets whose job's `discovery` marker names an issue (the fix lane's
packets, card_agent_discovery_planner). It publishes only counts, short identities, card names, stages and
error kinds: never paths, descriptors or case contents.
"""

import json
import shlex
import subprocess
import threading
import time

RECENT_SWEEPS = 12
MAX_FAMILIES = 40

# Runs on the staging host as `python3 - INTAKE LEDGER STAGING`; read-only throughout.
REMOTE_PROGRAM = r'''
import json, sqlite3, sys
from contextlib import closing
intake, ledger, staging = sys.argv[1:4]
def connect(path):
    return closing(sqlite3.connect("file:" + path + "?mode=ro", uri=True, timeout=5))
families, settled = [], {}
with connect(intake) as db:
    # A fix's intake batch: reserved while in flight or awaiting its replay, then resolved or returned (stage 3).
    for identity, status in db.execute("SELECT id, status FROM batches WHERE id LIKE 'discovery-fix-%'"):
        settled[identity] = status
    rows = db.execute("SELECT id, family, status FROM issues").fetchall()
    for identity, family, status in rows:
        family = json.loads(family)
        seen = db.execute("SELECT descriptor, resolved_by FROM occurrences WHERE issue=?", (identity,)).fetchall()
        bases = []
        for descriptor, _ in seen:
            commit = json.loads(descriptor).get("source_commit")
            if isinstance(commit, str) and commit not in bases:
                bases.append(commit)
        families.append({"id": identity, "stage": family.get("stage"), "error_kind": family.get("error_kind"),
                         "subject": family.get("subject"), "source_card": family.get("source_card"),
                         "status": status, "occurrences": len(seen),
                         "resolved": sum(1 for _, resolved in seen if resolved), "bases": bases})
sweeps = []
try:
    with open(ledger) as stream:
        for line in stream:
            row = json.loads(line)
            sweeps.append({"at": row.get("at"), "base": row.get("base"), "games": row.get("games"),
                           "failures": row.get("failures"), "cases": row.get("ingested_cases"),
                           "issues": len(row.get("issues") or []), "ingest": row.get("ingest"),
                           "seconds": row.get("seconds")})
except FileNotFoundError:
    pass
fixes, base = [], None
with connect(staging) as db:
    base = db.execute("SELECT base FROM staging_config").fetchone()[0]
    for identity, job, status in db.execute("SELECT id, job, status FROM packets WHERE job LIKE '%discovery%'"):
        value = json.loads(job)
        origin = value.get("discovery") if isinstance(value.get("discovery"), dict) else None
        for issue in (origin or {}).get("issues") or []:
            if isinstance(issue, str):
                fixes.append({"packet": identity, "status": status, "issue": issue,
                              "resolution": settled.get(identity),
                              "cards": [name for name in origin.get("source_cards") or [] if isinstance(name, str)][:8]})
print(json.dumps({"base": base, "families": families, "sweeps": sweeps, "fixes": fixes}, separators=(",", ":")))
'''


def resolution(fix):
    """Where a fix stands after review: in flight, published and awaiting the sweep's replay, or settled."""
    batch = fix.get("resolution")
    if batch == "reserved":
        return "awaiting replay" if fix.get("status") == "released" else "in flight"
    return {"resolved": "resolved", "returned": "returned to the queue", "released": "released",
            "awaiting-sweep": "awaiting a clean sweep"}.get(batch, batch)


def project(raw, now=None):
    """The public panel: families ranked by occurrences, recent sweeps, fix packets, all without paths."""
    if not isinstance(raw, dict) or not isinstance(raw.get("families"), list) or not isinstance(raw.get("sweeps"), list):
        raise ValueError("discovery reply has no families or sweeps")
    now = time.time() if now is None else now
    base = raw.get("base") if isinstance(raw.get("base"), str) else None
    sweeps = [row for row in raw["sweeps"] if isinstance(row, dict) and isinstance(row.get("at"), (int, float))]
    latest = max(sweeps, key=lambda row: row["at"]) if sweeps else None
    fixes = [fix for fix in raw.get("fixes") or [] if isinstance(fix, dict) and isinstance(fix.get("issue"), str)]
    fixing = {}
    for fix in fixes:
        fixing.setdefault(fix["issue"], []).append(fix)
    families = []
    for family in raw["families"]:
        if not isinstance(family, dict) or not isinstance(family.get("id"), str):
            continue
        bases = [commit for commit in family.get("bases") or [] if isinstance(commit, str)]
        # Seen at the base the sweeps run now: the failure still reproduces. Not seen there, with sweeps run
        # at that base, means the base no longer produces it.
        current = bool(base and base in bases)
        swept_now = bool(base and any(row.get("base") == base for row in sweeps))
        families.append({
            "id": family["id"][:12], "stage": family.get("stage"), "error_kind": family.get("error_kind"),
            "subject": family.get("subject"), "source_card": family.get("source_card"),
            "status": family.get("status"), "occurrences": int(family.get("occurrences") or 0),
            "resolved": int(family.get("resolved") or 0), "bases_seen": len(bases),
            "reproduces": current if swept_now else None,
            "fixes": [{"packet": fix["packet"], "status": fix.get("status"), "cards": fix.get("cards") or [],
                       "resolution": resolution(fix)} for fix in fixing.get(family["id"], [])]})
    families.sort(key=lambda family: (-family["occurrences"], family["id"]))
    recent = sorted(sweeps, key=lambda row: row["at"], reverse=True)[:RECENT_SWEEPS]
    return {
        "status": "ok", "base": base[:10] if base else None,
        "sweeps": {"count": len(sweeps), "games": sum(int(row.get("games") or 0) for row in sweeps),
                   "failures": sum(int(row.get("failures") or 0) for row in sweeps),
                   "last_at": latest["at"] if latest else None,
                   "last_age_seconds": round(now - latest["at"]) if latest else None,
                   "recent": [{**row, "base": (row.get("base") or "")[:10]} for row in recent]},
        "families": families[:MAX_FAMILIES], "family_count": len(families),
        "fixes": [{"packet": fix["packet"], "status": fix.get("status"), "issue": fix["issue"][:12],
                   "cards": fix.get("cards") or [], "resolution": resolution(fix)} for fix in fixes],
    }


class Discovery:
    """The discovery panel, read on the staging host through one bounded SSH call per interval."""

    def __init__(self, ssh, intake, ledger, staging_database, interval=120, run=subprocess.run):
        self.ssh, self.paths = ssh, (str(intake), str(ledger), str(staging_database))
        self.interval, self.run = interval, run
        self.lock = threading.Lock()
        self.value, self.checked = None, None

    def get(self):
        with self.lock:
            if self.checked is None or time.monotonic() - self.checked >= self.interval:
                try:
                    self.value = project(self.read())
                except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
                    # Keep the last panel, marked stale, rather than blanking it on one failed read.
                    self.value = {**(self.value or {}), "status": f"unavailable ({type(error).__name__})"}
                self.checked = time.monotonic()
            return self.value

    def read(self):
        command = shlex.join(["nice", "-n", "10", "python3", "-", *self.paths])
        argv = (["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=5", self.ssh, command] if self.ssh
                else ["sh", "-c", command])
        result = self.run(argv, input=REMOTE_PROGRAM, text=True, capture_output=True, timeout=120, check=True)
        return json.loads(result.stdout)
