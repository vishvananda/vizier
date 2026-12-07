"""Non-authorizing current-base investigation proposals; no inherited grants."""

import copy
import re
import sys
from types import ModuleType

import card_agent_contract as card
import card_agent_foundation_authority as foundation
import card_agent_profiles as profiles
import card_agent_supervisor_contract as supervisor
import card_agent_workset_routing as routing
from card_agent_review import bounded_text, digest

CONTRACT = 'card-optimistic-reassessment-plan-v1'
RESULT = 'card-optimistic-reassessment-result-v1'
AUTHORITY = foundation.authority(supervisor.AUTHORITY)
NO_AUTHORITY = {'model_start': False, 'admission': False, 'claim_release': False,
                'candidate_acceptance': False, 'budget_reset': False}


def checksum(value):
    return digest({k: v for k, v in value.items() if k != 'plan_digest'})


def seed(plan, oracles):
    """Build an identity/evidence template, never an admitted parsed assignment."""
    from card_agent_optimistic_intake import packets
    chosen = [copy.deepcopy(c) for c in plan['cards'] if c['oracle_id'] in oracles]
    if len(chosen) != len(oracles) or len({c['source']['set'] for c in chosen}) != 1:
        raise ValueError('proposal must select exact canonical identities from one set')
    code = chosen[0]['source']['set']
    return {'contract': card.JOB_CONTRACT, 'schema_version': 1,
        'job_id': 'reassessment-seed-' + digest(oracles)[:24], 'base_ref': plan['base'],
        'set_code': code, 'job_kind': 'parsed-consumer', 'route': 'A',
        'delivery_scope': 'card-local', 'cards': chosen, 'examples': [],
        'capability_id': 'reassessment.seed',
        'contract_spec': 'Non-authorizing canonical identity and evidence template; compilation is not asserted.',
        'claims': {'semantic': [], 'source_domains': ['reassessment.' + digest(oracles)[:24]],
                   'serialized_boundaries': []},
        'path_grant': packets.sources.coordinator.parsed_path_grant(code, chosen),
        'evidence': {k: [c['case_id'] for c in chosen] if k == 'set_cases' else [] for k in card.EVIDENCE_KEYS},
        'dependencies': []}


def parse_plan(plan):
    fields = {'contract', 'status', 'approval', 'transfer', 'base', 'tree', 'workflow_commit',
              'authority', 'permissions', 'source_scope', 'catalog_inputs', 'cards', 'plan_digest'}
    if (not isinstance(plan, dict) or set(plan) != fields or plan['contract'] != CONTRACT
            or plan['status'] != 'proposal-only' or plan['authority'] != AUTHORITY
            or plan['permissions'] != NO_AUTHORITY or plan['plan_digest'] != checksum(plan)):
        raise ValueError('reassessment requires the exact non-authorizing plan')
    ids = [c['oracle_id'] for c in plan['cards']]
    if (not 1 <= len(ids) <= 16 or ids != sorted(set(ids)) or ids != plan['transfer']['selection']['oracle_ids']
            or set(plan['catalog_inputs']['audit_status']) != set(ids)):
        raise ValueError('canonical reassessment identity coverage changed')
    approval = plan['approval']
    if (set(approval) != {'transfer_plan_digest', 'approved_by', 'reason', 'max_proposals'}
            or approval['transfer_plan_digest'] != plan['transfer']['plan_digest']
            or type(approval['max_proposals']) is not int or not 1 <= approval['max_proposals'] <= 4
            or any(not isinstance(approval[k], str) or not 1 <= len(approval[k].strip()) <= 2000
                   for k in ('approved_by', 'reason'))
            or any(not isinstance(plan[k], str) or not re.fullmatch('[0-9a-f]{40}', plan[k])
                   for k in ('base', 'tree', 'workflow_commit'))
            or plan['tree'] != plan['catalog_inputs']['base_tree']
            or plan['transfer']['scope_digest'] != digest(plan['source_scope'])
            or plan['base'] != plan['source_scope']['destination']['config']['base']
            or plan['source_scope']['selection'] != plan['transfer']['selection']):
        raise ValueError('reassessment approval, current base or selected scope binding changed')
    return plan


