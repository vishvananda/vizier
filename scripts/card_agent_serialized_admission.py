"""Admission and obligations of a packet that claims a serialized boundary.

design/serialized-boundary-admission.md. Three tiers: the obligations here are deterministic and apply to
every packet; a large-model typed-foundation packet is admitted with its claim by policy; anything else
needs an operator approval recorded in staging (`approve`). `policy/serialized-boundaries.json` is the one
table of what each boundary owns and which compatibility-ledger constants a change to it must move.
"""

from contextlib import closing
import json
from pathlib import Path
import re
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
POLICY = 'policy/serialized-boundaries.json'
LEDGER = 'policy/compatibility-versions.json'
MIGRATIONS = 'policy/version-migrations.json'
CONTRACT = 'card-serialized-admission-v1'
APPROVED = 'serialized-admission-approved'
USED = 'serialized-admission-used'
PUBLISHED = 'serialized-boundary-published'
# The handoff holds a frozen candidate to the obligations only under a review that started at or after this
# runtime, and the merged tree only for a batch frozen after it, as `card_agent_contract.BOUNDARY_RULE_SINCE`
# grandfathers the diff rule: the two September snapshot-codec packets and the wire-42 batch predate both.
OBLIGATIONS_SINCE = 1790486400.0
# Open boundary authority (`open_authority`) holds a frozen candidate to every boundary its diff touched only under
# a review that started at or after its runtime, 4457fb992f, whose base advanced 2026-09-30 07:27:22 UTC while
# staging was paused. Batch 9200b1b8 froze the connive foundation corpus-fnd-f0234c61, reviewed on 09-29 under its
# claims (snapshot-codec, state-schema, version-migration), which own every boundary path it changed. Held to the
# touched set, its state/topology.rs change was refused for not moving mtg-event-codec, which it never claimed.
OPEN_AUTHORITY_SINCE = 1790753242.0
ROW_KEYS = {'paths', 'versions', 'may_move', 'migration', 'backward_readable', 'obligation'}
MIGRATION_FIELDS = ('boundary', 'from', 'to', 'reason', 'compatibility_test', 'migration')
VERSION_RE = re.compile(
    r"^(?:pub )?const ([A-Z0-9_]*(?:VERSION|PROFILE|ABI)[A-Z0-9_]*): "
    r"(?:u(?:16|32|64)|CodecVersion) = (?:CodecVersion\()?([0-9_]+)\)?;$", re.MULTILINE)
_TABLE = {}


def table(path=None):
    """{boundary: row} from the policy table, validated once per path."""
    path = Path(path) if path else ROOT / POLICY
    key = str(path.resolve())
    if key not in _TABLE:
        from card_agent_contract import SERIALIZED_BOUNDARIES
        value = json.loads(path.read_text(encoding='utf-8'))
        rows = value.get('boundaries') if isinstance(value, dict) else None
        if value.get('schema') != 1 or not isinstance(rows, dict) or set(rows) != set(SERIALIZED_BOUNDARIES):
            raise ValueError(f'{POLICY} needs schema 1 and one row per serialized boundary')
        ids = {entry['id'] for entry in json.loads((path.parent / 'compatibility-versions.json')
                                                    .read_text(encoding='utf-8'))['boundaries']}
        for name, row in rows.items():
            if (not isinstance(row, dict) or set(row) != ROW_KEYS or row['migration'] != 'required'
                    or row['backward_readable'] is not False or not isinstance(row['obligation'], str)
                    or any(not isinstance(row[k], list) or any(not isinstance(v, str) for v in row[k])
                           for k in ('paths', 'versions', 'may_move'))
                    or set(row['versions']) & set(row['may_move'])
                    or not set(row['versions']) | set(row['may_move']) <= ids):
                raise ValueError(f'{POLICY}: {name} is not a well-formed boundary row')
        _TABLE[key] = {name: {**row, 'paths': tuple(row['paths'])} for name, row in rows.items()}
    return _TABLE[key]


