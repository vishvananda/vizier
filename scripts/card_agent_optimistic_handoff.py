"""Read-only acceptance proof for a retained optimistic handoff; never publish."""

from contextlib import closing
import copy
import json
from pathlib import Path
import re
import sqlite3

import card_agent_baseline as baseline
import card_agent_class_review as class_review
import card_agent_contract as contract
import card_agent_foundation_review as foundation_review
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_reports as reports
import card_agent_review as review
import card_agent_serialized_admission as serialized
from card_agent_profiles import trusted_role_execution


CONTRACT = 'card-optimistic-acceptance-proof-v1'
# A whole-backlog batch's manifest and the history rows that carry it (a seal receipt, a failed validation) hold
# every packet's job and candidate; 4 MiB held sixteen.
MAX_JSON_BYTES = 32 * 1024 * 1024


class ProposalRefused(ValueError):
    """The consolidated proposal or its report fails a check the integrator can repair in its tree.

    The coordinator returns such a batch to its integrator with this message as feedback instead of
    blocking it (`card_agent_optimistic_integrator.step_publish`). Every other refusal here concerns
    frozen candidates, retained evidence or history, which no change to the tree repairs.
    """


def batch_bases(manifest):
    """The bases a frozen batch declares: one, or one per distinct candidate base."""
    bases = [manifest['base']] if 'base' in manifest else manifest.get('bases')
    if (not isinstance(bases, list) or not bases or bases != sorted(set(bases))
            or ('bases' in manifest and ('base' in manifest or len(bases) < 2))
            or set(bases) != {packet['candidate']['base_commit'] for packet in manifest['packets']}):
        raise ValueError('batch manifest does not declare exactly its candidates\' bases')
    return bases

def decoded(encoded):
    if not isinstance(encoded, str) or len(encoded.encode()) > MAX_JSON_BYTES:
        raise ValueError('handoff JSON exceeds its evidence bound')
    return json.loads(encoded)


def retained(value):
    if reports.describe(Path(value['path'])) != value:
        raise ValueError('retained evidence digest changed')


def event(history, kind, identity, expected, after=0):
    matches = [number for number, name, value in history
               if number > after and name == kind
               and value.get('id', value.get('batch', value.get('job_id'))) == identity
               and all(value.get(key) == item for key, item in expected.items())]
    if not matches:
        raise ValueError('missing immutable history evidence: ' + kind)
    return min(matches)


def implementation_retained(history, identity, digest, after=0):
    """Locate the checked route that retained the packet review seed.

    An editor retains it, or hands its draft to review. A review successor has
    no editor: `supersede` checked the failed review's draft as the successor's
    candidate and recorded its digest in the same transaction as the admission,
    directly before it. Batch 6c5e3c03 blocked on 2026-09-21 because
    drk-cap-be755307-v2, the first such successor to be reviewed, had neither
    editor event.
    """
    matches = [number for number, kind, value in history
               if number > after and value.get('job_id') == identity
               and value.get('verification') == 'unverified'
               and ((kind == 'candidate-retained' and value.get('digest') == digest)
                    or (kind == 'editor-escalated-to-review'
                        and value.get('candidate_digest') == digest))]
    matches += [number for number, kind, value in history
                if after and number == after - 1 and kind == 'packet-superseded'
                and value.get('successor') == identity and value.get('candidate_digest') == digest
                and isinstance(value.get('review_base'), str)]
    if not matches:
        raise ValueError(
            'missing immutable history evidence: '
            'candidate-retained, editor-escalated-to-review or a review packet-superseded')
    return min(matches)