def proposals(plan, result, repo):
    """Validate model content; receipt provenance and admission remain separate."""
    parse_plan(plan)
    if (not isinstance(result, dict) or set(result) != {'contract', 'plan_digest', 'decision', 'summary', 'proposals'}
            or result['contract'] != RESULT or result['plan_digest'] != plan['plan_digest']
            or result['decision'] not in {'planned', 'park', 'refused', 'partition-required'}):
        raise ValueError('result must bind the exact reassessment plan and decision')
    bounded_text(result['summary'], 'summary', 2000)
    if not result['summary'].strip():
        raise ValueError('reassessment decision requires a reason')
    if result['decision'] != 'planned':
        if result['proposals'] != []:
            raise ValueError('parked or partition-required result cannot grant assignments')
        return []
    entries = result['proposals']
    if not isinstance(entries, list) or not 1 <= len(entries) <= plan['approval']['max_proposals']:
        raise ValueError('proposal count exceeds the explicit bound')
    jobs, covered, serialized = [], set(), set()
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != {'oracle_ids', 'assignment', 'risk', 'compatibility'}:
            raise ValueError('proposal requires identities, assignment, risk and compatibility')
        ids = entry['oracle_ids']
        if (not isinstance(ids, list) or not 1 <= len(ids) <= 4 or any(not isinstance(v, str) for v in ids)
                or ids != sorted(set(ids)) or covered.intersection(ids)):
            raise ValueError('proposal identities must be unique, disjoint and bounded to four')
        original = seed(plan, ids)
        job = supervisor.proposed_job(original, entry['assignment'],
            'reassessment-edit-' + digest([plan['plan_digest'], ids])[:24], plan['base'],
            authority=AUTHORITY, compatibility=entry['compatibility'])
        if job['job_kind'] == 'parsed-consumer' and any(plan['catalog_inputs']['audit_status'][oid] != 'parsed' for oid in ids):
            raise ValueError('unsupported canonical audit requires compiler/foundation reassessment')
        paths = supervisor.require_assignment_paths(job, original, repo, plan['base'], authority=AUTHORITY)
        if (not set(original['path_grant']['exact']) <= paths or len(paths) > AUTHORITY['max_total_paths']
                or len(paths - set(original['path_grant']['exact'])) > AUTHORITY['max_added_paths']):
            raise ValueError('proposal drops canonical grants or exceeds the delegated path bound')
        if entry['risk'] is None:
            raise ValueError('reassessment requires an explicit production-owner risk assessment')
        job['execution_profile'] = routing.profile(job, AUTHORITY, entry['risk'])
        if job['execution_profile'] == profiles.LUNA_EDIT:
            # Risk routing still sends hazards to Astra; a typed foundation that needs none goes to Sol.
            job['execution_profile'] = profiles.editor_role(job['job_kind'])
        if foundation.requires_decision([job]) and not job['claims']['serialized_boundaries']:
            raise ValueError('foundation boundary edits require explicit serialized claims')
        foundation.validate(entry['compatibility'], [job])
        card.parse_job(job)
        boundaries = set(job['claims']['serialized_boundaries'])
        if serialized & boundaries:
            raise ValueError('shared serialized foundation requires one owner, not overlapping proposals')
        serialized.update(boundaries)
        covered.update(ids)
        jobs.append(job)
    if covered != set(plan['transfer']['selection']['oracle_ids']):
        raise ValueError('proposal must cover the complete selected lineage; no silent omission')
    return jobs