def reset_open(read):
    """Whether the Oracle lowering reset is open in the base tree (design/serialized-boundary-admission.md
    #lowering-reset), so a diff cannot open it for itself.

    While it is open a packet does not move a version: the integrator moves each changed boundary's versions once
    per batch on the merged tree, and no move needs a migration record. Reset close removes the policy's `reset`
    entry and appends one record per boundary.
    """
    import lowering_reset
    return lowering_reset.parse(read('base', POLICY))


def paths():
    """{boundary: owned paths}, the shape `card_agent_contract.BOUNDARY_PATHS` keeps."""
    return {name: row['paths'] for name, row in table().items()}


def claims(job):
    return sorted((job.get('claims') or {}).get('serialized_boundaries') or [])


def open_authority(job):
    """Whether the job may change any serialized boundary its rule needs, the ones its diff touches then being its
    claims: tier 2 (`policy_admits`), a large-model typed foundation. Connive, infect and start-your-engines
    (2026-09-28 to 09-30) each parked `needs_foundation` for a boundary nobody had registered and waited on a
    registry landing; such an editor now makes the change in its own turn under the same obligations."""
    return policy_admits(job)


def touched(changed, claimed=()):
    """The serialized boundaries owning a changed path that no boundary of `claimed` owns.

    A path several boundaries own (topology.rs holds the snapshot, event and hash versions) is covered by any one
    claimed owner, as the diff rule reads it; claiming the rest would demand their version moves too. Connive
    foundation corpus-fnd-f0234c61 claims snapshot-codec and changed topology.rs; runtime 4457fb992f held it to
    event-codec as well and refused it at batch 9200b1b8's handoff.
    """
    from card_agent_contract import undeclared_boundary_paths
    return sorted({boundary for owners in undeclared_boundary_paths(changed, claimed).values() for boundary in owners})


# Boundaries open authority never opens: their versions are the integrator's to move per batch. Earthbend's
# foundation corpus-fnd-e3152e58 (2026-10-01) moved CARDPACK_ARTIFACT_VERSION 85->86 and the catalog section
# 198->199 under open authority; supports_version is exact, so every checked-in .vzc stopped loading and its full
# gates failed. The integrator versions the cardpack sections a batch extends when it recompiles (since 09-14).
INTEGRATOR_VERSIONED = frozenset({'artifact-codec'})
# The handoff holds a frozen candidate to that exclusion only under a review that started at or after its runtime,
# 291351aaed, whose base advanced 2026-10-01 14:24:40 UTC. Batch 1f12542c froze the destroy-power and speed
# foundations, reviewed on 09-30 when open authority still opened artifact-codec; refused for its versions, they
# blocked the batch although they had met that boundary's obligations as the rule then stood.
INTEGRATOR_VERSIONED_SINCE = 1790864680.0


def effective(job, changed, integrator_versioned=INTEGRATOR_VERSIONED):
    """The boundaries a diff is held to: the job's claims, and for an open-authority job the owners of each changed
    boundary path its claims do not already cover, less those the integrator versions. The handoff passes an empty
    `integrator_versioned` for a review from before that exclusion (`INTEGRATOR_VERSIONED_SINCE`)."""
    claimed = claims(job)
    opened = set(touched(changed, claimed)) - set(integrator_versioned) if open_authority(job) else set()
    return sorted(set(claimed) | opened)


def obligations(job):
    """The claimed boundaries' rows, for the editor's task view and the checks."""
    rows = table()
    return {name: rows[name] for name in claims(job)}


def describe(job):
    """What the editor must move for its claims, as plain text; empty for a job that claims nothing."""
    lines = []
    if open_authority(job):
        lines.append('This foundation may change any serialized boundary its rule needs (policy/serialized-'
                     'boundaries.json lists each one\'s paths and obligations): a boundary whose paths your diff '
                     'changes is claimed by that change and held to its row, and one your families do not '
                     'register yet is added to the needing family\'s "boundaries" in policy/proven-features.json. '
                     'A boundary is never a reason for needs_foundation here.')
    for name, row in obligations(job).items():
        lines.append(f'{name}: {row["obligation"]}')
        if row['versions']:
            lines.append('  must move by one when its paths change: ' + ', '.join(row['versions']))
        if row['may_move']:
            lines.append('  may also move by one: ' + ', '.join(row['may_move']))
    if lines:
        lines.append('Every moved constant needs one appended policy/version-migrations.json record from its base '
                     'value to its new one whose compatibility_test names tests in the tree; no other version '
                     'constant may move; `check` and `audit` refuse the tree otherwise.')
    return '\n'.join(lines)