def packet_proof(db, history, packet, manifest, repo, proposal, settled=False):
    """Verify one frozen candidate, its review and its lineage; `proposal` None skips only its ancestry.

    The integrator's in-turn checks call this with no proposal (`candidate_proofs`): the report check
    already requires every candidate in HEAD.
    """
    job, candidate = packet['job'], packet['candidate']
    if job['dependencies'] and not job['path_grant'].get('roots'):
        raise ValueError('handoff cannot admit unresolved dependencies')
    contract.parse_job(job)
    row = db.execute('SELECT * FROM packets WHERE id=?', (job['job_id'],)).fetchone()
    if (not row or row['status'] != ('released' if settled else 'consolidating') or decoded(row['job']) != job
            or row['digest'] != staging.digest(job) or decoded(row['candidate']) != candidate
            or candidate['base_commit'] not in batch_bases(manifest)
            or candidate['job_id'] != job['job_id']
            or candidate['base_commit'] != staging.review_base(db, job['job_id'], job)):
        raise ValueError('candidate assignment differs from its frozen original')
    admitted = event(history, 'admitted', job['job_id'], {'job_digest': staging.digest(job)})
    reviewed = [(number, value) for number, kind, value in history
                if number > admitted and kind == 'packet-reviewed'
                and value.get('job_id') == job['job_id']
                and value.get('reviewed_digest') == staging.digest(candidate)]
    if len(reviewed) != 1:
        raise ValueError('candidate lacks one exact packet review')
    reviewed_at, review_event = reviewed[0]
    retained_at = implementation_retained(
        history, job['job_id'], review_event.get('implementation_digest'), admitted)
    started = event(history, 'packet-review-started', job['job_id'],
                    {'implementation_digest': review_event.get('implementation_digest')}, retained_at)
    if not started < reviewed_at:
        raise ValueError('packet review history order changed')
    packet_review = review_event.get('review')
    template = class_review.applies(job)
    native = isinstance(packet_review, dict) and class_review.trusted_execution(packet_review.get('execution'))
    if native and not template:
        raise ValueError('native template review evidence names a packet without template_generation')
    # A foundation-role packet's review ran no model because its editor was that role; nothing else may say so.
    unmodelled = (isinstance(packet_review, dict)
                  and foundation_review.trusted_execution(packet_review.get('execution')))
    if unmodelled and not foundation_review.applies(job):
        raise ValueError('no-model foundation review evidence names a packet its foundation role did not edit')
    if (not isinstance(packet_review, dict)
            or packet_review.get('contract') != 'card-packet-review-v1'
            or packet_review.get('job_id') != job['job_id']
            or packet_review.get('implementation_digest') != review_event['implementation_digest']
            or packet_review.get('reviewed_digest') != review_event['reviewed_digest']
            or packet_review.get('result', {}).get('decision') != 'completed'
            or not (native or unmodelled
                    or trusted_role_execution('opus-packet-review', packet_review.get('execution')))):
        raise ValueError('packet review receipt is incomplete or uses the wrong role')
    if native and next(value for number, _, value in history if number == started).get('mode') != 'native':
        raise ValueError('native template review evidence lacks its native review start')
    if unmodelled and next(value for number, _, value in history if number == started).get('reason') != \
            foundation_review.REASON:
        raise ValueError('no-model foundation review evidence lacks its no-model review start')
    bundle = reports.describe(Path(candidate['bundle']))
    if bundle['sha256'] != candidate['bundle_sha256']:
        raise ValueError('candidate bundle digest changed')
    staging.git(repo, 'bundle', 'verify', candidate['bundle'])
    if candidate['commit'] not in [line.split()[0] for line in
                                  staging.git(repo, 'bundle', 'list-heads', candidate['bundle']).splitlines()]:
        raise ValueError('candidate bundle does not advertise its exact commit')
    if baseline.commit(repo, candidate['commit']) != candidate['tree']:
        raise ValueError('candidate tree changed')
    baseline.ancestor(repo, job['base_ref'], candidate['base_commit'])
    baseline.ancestor(repo, candidate['base_commit'], candidate['commit'])
    if proposal is not None:
        baseline.ancestor(repo, candidate['commit'], proposal)
    changed = set(staging.git(repo, 'diff', '--name-only', candidate['base_commit'], candidate['commit']).splitlines())
    grant = job['path_grant']
    if (not changed or not all(contract.grant_allows(grant, path) for path in changed)
            or not set(grant['required']) <= changed or len(changed) > grant['max_changed_files']):
        raise ValueError('candidate violates its original path grant')
    # A format the job never claimed is a foundation's to change, whatever the review accepted; the editor's
    # check and audit apply the same rule, so this refuses only a candidate that reached the batch around them,
    # and only under a review that saw the rule (`boundary_proof`).
    # An open-authority foundation claims the boundaries its diff changed (`serialized.open_authority`), under a
    # review from that rule's runtime on; an earlier review is held to the claims it was reviewed under.
    held = held_boundaries(db, job, changed, started)
    grandfathered = boundary_proof(db, job, candidate, changed, packet_review, started, held)
    moved = obligations_proof(db, job, candidate, changed, repo, started, held)
    opened = sorted(set(held) - set(serialized.claims(job)))
    # Any template packet, whoever reviewed it, must carry exactly its assigned outputs; a native
    # review's whole verdict is repeated here from Git rather than trusted from its record.
    if template:
        class_review.check_descriptor(repo, job, candidate['commit'])
    if native:
        class_review.require_review(repo, job, candidate, packet_review)
    if unmodelled:
        foundation_review.require_review(repo, job, candidate, packet_review)
    if unmodelled and proposal is not None:
        # Its families' templates are held to the current rules on the consolidated proposal, which is what
        # publishes, whatever the review's own rules asked of the candidate. The turn's report check runs the
        # same committed_templates on HEAD (card_agent_optimistic_proposal.check), and a refusal here is the
        # integrator's to repair in the tree.
        import card_agent_foundation_template as foundation_template
        try:
            foundation_template.committed_templates(repo, proposal, job)
        except ValueError as error:
            raise ProposalRefused(f"handoff proposal lacks {job['job_id']}'s class template: {error}") from error
    for card in job['cards']:
        owner = db.execute('SELECT packet FROM reservations WHERE key=?', ('oracle:' + card['oracle_id'],)).fetchone()
        if not settled and (not owner or owner[0] != job['job_id']):
            raise ValueError('candidate lost its staging Oracle reservation')
    return {'job_id': job['job_id'], 'job_digest': staging.digest(job),
            'candidate_digest': staging.digest(candidate), 'commit': candidate['commit'],
            'tree': candidate['tree'], 'bundle': bundle,
            'packet_review_digest': staging.digest(packet_review),
            **({GRANDFATHERED: grandfathered} if grandfathered else {}),
            **({MOVED: moved} if moved else {}),
            **({OPENED: opened} if opened else {})}