def _reassessment_component():
    policy = ModuleType("card_agent_optimistic_reassessment_reassessment")
    """Read-only retained investigation reassessment. No execution or admission API."""

    from contextlib import closing
    import copy
    import gzip
    import card_corpus
    import json
    from pathlib import Path

    import card_agent_optimistic as staging
    import card_agent_optimistic_frontier as frontier
    import card_agent_optimistic_intake as intake
    import card_agent_optimistic_transfer as transfer
    import card_agent_optimistic_transfer_plan as planning
    contract = sys.modules[__name__]


    def closure(db, chosen):
        """Close shared investigations and worksets transitively, including other sets."""
        cards, jobs = set(chosen), set()
        while True:
            before = (set(cards), set(jobs))
            encoded = json.dumps(sorted(cards))
            jobs.update(r[0] for r in db.execute("SELECT DISTINCT j.id FROM jobs j WHERE EXISTS "
                "(SELECT 1 FROM job_cards c WHERE c.job_id=j.id AND c.oracle_id IN (SELECT value FROM json_each(?))) "
                "OR EXISTS(SELECT 1 FROM json_each(j.job_json,'$.cards') c WHERE json_extract(c.value,'$.oracle_id') "
                "IN (SELECT value FROM json_each(?)))", (encoded, encoded)))
            for row in db.execute('SELECT source_id,review_job_id,implementation_job_id FROM card_worksets'):
                linked = set(row) - {None}
                if jobs & linked:
                    jobs.update(linked)
            encoded = json.dumps(sorted(jobs))
            cards.update(r[0] for r in db.execute("SELECT DISTINCT c.oracle_id FROM card_identities c WHERE "
                "c.implementation_status!='verified' AND (EXISTS(SELECT 1 FROM job_cards jc WHERE jc.oracle_id=c.oracle_id "
                "AND jc.job_id IN (SELECT value FROM json_each(?))) OR EXISTS(SELECT 1 FROM jobs j,"
                "json_each(j.job_json,'$.cards') item WHERE j.id IN (SELECT value FROM json_each(?)) "
                "AND json_extract(item.value,'$.oracle_id')=c.oracle_id))", (encoded, encoded)))
            if len(cards) > 256 or len(jobs) > 2048:
                raise ValueError('lineage closure exceeds inventory bound; checked partition required')
            if before == (cards, jobs):
                return {'oracle_ids': sorted(cards), 'lineage_jobs': sorted(jobs)}


    def approval(value, original):
        if (not isinstance(value, dict) or set(value) != {'transfer_plan_digest', 'approved_by', 'reason', 'max_proposals'}
                or value['transfer_plan_digest'] != original['plan_digest']
                or type(value['max_proposals']) is not int or not 1 <= value['max_proposals'] <= 4
                or any(not isinstance(value[k], str) or not 1 <= len(value[k].strip()) <= 2000
                       for k in ('approved_by', 'reason'))):
            raise ValueError('reassessment requires exact transfer plan, approver, reason and 1–4 proposal bound')


    def canonical(original):
        cfg = original['destination']['config']
        repo, snapshot, base = Path(cfg['repo']), Path(original['source']['snapshot']['path']), cfg['base']
        sets = original['source']['sets']
        chosen = set(original['selection']['oracle_ids'])
        inputs, _, verified = intake.packets.sources.catalog_pool(repo, base, snapshot, sets)
        if chosen & verified:
            raise ValueError('reassessment cannot reassign a card verified at the accepted base')
        sources = {code: {} for code in sets}
        with gzip.open(snapshot, 'rt', encoding='utf-8') as stream:
            for line in stream:
                row = json.loads(line)
                code = str(row.get('set', '')).upper()
                identity = card_corpus.printing_identity(row)
                if code in sources and row.get('lang') == 'en' and identity and identity[0] in chosen:
                    sources[code].setdefault(identity[0], {**row, 'oracle_id': identity[0], 'name': identity[1]})
        cards, statuses = {}, {}
        for code in sets:
            prefix = 'fixtures/cards/sets/' + code + '/'
            audit = json.loads(staging.git(repo, 'show', base + ':' + prefix + 'audit.json'))
            candidates = [json.loads(line) for line in staging.git(repo, 'show', base + ':' + prefix + 'candidates.jsonl').splitlines()]
            sources[code].update({r['oracle_id']: r for r in candidates if r['oracle_id'] in chosen})
            for row in audit['cards']:
                oid = row['oracle_id']
                if oid not in chosen:
                    continue
                if oid in cards:
                    raise ValueError('selected identity spans multiple catalogs; exact set selection required')
                cards[oid] = intake.packets.sources.coordinator.card_packet(code, row, sources[code][oid])
                statuses[oid] = row['status']
        if cards.keys() != chosen:
            raise ValueError('canonical source does not cover exact selected identities')
        # Keep selected catalog pins, not unrelated aggregate card lists or support digests.
        pins = {'base_tree': inputs['base_tree'], 'source_digest': inputs['source_digest'], 'audit_status': statuses,
                'catalog_files': {code: inputs['catalogs'][code]['files'] for code in sets}}
        return pins, [cards[key] for key in sorted(cards)]


    def plan(original, value):
        if (original.get('contract') != planning.CONTRACT or original.get('plan_digest') !=
                staging.digest({k: v for k, v in original.items() if k != 'plan_digest'})):
            raise ValueError('invalid retained transfer plan')
        approval(value, original)
        with closing(intake.readonly(Path(original['legacy']))) as db, \
                closing(intake.readonly(Path(original['destination']['database']))) as target:
            for connection in (db, target):
                connection.execute('PRAGMA query_only=ON')
                connection.execute('BEGIN')
            complete = closure(db, original['selection']['oracle_ids'])
            if (complete['oracle_ids'] != original['selection']['oracle_ids'] or len(complete['oracle_ids']) > 16
                    or len(complete['lineage_jobs']) > original['approval']['max_source_jobs']):
                return {'status': 'partition-required', 'transfer_plan_digest': original['plan_digest'],
                        'complete_selection': complete, 'permissions': dict(contract.NO_AUTHORITY),
                        'reason': 'Select the complete bounded lineage or obtain a checked partition; this report grants neither.'}
            selection = original['selection']['oracle_ids']
            inventory = frontier.plan(original['legacy'], original['source']['snapshot']['path'], original['source']['sets'],
                max_cards=original['source']['inventory_limit'], connection=db, oracle_ids=selection)
            fresh = planning.plan(original['legacy'], original['destination']['database'], original['source']['snapshot']['path'],
                original['source']['sets'], {**original['approval'], 'inventory_digest': inventory['evidence_digest']},
                inventory_limit=original['source']['inventory_limit'], connection=db, target_connection=target,
                frontier_oracles=selection)
            if transfer.scope(fresh) != transfer.scope(original) or complete['lineage_jobs'] != fresh['selection']['lineage_jobs']:
                raise ValueError('selected transfer scope changed; reassessment requires a new checked plan')
            if any(r['kind'] != 'new-disposition-required' for r in fresh['requirements']):
                raise ValueError('active ownership or unresolved source evidence blocks reassessment')
            transfer.source_jobs(db, fresh)
            inputs, cards = canonical(fresh)
            identities = {r['oracle_id']: r['name'] for r in fresh['evidence']['identities']}
            if any(identities[c['oracle_id']] != c['name'] for c in cards):
                raise ValueError('retained and canonical card identities differ')
            base = fresh['destination']['config']['base']
            result = {'contract': contract.CONTRACT, 'status': 'proposal-only', 'approval': value,
                'transfer': {'plan_digest': original['plan_digest'], 'selection': fresh['selection'],
                             'scope_digest': staging.digest(transfer.scope(fresh))},
                'base': base, 'tree': inputs['base_tree'],
                'workflow_commit': staging.git(Path(__file__).resolve().parent.parent, 'rev-parse', 'HEAD'),
                'authority': copy.deepcopy(contract.AUTHORITY), 'permissions': dict(contract.NO_AUTHORITY),
                'source_scope': transfer.scope(fresh), 'catalog_inputs': inputs, 'cards': cards}
            return contract.parse_plan({**result, 'plan_digest': contract.checksum(result)})


    def validate(original, prepared, result):
        """Recheck live read-only scope, then content. This is not a model receipt gate."""
        contract.parse_plan(prepared)
        if policy.plan(original, prepared['approval']) != prepared:
            raise ValueError('reassessment plan changed before result validation')
        jobs = contract.proposals(prepared, result, Path(original['destination']['config']['repo']))
        return {'status': 'proposal-validated' if jobs else result['decision'], 'plan_digest': prepared['plan_digest'],
                'result_digest': staging.digest(result), 'jobs': jobs, 'permissions': dict(contract.NO_AUTHORITY),
                'requires': ['authenticated exact-attempt Astra receipt and retained spend',
                             'checked disposition, new grants and dual-ledger admission',
                             'current-base validation, independent review and publication']}
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