# Admission tiers.

def policy_admits(job):
    """Tier 2: a typed-foundation packet a large-model editor role builds may claim serialized boundaries."""
    from card_agent_profiles import LUNA_EDIT, large_model_editor
    return (job.get('job_kind') == 'typed-foundation' and bool(job.get('path_grant', {}).get('roots'))
            and large_model_editor(job.get('execution_profile', LUNA_EDIT)))


def matching(job, approvals):
    """The first tier-3 approval that names this job or its families and boundaries; None without one."""
    import card_agent_foundation_family as foundation_family
    families = foundation_family.families(job)
    for approval in approvals:
        if approval.get('job_id') == job['job_id']:
            return approval
        if families and approval.get('families') == families and approval.get('boundaries') == claims(job):
            return approval
    return None


def admits(job, approvals=()):
    """Whether the fence lets this job through: no claim, a tier-2 profile, or a matching tier-3 approval."""
    return not claims(job) or policy_admits(job) or matching(job, approvals) is not None


def require_admission(job, approvals=()):
    if admits(job, approvals):
        return
    from card_agent_profiles import LUNA_EDIT
    raise ValueError(
        f"{job['job_id']} claims {', '.join(claims(job))} under profile {job.get('execution_profile', LUNA_EDIT)}: "
        'a serialized boundary is admitted for a large-model typed-foundation packet by policy, and otherwise '
        'only under a recorded operator approval (card-agent-optimistic.py admit-serialized)')


def approvals(db):
    """Unspent tier-3 approvals in staging history, oldest first."""
    if not db.execute("SELECT 1 FROM sqlite_master WHERE name='history'").fetchone():
        return []
    spent = {json.loads(r[0])['approval_digest'] for r in
             db.execute('SELECT payload FROM history WHERE kind=?', (USED,))}
    found = []
    for (payload,) in db.execute('SELECT payload FROM history WHERE kind=? ORDER BY id', (APPROVED,)):
        value = json.loads(payload)
        if value.get('contract') == CONTRACT and value['digest'] not in spent:
            found.append(value)
    return found


def spend(db, job, approvals):
    """Record that an admitted job used its tier-3 approval, so the approval admits one packet."""
    if not claims(job) or policy_admits(job):
        return None
    approval = matching(job, approvals)
    if approval is None:
        raise ValueError(f"{job['job_id']} was admitted without its serialized admission")
    import card_agent_optimistic as staging
    payload = {'approval_digest': approval['digest'], 'job_id': job['job_id'], 'job_digest': staging.digest(job)}
    staging.record(db, USED, payload)
    return payload