# The lineage key under which a frozen candidate's moved versions and migration records are returned.
MOVED = 'serialized_boundaries'
# The lineage key under which an open-authority foundation's boundaries claimed by its diff are returned.
OPENED = 'boundaries_opened'


def obligations_proof(db, job, candidate, changed, repo, started, held):
    """Hold a frozen candidate to the obligations of the boundaries it is held to (`held_boundaries`).

    Only under a review that started at or after the obligations' runtime (`OBLIGATIONS_SINCE`), as the diff
    rule is grandfathered: the two September snapshot-codec packets were reviewed before either. Returns the
    moved versions and their migration records for the lineage, or None when nothing moved.
    """
    if not obligations_hold(db, started):
        return None
    proof = serialized.require_obligations(
        changed, job, serialized.TreeReader(repo, candidate['base_commit'], candidate['commit']), held)
    return serialized.summary(job, proof, held)


def held_boundaries(db, job, changed, started):
    """The boundaries a frozen candidate answers for: its `effective` set under a review from open authority's
    runtime on (`OPEN_AUTHORITY_SINCE`), else the claims it was reviewed under. A review from before the
    integrator took the cardpack versions back (`INTEGRATOR_VERSIONED_SINCE`) keeps the set open authority then
    opened, artifact-codec included."""
    if not since(db, started, serialized.OPEN_AUTHORITY_SINCE):
        return serialized.claims(job)
    if since(db, started, serialized.INTEGRATOR_VERSIONED_SINCE):
        return serialized.effective(job, changed)
    return serialized.effective(job, changed, integrator_versioned=frozenset())