REASSESSMENT = _reassessment_component()

def _receipt_component():
    policy = ModuleType("card_agent_optimistic_reassessment_receipt")
    """Trusted SSH transport bindings; model JSON is not process-stop evidence."""

    import json
    import hashlib
    import math
    import os
    from pathlib import Path
    import platform
    import re
    import subprocess

    import card_agent_optimistic as staging
    content = sys.modules[__name__]
    import card_agent_review as review
    import card_agent_review_evidence as evidence
    import card_agent_usage as usage
    from card_agent_profiles import trusted_role_execution
    from card_agent_process import inspect_group
    from card_agent_paths import ROOT

    CONTRACT = 'card-optimistic-reassessment-job-v1'
    POLICY = 'card-optimistic-reassessment-decision-v1'
    ATTESTATION = 'card-optimistic-reassessment-transport-v1'
    PROMPT_TEXT = ('Read the attached exact reassessment plan at its pinned base. Do not implement or access coordinator databases. '
              'Return only the card-optimistic-reassessment-result-v1 decision: contract, plan_digest, decision, summary, proposals. '
              'Planned proposals require exact oracle_ids, assignment, risk, compatibility; other decisions have no proposals. '
              'Use fresh canonical grants and the recorded delegated authority. Preserve historical spend and ownership. '
              'A proposal does not authorize admission. Park/refuse or request checked partition when the contract cannot be met.')
    PROMPT_SHA256 = hashlib.sha256(PROMPT_TEXT.encode()).hexdigest()


    def job(plan, attempt):
        content.parse_plan(plan)
        binding = {'base_commit': plan['base'], 'base_tree': plan['tree'],
                   'target_commit': plan['base'], 'target_tree': plan['tree']}
        cards = plan['cards']
        return review.parse_readonly_job({'contract': CONTRACT, 'job_id': 'reassessment-decision-' + attempt,
            'base_ref': plan['base'], 'execution_profile': 'astra-supervise', 'job_kind': 'supervisor',
            'subject': 'Reassess retained investigations at the accepted base',
            'scope': sorted({c['case_path'] for c in cards}),
            'questions': ['Propose complete current-base assignments with exact new grants, risk and compatibility, or park/refuse. '
                          'Return card-optimistic-reassessment-result-v1 with plan_digest, decision, summary, proposals. '
                          'Each proposal supplies oracle_ids, assignment, risk, compatibility. Do not implement or access coordinators.'],
            'evidence': [evidence.attachment('reassessment-plan', 'reassessment-plan.json', review.canonical_bytes(plan), binding)],
            'lineage_id': 'reassessment-' + plan['transfer']['plan_digest'][:24],
            'failure_fingerprint': plan['plan_digest']}, CONTRACT, 'astra-supervise', 'supervisor')


    def identity():
        """Called by the trusted executor wrapper before registering a model."""
        pid = os.getpid()
        started = subprocess.check_output(['ps', '-p', str(pid), '-o', 'lstart='], text=True, timeout=2).strip()
        value = {'host': platform.node(), 'platform': platform.system(), 'pid': pid, 'started': started,
                 'executor': staging.git(ROOT, 'rev-parse', 'HEAD')}
        check_identity(value)
        return value


    def check_identity(value):
        if (not isinstance(value, dict) or set(value) != {'host', 'platform', 'pid', 'started', 'executor'}
                or value['platform'] not in {'Darwin', 'Linux'} or type(value['pid']) is not int or value['pid'] <= 0
                or any(not isinstance(value[k], str) or not 1 <= len(value[k]) <= 200 for k in ('host', 'started'))
                or not isinstance(value['executor'], str) or not re.fullmatch('[0-9a-f]{40}', value['executor'])):
            raise ValueError('trusted decision runner requires exact host/process/executor identity')


    def telemetry(value):
        """Keep unknown spend unknown; reject private fields or invalid token totals."""
        if value is None:
            return None
        fields = {'contract', 'thread_id', 'source_sha256', 'source', 'price_version', 'price_source', 'basis',
                  'status', 'estimated_usd', 'unpriced_requests', 'models', *usage.TOKENS}
        if (not isinstance(value, dict) or set(value) != fields or value['contract'] != 'card-agent-usage-v1'
                or value['status'] not in {'recorded', 'partial', 'unavailable'} or usage.counts(value) is None
                or not isinstance(value['thread_id'], str) or not usage.THREAD.fullmatch(value['thread_id'])
                or not isinstance(value['source_sha256'], str) or not re.fullmatch('[0-9a-f]{64}', value['source_sha256'])
                or not usage.valid_source(value)
                or type(value['unpriced_requests']) is not int or value['unpriced_requests'] < 0
                or not isinstance(value['models'], list) or len(value['models']) > 32):
            raise ValueError('invalid sanitized decision usage receipt')
        cost = value['estimated_usd']
        if cost is not None and (type(cost) not in (int, float) or not math.isfinite(cost) or cost < 0):
            raise ValueError('invalid decision spend estimate')
        for entry in value['models']:
            if (not isinstance(entry, dict) or set(entry) != {'model', 'reasoning_effort', 'estimated_usd', 'requests', *usage.TOKENS}
                    or usage.counts(entry) is None
                    or type(entry['requests']) is not int or entry['requests'] < 0
                    or type(entry['estimated_usd']) not in (int, float) or not math.isfinite(entry['estimated_usd'])
                    or entry['estimated_usd'] < 0):
                raise ValueError('decision usage names another model or invalid counters')
        if not usage.trusted_models(value):
            raise ValueError('decision usage names another model or invalid counters')
        if len(review.canonical_bytes(value)) > 64000:
            raise ValueError('decision usage exceeds its bound')
        return value


    def attest(start, payload, observations, *, error=None):
        """Only the authenticated wrapper calls this after its observe_groups lifecycle.

        Recheck actual groups; caller-supplied `stopped` flags are ignored. This is
        trusted local evidence, not cryptographic remote OS attestation.
        """
        runner = policy.identity()
        groups = [policy.inspect_group(item['pgid']) for item in observations]
        return {'contract': ATTESTATION, 'attempt': start['attempt'], 'job_digest': start['job_digest'],
                'runner': runner, 'payload_digest': review.digest(payload),
                'token': start['reservation']['token'], 'owner': start['reservation']['owner'],
                # A failed model can still have a proven stopped owned lifecycle.
                'stopped': all(g['stopped'] for g in groups),
                'groups': groups, 'no_child_started': not groups}


    def check_attestation(start, runner, payload, proof, *, authenticated_host):
        check_identity(runner)
        if (not isinstance(proof, dict) or set(proof) != {'contract', 'attempt', 'job_digest', 'runner',
                'payload_digest', 'token', 'owner', 'stopped', 'groups', 'no_child_started'}
                or proof['contract'] != ATTESTATION or proof['attempt'] != start['attempt']
                or proof['job_digest'] != start['job_digest'] or proof['runner'] != runner
                or authenticated_host != runner['host'] or proof['payload_digest'] != review.digest(payload)
                or proof['token'] != start['reservation']['token'] or proof['owner'] != start['reservation']['owner']
                or type(proof['stopped']) is not bool or type(proof['no_child_started']) is not bool
                or not isinstance(proof['groups'], list) or len(proof['groups']) > 32
                or proof['no_child_started'] != (not proof['groups'])):
            raise ValueError('attestation differs from authenticated exact decision runner/attempt/payload')
        seen = set()
        for group in proof['groups']:
            if (not isinstance(group, dict) or set(group) != {'pgid', 'stopped', 'evidence'}
                    or type(group['pgid']) is not int or group['pgid'] <= 0 or group['pgid'] in seen
                    or type(group['stopped']) is not bool or not isinstance(group['evidence'], str)
                    or (proof['stopped'] and (not group['stopped'] or group['evidence'] != 'owned process-group census: no live members'))):
                raise ValueError('owned decision groups are not independently observed stopped')
            seen.add(group['pgid'])


    def check_receipt(start, plan, runner, value):
        if (not isinstance(value, dict) or set(value) != {'policy', 'job_digest', 'commit', 'tree', 'execution',
                'wall_seconds', 'prompt_sha256', 'workflow_commit', 'result'}
                or value['policy'] != POLICY or value['job_digest'] != start['job_digest']
                or value['commit'] != plan['base'] or value['tree'] != plan['tree']
                or value['workflow_commit'] != plan['workflow_commit'] or runner['executor'] != plan['workflow_commit']
                or type(value['wall_seconds']) not in (int, float) or not math.isfinite(value['wall_seconds'])
                or value['wall_seconds'] < 0 or value['prompt_sha256'] != PROMPT_SHA256):
            raise ValueError('decision receipt changed its policy/job/base/tree/executor')
        if not trusted_role_execution('astra-supervise', value['execution']):
            raise ValueError('decision receipt changed its reassessment lane contract')
        return True
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

RECEIPT = _receipt_component()