def approve(database, subject, *, approved_by, reason, boundaries=None):
    """Record one operator approval: `feature:NAME[,feature:NAME]` (boundaries from the registry) or a job id."""
    import card_agent_foundation_family as foundation_family
    import card_agent_optimistic as staging
    import card_agent_proven_features as proven_features
    from card_agent_contract import JOB_ID, SERIALIZED_BOUNDARIES
    for label, text in (('approved_by', approved_by), ('reason', reason)):
        if not isinstance(text, str) or not text.strip() or len(text) > 2000:
            raise ValueError(f'serialized admission needs a bounded {label}')
    value = {'contract': CONTRACT, 'approved_by': approved_by.strip(), 'reason': reason.strip(),
             'tier': 'operator', 'at': time.time()}
    if subject.startswith(foundation_family.CLAIM):
        names = sorted({part[len(foundation_family.CLAIM):] for part in subject.split(',')})
        entries = {entry['name']: entry for entry in proven_features.features()}
        missing = [name for name in names if name not in entries]
        if missing:
            raise ValueError('unknown families: ' + ', '.join(missing))
        found = sorted({b for name in names for b in entries[name].get('boundaries') or ()})
        if boundaries is not None and sorted(boundaries) != found:
            raise ValueError(f'the registry gives {", ".join(names)} the boundaries {", ".join(found)}')
        if not found:
            raise ValueError(f'{", ".join(names)} claims no serialized boundary; nothing to admit')
        value.update(families=names, boundaries=found)
    else:
        if not JOB_ID.fullmatch(subject):
            raise ValueError('subject is feature:NAME[,feature:NAME] or a job id')
        if not boundaries or set(boundaries) - SERIALIZED_BOUNDARIES:
            raise ValueError('a job approval names the serialized boundaries it admits')
        value.update(job_id=subject, boundaries=sorted(boundaries))
    value['obligations'] = {name: table()[name]['obligation'] for name in value['boundaries']}
    value['digest'] = staging.digest({k: v for k, v in value.items() if k != 'at'})
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if not db.execute("SELECT 1 FROM sqlite_master WHERE name='history'").fetchone():
            raise ValueError('serialized admission needs an initialized staging database')
        for prior in approvals(db):
            if prior['digest'] == value['digest']:
                return prior
        staging.record(db, APPROVED, value)
    return value


# Obligations on a diff.

def constants(source):
    """{constant: value} for the versioned constants a Rust source declares; empty for a missing file."""
    if source is None:
        return {}
    return {name: int(value.replace('_', '')) for name, value in VERSION_RE.findall(source)}


def _json(read, ref, path):
    text = read(ref, path)
    return json.loads(text) if text is not None else None


class TreeReader:
    """Reads `path` at `base` or `new`, and finds text under a directory, from Git refs or the worktree."""

    def __init__(self, repo, base, new=None):
        self.repo, self.refs = Path(repo), {'base': base, 'new': new}

    def __call__(self, ref, path):
        target = self.refs[ref]
        if target is None:
            file = self.repo / path
            return file.read_text(encoding='utf-8') if file.is_file() else None
        result = subprocess.run(('git', 'show', f'{target}:{path}'), cwd=self.repo, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, check=False)
        return result.stdout.decode('utf-8') if result.returncode == 0 else None

    def contains(self, ref, directory, needle):
        target = self.refs[ref]
        if target is None:
            command = ('grep', '-rqF', '--', needle, directory)
        else:
            command = ('git', 'grep', '-qF', needle, target, '--', directory)
        return subprocess.run(command, cwd=self.repo, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                              check=False).returncode == 0


def versioned_paths():
    """The paths this runtime's compatibility ledger says declare a version constant."""
    if 'versioned' not in _TABLE:
        entries = json.loads((ROOT / LEDGER).read_text(encoding='utf-8'))['boundaries']
        _TABLE['versioned'] = frozenset(entry['path'] for entry in entries)
    return _TABLE['versioned']


def owned_changes(changed, claimed):
    """{boundary: [changed paths it owns]} for the claimed boundaries, without tests and the ledgers."""
    rows = table()
    found = {}
    for path in sorted(set(changed)):
        if path.endswith('_tests.rs') or path in (LEDGER, MIGRATIONS):
            continue
        for name in claimed:
            if any(path == owner or owner.endswith('/') and path.startswith(owner) for owner in rows[name]['paths']):
                found.setdefault(name, []).append(path)
    return found