def obligations_hold(db, event_id):
    """Whether history row `event_id` was recorded at or after the obligations' runtime (`OBLIGATIONS_SINCE`)."""
    return since(db, event_id, serialized.OBLIGATIONS_SINCE)


def since(db, event_id, moment):
    """Whether history row `event_id` was recorded at or after `moment`."""
    row = db.execute('SELECT at FROM history WHERE id=?', (event_id,)).fetchone()
    return bool(row) and isinstance(row[0], (int, float)) and row[0] >= moment


def merged_claims(manifest, lineage):
    """What the merged tree is held to: the union of the packets' claims, and the excused grandfathered paths.

    A grandfathered candidate (`boundary_proof`) shipped boundary changes under a review from before the rule;
    its boundaries join the union and its paths are excused from the diff. An open-authority foundation's
    boundaries claimed by its diff (`OPENED`) join the union too.
    """
    excused = [packet[GRANDFATHERED] for packet in lineage if GRANDFATHERED in packet]
    return {'boundaries': sorted({boundary for packet in manifest['packets']
                                  for boundary in serialized.claims(packet['job'])}
                                 | {boundary for entry in excused for boundary in entry['boundaries']}
                                 | {boundary for packet in lineage for boundary in packet.get(OPENED, ())}),
            'excused_paths': sorted({path for entry in excused for path in entry['paths']})}


def merged_obligations(target, claims, changed, read):
    """Hold a diff from the batch target to the batch's claims (`merged_claims`) and to the boundaries it opens
    beyond them (`serialized.integrator_opened`); a ValueError is the refusal. Returns the obligations' proof
    with those boundaries under `opened`.

    The handoff applies it to the proposal (`merged_proof`) and the integrator's narrow check to its tree
    (`card_agent_integrator_preflight.boundary_findings`), both through this one function. Until 2026-10-21 a
    boundary no packet claimed was refused here and the integrator removed the change; now it may make it,
    held to the rules a claiming packet is held to: each version its row names moves by exactly one, every
    move has one appended migration record, protos stay additive and no other version moves.
    """
    changed = sorted(set(changed) - set(claims['excused_paths']))
    opened = serialized.integrator_opened(changed, claims['boundaries'], read)
    held = sorted(set(claims['boundaries']) | set(opened))
    job = {'job_id': target[:12], 'claims': {'serialized_boundaries': held}, 'cards': []}
    return {**serialized.require_obligations(changed, job, read, merged=True), 'opened': opened}


MERGED_REFUSED = 'handoff proposal breaks the serialized admission rules of a boundary it changes: '
# The merged entry's key for the boundaries the integrator opened beyond its packets' claims (`merged_proof`).
INTEGRATOR_OPENED = 'integrator_opened'


def merged_proof(db, manifest, repo, proposal, lineage, frozen):
    """Hold the consolidated proposal to the obligations of every boundary it changes, on the diff from the target.

    The packets' candidates each passed the diff rule and the obligations; this is the integrator's own work.
    On 2026-09-26 an integrator moved both public wire versions to 42 inside a card batch to absorb an
    undeclared hybrid-mana change; that move would still be refused, since a batch moves a version by one.
    Paths and boundaries a grandfathered candidate shipped are excused. The returned entry names the packets'
    claims (`boundaries`) and, under `integrator_opened`, the boundaries the integrator opened beyond them, so
    the accepted handoff, the publication binding that embeds it and the `serialized-boundary-published` row
    (`serialized.record_published`) all carry them. A refusal is the integrator's to repair in its tree
    (`ProposalRefused`). Only for a batch frozen at or after the obligations' runtime, so settled batches keep
    verifying.
    """
    if not obligations_hold(db, frozen):
        return None
    claims = merged_claims(manifest, lineage)
    changed = staging.git(repo, 'diff', '--name-only', manifest['target'], proposal).splitlines()
    try:
        proof = merged_obligations(manifest['target'], claims, changed,
                                   serialized.TreeReader(repo, manifest['target'], proposal))
    except ValueError as error:
        raise ProposalRefused(MERGED_REFUSED + str(error)) from error
    if not proof['moved'] and not proof['opened']:
        return None
    return {'boundaries': claims['boundaries'], 'moved': proof['moved'], 'migrations': proof['migrations'],
            **({INTEGRATOR_OPENED: proof['opened']} if proof['opened'] else {})}


# The lineage key, and the history kind, under which a frozen candidate's undeclared boundary changes are recorded
# when its review predates the serialized-boundary rule (`card_agent_contract.BOUNDARY_RULE_SINCE`).
GRANDFATHERED = 'boundary_grandfathered'
GRANDFATHERED_KIND = 'boundary-grandfathered'


def boundary_proof(db, job, candidate, changed, packet_review, started, held):
    """Apply the serialized-boundary rule to a frozen candidate under the rules its packet review saw.

    Runtime a79300327d (2026-09-26 19:31 UTC) began refusing a candidate whose diff changes serialized-boundary
    paths its job does not claim, and batch 6c2813f2 froze corpus-cap-9e346f8e, reviewed before the rule under
    `serialized_boundaries: []`, so the handoff refused what nothing in the review could have seen. This is
    the treatment 7e8dc8a0ab gave the composition rule: a review records that it applied the rule
    (`boundary_check`), and the handoff refuses only under a review that did, or one that started after the
    rule's runtime and so had to. A review from before the rule is grandfathered: the undeclared paths and
    their boundaries are returned for the lineage and the `boundary-grandfathered` history row
    (`record_grandfathered`), so the operator can see which pre-rule candidates shipped boundary changes.
    """
    undeclared = contract.undeclared_boundary_paths(changed, held)
    if not undeclared:
        return None
    if packet_review.get(contract.BOUNDARY_CHECK) is True:
        contract.require_declared_boundaries(changed, job)
    row = db.execute('SELECT at FROM history WHERE id=?', (started,)).fetchone()
    started_at = row[0] if row else None
    if not isinstance(started_at, (int, float)) or started_at >= contract.BOUNDARY_RULE_SINCE:
        try:
            contract.require_declared_boundaries(changed, job)
        except ValueError as error:
            raise ValueError(
                f'{error}\nThe packet review started at {started_at} '
                f'(the serialized-boundary rule holds from {contract.BOUNDARY_RULE_SINCE}, runtime a79300327d) '
                f'yet its record carries no {contract.BOUNDARY_CHECK}: a review under that runtime records the '
                'check it applied') from error
    return {'job_id': job['job_id'], 'commit': candidate['commit'], 'review_started_at': started_at,
            'paths': {path: list(owners) for path, owners in undeclared.items()},
            'boundaries': sorted({boundary for owners in undeclared.values() for boundary in owners})}


def record_grandfathered(database, accepted):
    """Write one `boundary-grandfathered` history row per grandfathered candidate in an accepted handoff, once.

    The proof itself is read-only and repeated (integration, publication, settlement), so the writable step
    that acts on its acceptance records the rows, and a row already written for the same facts is kept.
    """
    entries = [packet[GRANDFATHERED] for packet in accepted['candidate_lineage'] if GRANDFATHERED in packet]
    if not entries:
        return []
    written = []
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        for entry in entries:
            payload = {'batch': accepted['batch_id'], **entry}
            encoded = json.dumps(payload)
            if db.execute('SELECT 1 FROM history WHERE kind=? AND payload=?',
                          (GRANDFATHERED_KIND, encoded)).fetchone():
                continue
            staging.record(db, GRANDFATHERED_KIND, payload)
            written.append(payload)
    return written