def _moved(changed, claimed, read):
    """{ledger id: {'from', 'to', 'constant', 'path', 'boundaries'}} for every moved constant, refusing a move
    no claimed boundary implies, a move of more than one, and a lost constant or ledger entry."""
    rows = table()
    base_entries = {e['id']: e for e in (_json(read, 'base', LEDGER) or {'boundaries': []})['boundaries']}
    new_entries = {e['id']: e for e in (_json(read, 'new', LEDGER) or {'boundaries': []})['boundaries']}
    for identity, entry in base_entries.items():
        if new_entries.get(identity) != entry:
            raise ValueError(f'{LEDGER} changed or lost its {identity} entry; a card packet appends migrations '
                             'and never edits a compatibility boundary')
    from card_agent_contract import boundary_owners
    for identity in set(new_entries) - set(base_entries):
        if not set(boundary_owners(new_entries[identity]['path'])) & set(claimed):
            raise ValueError(f'{LEDGER} gains {identity} for a path no claimed boundary owns; a new compatibility '
                             'boundary is the owner\'s decision')
    implied = {identity: [name for name in claimed if identity in rows[name]['versions'] + rows[name]['may_move']]
               for identity in new_entries}
    moved, sources = {}, {}
    for identity, entry in sorted(new_entries.items()):
        if entry['path'] not in set(changed):
            continue
        if entry['path'] not in sources:
            sources[entry['path']] = (constants(read('base', entry['path'])), constants(read('new', entry['path'])))
        before, after = sources[entry['path']]
        old, new = before.get(entry['constant']), after.get(entry['constant'])
        if new is None:
            raise ValueError(f'{entry["path"]} no longer declares {entry["constant"]} ({identity})')
        if old is None or old == new:
            continue
        if not implied[identity]:
            raise ValueError(
                f'{entry["path"]} moves {entry["constant"]} ({identity}) from {old} to {new} and the job claims '
                + (', '.join(claimed) if claimed else 'no serialized boundary')
                + ', none of which implies it: a version moves only under the foundation that claims its '
                'boundary (policy/serialized-boundaries.json)')
        if new != old + 1:
            raise ValueError(f'{entry["constant"]} ({identity}) moves from {old} to {new}; one packet moves a '
                             'version by exactly one')
        moved[identity] = {'from': old, 'to': new, 'constant': entry['constant'], 'path': entry['path'],
                           'boundaries': implied[identity]}
    return moved


def moved_ids(changed, read):
    """The compatibility-ledger ids whose constant differs between base and new in a changed file; no checks."""
    entries = (_json(read, 'new', LEDGER) or _json(read, 'base', LEDGER) or {'boundaries': []})['boundaries']
    found, sources = set(), {}
    for entry in entries:
        path = entry['path']
        if path not in set(changed):
            continue
        if path not in sources:
            sources[path] = (constants(read('base', path)), constants(read('new', path)))
        old, new = (side.get(entry['constant']) for side in sources[path])
        if old is not None and new is not None and old != new:
            found.add(entry['id'])
    return found


def integrator_opened(changed, claimed, read):
    """The boundaries an integrator's merged diff opens beyond `claimed`: what it is held to besides the claims.

    Since 2026-10-21 the integrator may change a serialized boundary no packet claims, under the same obligations
    (`require_obligations`). A changed boundary path no claimed boundary owns opens its owner. A path several
    boundaries own (topology.rs holds the state, event and hash versions) is covered by any one that is already
    open; otherwise it opens the owners whose required version this diff moved, or all of them when it moved none,
    so a change that moves no version is refused with every version it might need.
    """
    from card_agent_contract import undeclared_boundary_paths
    uncovered = undeclared_boundary_paths(changed, claimed)
    held = set(claimed) | {owners[0] for owners in uncovered.values() if len(owners) == 1}
    moved = moved_ids(changed, read) if any(len(owners) > 1 for owners in uncovered.values()) else set()
    rows = table()
    for owners in uncovered.values():
        if held.intersection(owners):
            continue
        held.update([name for name in owners if set(rows[name]['versions']) & moved] or owners)
    return sorted(held - set(claimed))


def _require_versions(changed, claimed, moved):
    for name, paths in owned_changes(changed, claimed).items():
        missing = [identity for identity in table()[name]['versions'] if identity not in moved]
        if missing:
            raise ValueError(
                f'the job claims {name} and changes {", ".join(paths[:6])}, so {", ".join(missing)} must move by '
                'one with a migration record (policy/serialized-boundaries.json); a format change without a '
                'version move is what older readers cannot detect')