def proposal_proof(receipt, manifest, repo):
    proposal = receipt['proposal_commit']
    tree = baseline.commit(repo, proposal)
    baseline.ancestor(repo, manifest['target'], proposal)
    report = receipt['review']
    if (report.get('target') != proposal or report.get('manifest_digest') != staging.digest(manifest)
            or report.get('obligations') != manifest['obligations']
            or report.get('remaining_duplication') != []):
        raise ValueError('consolidation report changed its original obligations')
    resolutions = report.get('resolutions', {})
    if (set(resolutions) != set(manifest['overlaps'])
            or any(not isinstance(v, str) or not v.strip() for v in resolutions.values())):
        raise ValueError('consolidation overlap resolutions are incomplete')
    from card_agent_optimistic_scope import report_scope
    report_scope(manifest, report, repo, proposal)
    if 'scope' in receipt and receipt['scope'] != staging.review_scope(
            staging.git(repo, 'diff', '--name-only', manifest['target'], proposal).splitlines()):
        raise ValueError('consolidation review scope differs from its proposal')
    original = copy.deepcopy(receipt)
    for key in ('independent_review', 'validation', 'normalization', 'proposal_commit', 'vocabulary',
                'characterization', 'preflight_adoption'):
        original.pop(key, None)
    original.update(commit=proposal, tree=tree, status='requires-combined-validation')
    return original


def validation_proof(receipt, repo):
    previous = receipt.get('preflight_adoption', {}).get('normalization_base', receipt['proposal_commit'])
    normalization = receipt['normalization']
    # The stages the executor runs for this manifest from the tree it began on: three, or four on the fallback
    # path, whose bench board refresh follows the full publication command.
    execution.require_normalization(normalization, receipt['manifest'], repo, previous)
    for step in normalization:
        retained(step['log'])
        baseline.commit(repo, step['commit'])
        baseline.ancestor(repo, previous, step['commit'])
        previous = step['commit']
    if previous != receipt['commit']:
        raise ValueError('normalization does not end at the reviewed commit')
    validation = receipt['validation']
    if (validation['commit'], validation['tree']) != (receipt['commit'], receipt['tree']):
        raise ValueError('validation is stale for the final tree')
    import card_agent_packet_union as union
    checks = union.require_validation(validation, receipt['manifest'], repo, receipt['commit'], receipt['tree'])
    for check in checks:
        retained(check['log'])
    retained(validation['gate'])
    if reports.gate_report(checks[-1]['command'], required=True) != validation['gate']:
        raise ValueError('validation gate is not the retained production command')
    proof = baseline.gate_proof(repo, receipt['commit'], Path(validation['gate']['path']),
                                base=receipt['manifest']['target'])
    if proof != validation['gate_proof'] or proof['tested_commit'] != receipt['commit']:
        raise ValueError('gate must test the exact final commit')
    return proof


def review_proof(history, batch, validated, independent, after, finished):
    starts = [value for number, kind, value in history
              if after < number < finished and kind == 'independent-review-started'
              and value.get('batch') == batch]
    if not starts or starts[-1].get('receipt') != validated:
        raise ValueError('independent review lost its exact pending attempt')
    start = starts[-1]
    expected = execution.review_job(validated)
    job = independent['job']
    if start.get('mode') == 'remote':
        if (not re.fullmatch(re.escape(expected['job_id']) + r'-remote-[0-9a-f]{12}', job['job_id'])
                or start.get('job') != job or start.get('job_digest') != review.digest(job)):
            raise ValueError('remote review differs from its exact pending attempt')
        expected['job_id'] = job['job_id']
    if job != expected:
        raise ValueError('independent review does not bind the generated review job')
    review.gate(job, independent['receipt'], validated['commit'], validated['tree'])


# A batch of up to staging.MAX_BATCH_PACKETS packets names each one's admission, editor, review, retry and
# supersession rows; 10,000 bounded a batch of sixteen.
MAX_HISTORY_ROWS = 200000


def scoped_history(db, batch, jobs):
    """The history rows that name this batch or one of its packets, in order.

    Every lookup the proof makes keys on the batch id or a packet's job id
    (a supersession names its successor), so these rows are a superset of
    every match and each lookup answers as it would over the whole history.
    The bound is on this batch's own lineage; reading the whole history hit
    it on 2026-09-24, once the staging database passed 10,000 events.
    """
    names = [json.dumps(value) for value in [batch, *(job['job_id'] for job in jobs)]]
    where = ' OR '.join('instr(payload, ?) > 0' for _ in names)
    rows = db.execute(f'SELECT id,kind,payload FROM history WHERE {where} ORDER BY id LIMIT ?',
                      (*names, MAX_HISTORY_ROWS + 1)).fetchall()
    if len(rows) > MAX_HISTORY_ROWS:
        raise ValueError('handoff history exceeds bounded verification capacity')
    return [(r['id'], r['kind'], decoded(r['payload'])) for r in rows]


def manifest_proof(manifest):
    """The frozen manifest's packets, obligations and overlaps as this tooling computes them; its jobs."""
    batch_bases(manifest)
    packets = manifest['packets']
    jobs = [p['job'] for p in packets]
    oracles = [c['oracle_id'] for j in jobs for c in j['cards']]
    if (not 1 <= len(packets) <= staging.MAX_BATCH_PACKETS or len({j['job_id'] for j in jobs}) != len(jobs)
            or len(oracles) != len(set(oracles))
            or manifest['overlaps'] != staging.overlap(jobs)
            or manifest['obligations'] != {j['job_id']: j['evidence'] for j in jobs}):
        raise ValueError('frozen candidate obligations or overlap manifest changed')
    return jobs


def integration_proofs(db, batch, manifest, repo):
    """The handoff's checks of a batch under integration: ([(job id, refusal or None)], merged-tree claims).

    Every input is fixed once the batch is frozen (the manifest, the candidates' commits and bundles, their
    review history and the runner's retained certification) except this tooling, so the integrator's turn
    runs the same `packet_proof` the handoff runs after it (`card_agent_integrator_preflight.context`).
    Batch edd316af (2026-09-25) passed every in-turn check and then failed the handoff three times on the
    enters-gain-life foundation candidate's review, which nothing in the turn had run. The claims are what
    `merged_proof` will hold the proposal to (`merged_claims`, over the candidates that prove), or None for
    a batch frozen before the obligations' runtime.
    """
    jobs = manifest_proof(manifest)
    history = scoped_history(db, batch, jobs)
    found, lineage = [], []
    for packet in manifest['packets']:
        try:
            lineage.append(packet_proof(db, history, packet, manifest, repo, None))
        except (ValueError, KeyError, TypeError, OSError) as error:
            found.append((packet['job']['job_id'], str(error) or type(error).__name__))
        else:
            found.append((packet['job']['job_id'], None))
    frozen = event(history, 'batch-frozen', batch, {'manifest_digest': staging.digest(manifest)})
    return found, merged_claims(manifest, lineage) if obligations_hold(db, frozen) else None


def candidate_proofs(db, batch, manifest, repo):
    """[(job id, refusal or None)] for the handoff's checks of each frozen candidate (`integration_proofs`)."""
    return integration_proofs(db, batch, manifest, repo)[0]