def _require_migrations(changed, moved, read, required=True):
    base = _json(read, 'base', MIGRATIONS) or []
    new = _json(read, 'new', MIGRATIONS) or []
    if MIGRATIONS in set(changed) and not moved:
        raise ValueError(f'{MIGRATIONS} changes while no version constant moves')
    if new[:len(base)] != base:
        raise ValueError(f'{MIGRATIONS} keeps its existing records as they are; a packet appends')
    added = {}
    for index, record in enumerate(new[len(base):], len(base)):
        if not isinstance(record, dict) or set(record) != set(MIGRATION_FIELDS):
            raise ValueError(f'{MIGRATIONS} record {index} needs exactly {", ".join(MIGRATION_FIELDS)}')
        identity = record['boundary']
        if identity not in moved or identity in added:
            raise ValueError(f'{MIGRATIONS} record {index} names {identity}, which this candidate does not move '
                             'exactly once')
        if (record['from'], record['to']) != (moved[identity]['from'], moved[identity]['to']):
            raise ValueError(f'{MIGRATIONS} record {index} runs {record["from"]} to {record["to"]}; '
                             f'{identity} moves {moved[identity]["from"]} to {moved[identity]["to"]}')
        for field in ('reason', 'compatibility_test', 'migration'):
            if not isinstance(record[field], str) or not record[field].strip():
                raise ValueError(f'{MIGRATIONS} record {index} has an empty {field}')
        for test in [part.strip() for part in record['compatibility_test'].split(';')]:
            crate, _, rest = test.partition('::')
            name = rest.rsplit('::', 1)[-1]
            directory = f'crates/{crate.replace("_", "-")}/src'
            if (not crate or not rest or not re.fullmatch(r'[a-z_][a-z0-9_]*', name)
                    or not (getattr(read, 'contains', None) is None or read.contains('new', directory, f'fn {name}'))):
                raise ValueError(f'{MIGRATIONS} record {index} names compatibility test {test}, which is not a '
                                 f'test function under {directory}')
        added[identity] = record
    missing = sorted(set(moved) - set(added)) if required else []
    if missing:
        raise ValueError(f'{", ".join(missing)} moved without a {MIGRATIONS} record from the base value to the '
                         'new one')
    return added


def proto_entries(source):
    """{(block, name): number} for every field and enum value; a oneof shares its message's numbers."""
    entries, stack = {}, []
    for raw in (source or '').splitlines():
        line = re.sub(r'//.*', '', raw).strip()
        opened = re.match(r'^(message|enum|oneof|service|extend)\s+([\w.]+)\s*\{', line)
        declaration = not line.startswith(('option', 'reserved', 'syntax', 'package', 'import', 'extensions'))
        field = declaration and not opened and re.match(
            r'^(?:(?:optional|repeated|required)\s+)?(?:[\w.]+(?:<[\w., ]+>)?\s+)?(\w+)\s*=\s*(\d+)\s*[;\[]', line)
        if field and stack:
            block = '.'.join(name for name in stack if name != '#')
            entries[(block, field.group(1))] = int(field.group(2))
        for _ in range(line.count('{')):
            # A oneof shares its message's number space, so it adds no block name.
            stack.append(opened.group(2) if opened and opened.group(1) != 'oneof' else '#')
            opened = None
        for _ in range(line.count('}')):
            if stack:
                stack.pop()
    return entries


def _require_additive_protos(changed, claimed, read):
    rows = table()
    for path in sorted(set(changed)):
        if not path.endswith('.proto') or not any(
                path == owner or owner.endswith('/') and path.startswith(owner)
                for name in claimed for owner in rows[name]['paths']):
            continue
        before, after = proto_entries(read('base', path)), proto_entries(read('new', path))
        for (block, name), number in sorted(before.items()):
            if after.get((block, name)) != number:
                raise ValueError(f'{path} changes or removes {block}.{name} = {number}; a schema change is '
                                 'additive so every older payload still decodes')
        taken = {}
        for (block, name), number in sorted(before.items()):
            taken.setdefault(block, set()).add(number)
        for block, name in sorted(set(after) - set(before)):
            number = after[(block, name)]
            if number in taken.get(block, set()):
                raise ValueError(f'{path} gives {block}.{name} the number {number}, which {block} already uses')
            taken.setdefault(block, set()).add(number)