def proof(database, batch, repo, expected_main):
    """Verify immutable evidence without connecting to a writable coordinator."""
    path = Path(database).resolve()
    with closing(sqlite3.connect(path.as_uri() + '?mode=ro', uri=True)) as db:
        db.row_factory = sqlite3.Row
        db.execute('PRAGMA query_only=ON')
        db.execute('BEGIN')
        if db.execute("SELECT 1 FROM sqlite_master WHERE name='jobs'").fetchone():
            raise ValueError('handoff requires the isolated staging database')
        cfg = staging.config(db)
        if Path(cfg['repo']).resolve() != Path(repo).resolve():
            raise ValueError('handoff repository differs from staging authority')
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if not row or row['status'] not in {'validated-handoff', 'settled'}:
            raise ValueError('batch has no validated handoff')
        receipt, manifest = decoded(row['receipt']), decoded(row['manifest'])
        if (receipt.get('contract') != 'card-consolidation-proposal-v1'
                or receipt.get('status') != 'validated-consolidation' or receipt.get('publishable') is not False
                or receipt.get('batch_id') != batch or receipt.get('manifest') != manifest
                or staging.digest(manifest)[:24] != batch
                or manifest.get('policy') != staging.POLICY):
            raise ValueError('handoff differs from its frozen manifest')
        baseline.commit(repo, expected_main)
        if manifest['target'] != expected_main:
            raise ValueError('expected main moved; reconciliation and revalidation are required')
        for base in batch_bases(manifest):
            baseline.ancestor(repo, base, expected_main)
        if baseline.commit(repo, receipt['commit']) != receipt['tree']:
            raise ValueError('handoff final tree changed')
        packets = manifest['packets']
        jobs = manifest_proof(manifest)
        history = scoped_history(db, batch, jobs)
        from card_agent_optimistic_retarget import require_history, require_proposal
        require_history(db, manifest)
        try:
            original = proposal_proof(receipt, manifest, repo)
        except ValueError as error:
            raise ProposalRefused(str(error)) from error
        require_proposal(db,manifest,repo,original['commit'])
        settled = row['status'] == 'settled'
        lineage = [packet_proof(db, history, p, manifest, repo, original['commit'], settled) for p in packets]
        frozen = event(history, 'batch-frozen', batch, {'manifest_digest': staging.digest(manifest)})
        merged = merged_proof(db, manifest, repo, original['commit'], lineage, frozen)
        sealed = event(history, 'consolidation-sealed', batch, {'receipt_digest': staging.digest(original)}, frozen)
        passed = event(history, 'combined-validation-passed', batch,
                       {'receipt_digest': staging.digest(receipt)}, sealed)
        gate = validation_proof(receipt, repo)
        if 'preflight_adoption' in receipt:
            from card_agent_preflight_adoption import require_history as require_adoption
            require_adoption(db, receipt, repo)
        if 'vocabulary' in receipt:
            from card_agent_optimistic_vocabulary_refresh import verify
            verify(database,batch,receipt,repo)
        accepted = {'contract': CONTRACT, 'batch_id': batch, 'expected_main': expected_main,
                'commit': receipt['commit'], 'tree': receipt['tree'], 'publishable': False,
                'status': 'accepted-handoff', 'manifest_digest': staging.digest(manifest),
                'receipt_digest': staging.digest(receipt), 'candidate_lineage': lineage,
                'gate_proof': gate,
                'packet_review_digest': staging.digest(
                    [packet['packet_review_digest'] for packet in lineage]),
                **({MOVED: merged} if merged else {})}
        if settled:
            settlement_proof(database, history, batch, accepted, passed)
        return accepted


def settlement_proof(database, history, batch, accepted, after):
    """Released reservations are justified only by the exact durable delivery."""
    import card_agent_optimistic_publication as publication
    import card_agent_publish as publisher
    entries = [(number, value) for number, kind, value in history
               if kind == 'batch-settled' and value.get('batch') == batch]
    if len(entries) != 1 or entries[0][0] <= after:
        raise ValueError('settled handoff lacks unique publication settlement history')
    number, saved = entries[0]
    retained(saved['publication'])
    value = saved['binding']
    expected = {'contract': publication.CONTRACT, 'batch_id': batch,
                'delivery_commit': accepted['commit'], 'delivery_tree': accepted['tree'],
                'publication_base': accepted['expected_main'], 'handoff': accepted}
    if (value.get('database') != str(Path(database).resolve()) or value.get('proof') != expected
            or value.get('expected_main') != accepted['expected_main'] or value.get('branch') != publisher.BRANCH
            or saved.get('next_base') != accepted['commit']
            or saved.get('packets') != [p['job_id'] for p in accepted['candidate_lineage']]):
        raise ValueError('settlement differs from its exact handoff')
    receipt = publication.verify_bound_receipt(value, saved['ledger'])
    _, path = publisher.paths(Path(saved['ledger']), value)
    if receipt is None or reports.describe(path) != saved['publication']:
        raise ValueError('settlement lacks durable publication evidence')
    completed = event(history, 'publication-completed', batch,
                      {'digest': saved['publication']['sha256'], 'binding_digest': publisher.digest(value)}, after)
    if completed >= number:
        raise ValueError('settlement must follow durable publication completion')