def require_obligations(changed, job, read, claimed=None, merged=False):
    """Hold a diff to its claimed boundaries' obligations; return what moved and the records added.

    `read(ref, path)` returns the text of `path` at `ref` in {'base', 'new'} or None; a `TreeReader` also
    answers `contains`, which the migration record's named tests need. Runs after
    `card_agent_contract.require_declared_boundaries`, in the same places. `claimed` defaults to the job's
    `effective` boundaries; the handoff passes the claims alone for a review from before open authority.
    `merged` marks the integrator's merged diff of a batch, which moves the versions while the lowering reset
    is open (`reset_open`).
    """
    changed = sorted(set(changed))
    claimed = effective(job, changed) if claimed is None else sorted(claimed)
    if job.get('job_kind') == 'investigation' or not any(
            path in (LEDGER, MIGRATIONS) or path in versioned_paths() or path.endswith('.proto')
            or owned_changes([path], claimed) for path in changed):
        return {'moved': {}, 'migrations': {}}   # nothing a boundary versions changed; read no tree
    moved = _moved(changed, claimed, read)
    reset = reset_open(read)
    if reset and not merged:
        if moved:
            raise ValueError(
                f'this packet moves {", ".join(sorted(moved))}; while the lowering reset is open the integrator '
                'moves each changed boundary\'s versions once per batch and a packet does not move them '
                '(design/serialized-boundary-admission.md#lowering-reset)')
    else:
        _require_versions(changed, claimed, moved)
    migrations = _require_migrations(changed, moved, read, required=not reset)
    _require_additive_protos(changed, claimed, read)
    return {'moved': moved, 'migrations': migrations}


def require_registered(changed, job, entries):
    """An open-authority foundation that touched a boundary its families do not register must register it.

    `entries` is the candidate's decoded policy/proven-features.json (`card_agent_foundation_family`'s
    `worktree_entries` or `committed_entries`). The boundary belongs in the entry of the family whose rule
    needs it, so the planner claims it for that family's later packets from the start.
    """
    new = sorted(set(effective(job, changed)) - set(claims(job)))
    if not new:
        return
    import card_agent_foundation_family as foundation_family
    families = foundation_family.families(job)
    landed = {entry['name']: entry for entry in entries}
    registered = {boundary for name in families for boundary in (landed.get(name) or {}).get('boundaries') or ()}
    missing = [boundary for boundary in new if boundary not in registered]
    if missing:
        raise ValueError(
            'this foundation changes the serialized boundaries ' + ', '.join(missing) + ' that '
            + (', '.join(families) if families else 'no family it builds') + ' do'
            + ('es' if len(families) == 1 else '') + ' not register: add them to the "boundaries" of the '
            'entry whose rule needs them in policy/proven-features.json, so that family\'s later packets claim them '
            'from the start. A boundary the rule does not need is a change to take back instead.')


def summary(job, proof, boundaries=None):
    """The lineage entry for a candidate that moved a version; None when nothing moved."""
    if not proof['moved']:
        return None
    return {'job_id': job['job_id'], 'boundaries': claims(job) if boundaries is None else boundaries,
            'moved': proof['moved'],
            'migrations': proof['migrations']}


def record_published(database, accepted):
    """Write the batch's `serialized-boundary-published` history row once, when a version moved.

    `merged` is the proposal's own entry (`card_agent_optimistic_handoff.merged_proof`): the packets' claims and,
    under `integrator_opened`, the boundaries the integrator opened beyond them.
    """
    import card_agent_optimistic as staging
    entries = [packet['serialized_boundaries'] for packet in accepted['candidate_lineage']
               if 'serialized_boundaries' in packet]
    merged = accepted['serialized_boundaries'] if 'serialized_boundaries' in accepted else None
    if not entries and not merged:
        return None
    payload = {'batch': accepted['batch_id'], 'commit': accepted['commit'], 'packets': entries,
               **({'merged': merged} if merged else {})}
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        encoded = json.dumps(payload)
        if db.execute('SELECT 1 FROM history WHERE kind=? AND payload=?', (PUBLISHED, encoded)).fetchone():
            return None
        staging.record(db, PUBLISHED, payload)
    return payload
