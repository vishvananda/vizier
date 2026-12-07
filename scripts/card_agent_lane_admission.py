"""Admission policies for source, packet, empty, and settled lane transitions."""

from enum import Enum
from types import ModuleType


class AdmissionPolicy(str, Enum):
    SOURCE = "source"
    PACKET = "packet"
    EMPTY = "empty"
    SETTLED = "settled"


def _source_policy():
    policy = ModuleType("card_agent_lane_source_admission")
    """Append approved source inventory at one settled, published lane boundary.

    Git, snapshot and trusted delivery checks happen before the writer transaction.
    The transaction fences only this lane and its authority, then uses ordinary
    global ownership, card capacity and cohort reservations. No old rows are moved.
    """

    from contextlib import closing
    import gzip
    import hashlib
    import importlib
    import io
    import json
    from pathlib import Path
    import tarfile
    import tomllib

    import card_agent_contract as contract
    import card_agent_lane_adoption as adoption
    import card_corpus
    import card_agent_lane_continuation as continuation
    import card_agent_lane_publication as publication
    import card_agent_lanes as lanes
    import card_agent_store as store
    from card_agent_store import canonical_digest as digest
    from card_agent_publish import git
    from card_agent_workset_batch import card_capacity, lane_cohort

    CONTRACT = "card-lane-source-admission-v1"
    EVENT = "lane-sources-admitted"
    coordinator = importlib.import_module("card_agent_coordinator")
    inventory = importlib.import_module("card_agent_global")


    def _approval(value):
        if not isinstance(value, dict) or set(value) != {"sets", "max_cards", "job_ids", "approved_by", "reason"}:
            raise ValueError("source admission needs exact approved sets, packets, card bound and approver")
        for key in ("sets", "job_ids"):
            items = value[key]
            if (not isinstance(items, list) or not items or any(not isinstance(v, str) or not v for v in items)
                    or sorted(set(items)) != items):
                raise ValueError("approved sets and job IDs must be sorted and distinct")
        if any(contract.SET_CODE.fullmatch(code) is None for code in value["sets"]):
            raise ValueError("invalid approved set code")
        if type(value["max_cards"]) is not int or not 1 <= value["max_cards"] <= lanes.MAX_INFLIGHT_CARDS:
            raise ValueError("approval requires a bounded card allowance")
        for key in ("approved_by", "reason"):
            if not isinstance(value[key], str) or not 1 <= len(value[key].strip()) <= 2000:
                raise ValueError("source admission requires an explicit " + key)


    def _rows(db, query, args=()):
        return [dict(row) for row in db.execute(query, args)]


    def _boundary(db, lane_id, generation, authority, sets):
        boundary = published_boundary(db, lane_id, generation, authority)
        saved = boundary["lane"]
        # Retirement descendants deliberately retain their original source pins.
        from card_agent_lane_retirement import APPLIED
        if db.execute("SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=?",
                      (lane_id, APPLIED)).fetchone():
            raise ValueError("retirement lineage cannot change its retained source pins")
        if set(sets) & saved["source_digests"].keys() or any(db.execute(
                "SELECT 1 FROM set_inventory WHERE set_code=? UNION ALL SELECT 1 FROM card_sets WHERE set_code=? "
                "UNION ALL SELECT 1 FROM job_sets WHERE set_code=? LIMIT 1", (code, code, code)).fetchone() for code in sets):
            raise ValueError("source admission must be additive, not duplicate or previously attempted inventory")
        return boundary


    def published_boundary(db, lane_id, generation, authority):
        """The scoped DB compare-and-swap boundary shared by fresh admissions."""
        saved = lanes.require_lane(db, lane_id, generation, authority)
        continuation.settled(db, saved)
        parent = lanes._parent(db, authority)
        base = parent["current_base"]
        proof = publication._ready_proof(db, saved, saved["ready_build_id"])
        # Preserve this lane's own publication; a later genuinely published
        # catalog/card descendant can supply its next safe admission baseline.
        try:
            lanes.require_published_descendant(db, proof["delivery_commit"], base)
        except ValueError as error:
            raise ValueError("source admission requires this lane's exact current accepted delivery or a published descendant") from error
        lanes._accepted_base(db, parent, base)
        lanes._sources(db, saved["source_digests"])
        remaining = continuation.budget(db, authority)
        if not remaining["remaining_epochs"]:
            raise ValueError("parent cohort budget is exhausted")
        epoch_id = saved["active_epoch_id"]
        return {
            "lane": {key: value for key, value in saved.items() if key != "updated_at"},
            "parent": {key: parent[key] for key in ("id", "initial_base", "current_base", "config_json", "target_epochs")},
            "policy": _rows(db, "SELECT * FROM planner_policy"),
            "proof": proof,
            "publications": _rows(db, "SELECT * FROM lane_publications WHERE lane_id=? AND generation=? ORDER BY token", (lane_id, generation)),
            "events": _rows(db, "SELECT * FROM events WHERE (entity_type='epoch-build' AND entity_id=? "
                "AND event_type IN ('publication-intended','publication-completed')) OR (entity_type='lane' AND entity_id=? "
                "AND event_type='lane-published' AND json_extract(payload_json,'$.generation')=?) ORDER BY id",
                (saved["ready_build_id"], lane_id, generation)),
            "builds": _rows(db, "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number", (epoch_id,)),
            "epoch": _rows(db, "SELECT * FROM epochs WHERE id=?", (epoch_id,)),
            "candidates": _rows(db, "SELECT c.*,ec.disposition,ec.position FROM candidates c JOIN epoch_candidates ec "
                "ON ec.candidate_id=c.id WHERE ec.epoch_id=? ORDER BY ec.position", (epoch_id,)),
            "jobs": _rows(db, "SELECT j.*,m.role FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
                "WHERE m.lane_id=? AND m.generation=? ORDER BY j.id", (lane_id, generation)),
            "pins": [_rows(db, "SELECT i.*,s.digest FROM set_inventory i JOIN sources s ON s.id=i.source_id "
                "WHERE i.set_code=?", (code,))[0] for code in sorted(saved["source_digests"])],
        }


    def catalog_sources(repo, base, snapshot, sets, *, excluded_oracles=None, feature_policy=False):
        """Read immutable source inputs without classifying or admitting jobs."""
        import subprocess
        from card_agent_publish import environment
        paths = ("fixtures/cards/sets", "fixtures/card-support", "compliance/corpus.conf",
                 "compliance/suites", "research/snapshot-manifest.json")
        if feature_policy:
            paths += ("policy/proven-features.json",)
        archive = subprocess.run(("git", "archive", base, *paths), cwd=repo, env=environment(),
                                 check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout
        with tarfile.open(fileobj=io.BytesIO(archive)) as stream:
            files = {item.name: stream.extractfile(item).read() for item in stream if item.isfile()}
        source_pins = json.loads(files["research/snapshot-manifest.json"])["entries"]
        pin = source_pins["default_cards"]["sha256"]
        compressed = Path(snapshot).read_bytes()
        if hashlib.sha256(compressed).hexdigest() != pin:
            raise ValueError("source snapshot differs from the accepted catalog's exact pin")
        # A set's members are its playable paper printings, chosen exactly as
        # the set importer chose them (card_set.select_members), so they match
        # the imported audit. A reversible card's identity is on its faces.
        released_by = card_corpus.snapshot_date(source_pins)
        printings = {code: [] for code in sets}
        # Members the card pipeline defers (card_corpus.deferral) stay in the
        # catalog and its pins but join each frame's exclusions, so the class
        # sweep, the planner, gap discovery and the dashboard all skip them.
        deferred = {code: set() for code in sets}
        with io.TextIOWrapper(gzip.GzipFile(fileobj=io.BytesIO(compressed)), encoding="utf-8") as stream:
            for line in stream:
                card = json.loads(line)
                code = str(card.get("set", "")).upper()
                if code in printings and card.get("lang") == "en":
                    identity = card_corpus.printing_identity(card)
                    if (identity is None or not contract.ORACLE_ID.fullmatch(identity[0])
                            or not identity[1]):
                        raise ValueError("pinned inventory contains an invalid card identity")
                    if card_corpus.playable_printing(card, released_by):
                        printings[code].append({**card, "oracle_id": identity[0], "name": identity[1]})
                        if card_corpus.deferral(card) is not None:
                            deferred[code].add(identity[0])
        verified, support = set(), {}
        for path, data in files.items():
            parts = Path(path).parts
            if len(parts) == 6 and parts[:2] == ("fixtures", "card-support") and parts[3] == "cards" and path.endswith(".json"):
                value = json.loads(data)
                support.setdefault(parts[2], []).append((str(Path(*parts[2:])), hashlib.sha256(data).hexdigest()))
                if value.get("verification_status") == "verified":
                    verified.add(value["oracle_id"])
        catalogs, frames = {}, {}
        for code, cards in printings.items():
            by_id = {}
            for card in cards:
                by_id.setdefault(card["oracle_id"], card)
            prefix = f"fixtures/cards/sets/{code}/"
            required = [prefix + name for name in ("audit.json", "candidates.jsonl")]
            required.append(f"fixtures/card-support/{code}/collection.json")
            if not cards or any(path not in files for path in required):
                raise ValueError("accepted published delivery lacks exact new catalog: " + code)
            # A committed suite must be registered in corpus.conf. Without one, the
            # derived compliance corpus loads a suite for the imported collection.
            suite_path = f"compliance/suites/sets/{code}.conf"
            if suite_path in files:
                required.extend((suite_path, "compliance/corpus.conf"))
                suites = tomllib.loads(files["compliance/corpus.conf"].decode()).get("suites", [])
                suite = tomllib.loads(files[suite_path].decode())
                registered = suite_path.removeprefix("compliance/") in suites and suite.get("set_code") == code
            else:
                registered = True
            collection = json.loads(files[required[2]])
            if (collection.get("set_code") != code or collection.get("membership_source_sha256") != pin
                    or collection.get("oracle_sha256") != source_pins["oracle_cards"]["sha256"]
                    or collection.get("oracle_card_count") != len(by_id) or not registered):
                raise ValueError("accepted catalog membership pins or compliance registration differ")
            audit = json.loads(files[required[0]])
            audited = {row["oracle_id"]: row for row in audit["cards"]}
            if (len(audited) != len(audit["cards"]) or set(audited) != set(by_id)
                    or any(row["name"] != by_id[oid]["name"] for oid, row in audited.items())):
                raise ValueError("accepted catalog audit differs from pinned set membership")
            candidates = [json.loads(line) for line in files[required[1]].splitlines() if line]
            if len({c["oracle_id"] for c in candidates}) != len(candidates) or any(
                    c["oracle_id"] not in by_id or c["name"] != by_id[c["oracle_id"]]["name"] for c in candidates):
                raise ValueError("accepted candidates differ from canonical source identities")
            by_id.update({c["oracle_id"]: c for c in candidates})
            own_verified = set()
            for path in files:
                if path.startswith(f"fixtures/card-support/{code}/cards/") and path.endswith(".json"):
                    value = json.loads(files[path])
                    oid = value.get("oracle_id")
                    if (oid in by_id and value.get("verification_status") == "verified"
                            and f"set.{code}.{coordinator.slugify(by_id[oid]['name'])}" in value.get("set_cases", [])):
                        own_verified.add(oid)
            excluded = own_verified if excluded_oracles is None else own_verified | verified | set(excluded_oracles)
            excluded = excluded | deferred[code]
            # The release date orders sets when the capability planner picks a reprint's canonical set.
            frames[code] = {"audited": audited, "sources": by_id, "excluded": sorted(excluded),
                            "candidate_ids": sorted(c['oracle_id'] for c in candidates),
                            "released_at": collection.get("released_at")}
            hashes = {path: hashlib.sha256(files[path]).hexdigest() for path in required}
            support_digest = store.canonical_digest(sorted(support[code])) if support.get(code) else None
            catalogs[code] = {"files": hashes, "support_digest": support_digest,
                "audit_digest": inventory.combined_inventory_digest(hashes[required[0]], support_digest),
                "cards": sorted([{ "oracle_id": card["oracle_id"], "name": card["name"],
                    "printing_id": str(card.get("id") or card.get("collector_number") or ""),
                    "status": "verified" if card["oracle_id"] in verified else audited[card["oracle_id"]]["status"]}
                    for card in cards], key=lambda c: (c["oracle_id"], c["printing_id"]))}
        policy = files["policy/proven-features.json"] if feature_policy else None
        inputs = {"base_tree": git(repo, "rev-parse", base + "^{tree}"), "source_digest": pin,
                  "global_support_digest": store.canonical_digest(support), "catalogs": catalogs}
        if policy is not None:
            inputs['feature_policy_sha256'] = hashlib.sha256(policy).hexdigest()
        return inputs, frames, verified, policy


    def catalog_pool(repo, base, snapshot, sets, *, excluded_oracles=None, planner=None):
        """Plan from the shared immutable catalog reader; no executable proof."""
        inputs, frames, verified, _ = catalog_sources(repo, base, snapshot, sets,
                                                     excluded_oracles=excluded_oracles)
        possible = {}
        for code, frame in frames.items():
            for job in (planner or coordinator.parsed_jobs)(code, base, frame['audited'],
                                                            frame['sources'], set(frame['excluded'])):
                possible[job['job_id']] = contract.parse_job(job)
        return inputs, possible, verified


    def _catalogs(repo, base, snapshot, approval):
        """Recompute the original additive command's exact ordinal packets."""
        inputs, possible, verified = catalog_pool(repo, base, snapshot, approval["sets"])
        if any(job_id not in possible for job_id in approval["job_ids"]):
            raise ValueError("selection is not an exact deterministic parsed-consumer packet")
        jobs = [possible[job_id] for job_id in approval["job_ids"]]
        identities = [c["oracle_id"] for job in jobs for c in job["cards"]]
        if not 1 <= len(identities) <= approval["max_cards"] or len(set(identities)) != len(identities):
            raise ValueError("selected packets duplicate cards or exceed the explicit approval")
        if set(identities) & verified:
            raise ValueError("selected card is already implemented in the accepted global catalog")
        return {**inputs, "jobs": jobs}


    def _eligible(db, jobs):
        claims = set()
        for job in jobs:
            if db.execute("SELECT 1 FROM jobs WHERE id=?", (job["job_id"],)).fetchone():
                raise ValueError("selected job already exists")
            for card in job["cards"]:
                oid = card["oracle_id"]
                if db.execute("SELECT 1 FROM jobs j,json_each(j.job_json,'$.cards') c "
                              "WHERE json_extract(c.value,'$.oracle_id')=? LIMIT 1", (oid,)).fetchone():
                    raise ValueError("selected card has prior job history; do not retry an old source")
                old = db.execute("SELECT name,implementation_status FROM card_identities WHERE oracle_id=?", (oid,)).fetchone()
                if old and (old["implementation_status"] == "verified" or old["name"] != card["name"]):
                    raise ValueError("selected card is already implemented or its identity changed")
            epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
            for key, _ in store.job_requirement_rows(job):
                if key in claims or db.execute("SELECT 1 FROM claims WHERE claim_key=? UNION ALL SELECT 1 "
                        "FROM owner_reservations WHERE claim_key=? AND (expires_epoch IS NULL OR expires_epoch>=?)",
                        (key, key, epoch)).fetchone():
                    raise ValueError("selected packet has a global ownership conflict: " + key)
                claims.add(key)


    def plan(database, repo, snapshot, *, lane_id, generation, authority, approval):
        _approval(approval)
        with closing(adoption._open(database, readonly=True)) as db:
            db.execute("BEGIN")
            boundary = _boundary(db, lane_id, generation, authority, approval["sets"])
            proof = continuation._published(db, database, boundary["lane"], repo)
            inputs = _catalogs(repo, boundary["parent"]["current_base"], snapshot, approval)
            _eligible(db, inputs["jobs"])
            if sum(len(job["cards"]) for job in inputs["jobs"]) > lane_cohort(db, lane_id, generation)["max_cards"]:
                raise ValueError("selected packets exceed the retained lane card budget")
            return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
                "snapshot": str(Path(snapshot).resolve()), "approval": approval, "boundary": boundary,
                "publication": proof, "inputs": inputs}


    def _register(db, manifest):
        inputs = manifest["inputs"]
        path = Path(manifest["snapshot"])
        source = inventory.source_record(db, "oracle-snapshot", path.name, inputs["source_digest"], str(path))
        stamp = store.now()
        for code, catalog in inputs["catalogs"].items():
            for card in catalog["cards"]:
                previous = db.execute("SELECT name FROM card_identities WHERE oracle_id=?", (card["oracle_id"],)).fetchone()
                if previous and previous[0] != card["name"]:
                    raise ValueError("existing Oracle identity changed name")
                db.execute("INSERT OR IGNORE INTO card_identities(oracle_id,name,implementation_status,source_id,created_at,updated_at) "
                    "VALUES(?,?,?,?,?,?)", (card["oracle_id"], card["name"], card["status"], source, stamp, stamp))
                db.execute("INSERT INTO card_sets(oracle_id,set_code,printing_id,source_id) VALUES(?,?,?,?)",
                           (card["oracle_id"], code, card["printing_id"], source))
            unique = {card["oracle_id"]: card["status"] for card in catalog["cards"]}
            db.execute("INSERT INTO set_inventory(set_code,source_id,audit_digest,total_cards,implemented_cards,updated_at) "
                "VALUES(?,?,?,?,?,?)", (code, source, catalog["audit_digest"], len(unique), sum(v == "verified" for v in unique.values()), stamp))


    def _previous(db, lane_id, authority, checksum):
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type=? AND json_extract(payload_json,'$.manifest_sha256')=?", (lane_id, EVENT, checksum)).fetchone()
        if old:
            lanes._parent(db, authority, include_paused=True)
            value = json.loads(old[0])
            if store.canonical_digest(value["manifest"]) != checksum:
                raise ValueError("retained source admission manifest changed")
            return {"status": "already-admitted", **value}
        return None


    def insert_packets(db, manifest, generation):
        """Use ordinary waves, global claims and card capacity in the caller's CAS."""
        saved, jobs = manifest["boundary"]["lane"], manifest["inputs"]["jobs"]
        base, checksum = manifest["boundary"]["parent"]["current_base"], store.canonical_digest(manifest)
        count = sum(len(job["cards"]) for job in jobs)
        if count > card_capacity(db, lane_id=saved["id"], generation=generation):
            raise ValueError("shared card horizon or lane card budget is exhausted")
        for code in manifest["approval"]["sets"]:
            wave = f"{code.lower()}-{base[:12]}"
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES(?,?,?,1,?)",
                       (wave, code, base, store.now()))
            store.record_event(db, "wave", wave, "wave-created", {"set_code": code, "base_commit": base,
                "green_base": True, "publication": manifest["publication"], "source_admission_sha256": checksum})
            for job in jobs:
                if job["set_code"] == code:
                    coordinator.insert_job(db, wave, job)
        lanes.assign_jobs(db, saved["id"], generation, [job["job_id"] for job in jobs], saved["authority"])
        return count


    def seal_packet(db, lane_id, generation, manifest_digest, job_ids):
        """The approved packet is complete even below the maximum card capacity."""
        cohort = lane_cohort(db, lane_id, generation)
        store.record_event(db, "lane", lane_id, "lane-admission-closed", {"generation": generation,
            "reason": "exact approved fresh packet admitted", "manifest_sha256": manifest_digest,
            "job_ids": job_ids, "reserved_cards": cohort["reserved_cards"], "max_cards": cohort["max_cards"]})


    def apply(database, manifest):
        if (not isinstance(manifest, dict) or manifest.get("contract") != CONTRACT
                or manifest.get("database") != str(Path(database).resolve())):
            raise ValueError("source admission manifest belongs to another contract or database")
        checksum = store.canonical_digest(manifest)
        saved = manifest["boundary"]["lane"]
        lane_id, generation, authority = saved["id"], saved["generation"], saved["authority"]
        with closing(adoption._open(database)) as db:
            old = _previous(db, lane_id, authority, checksum)
            if old:
                return old
            checked = policy.plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]), lane_id=lane_id,
                           generation=generation, authority=authority, approval=manifest["approval"])
            if checked != manifest:
                raise ValueError("source admission plan changed: publication, accepted main, catalog or pins")
            with db:
                db.execute("BEGIN IMMEDIATE")
                old = _previous(db, lane_id, authority, checksum)
                if old:
                    return old
                if _boundary(db, lane_id, generation, authority, manifest["approval"]["sets"]) != manifest["boundary"]:
                    raise ValueError("source admission boundary changed before apply")
                _eligible(db, manifest["inputs"]["jobs"])
                remaining = continuation.budget(db, authority, initialize=True)
                _register(db, manifest)
                pins = {**saved["source_digests"], **{code: manifest["inputs"]["source_digest"] for code in manifest["approval"]["sets"]}}
                base = manifest["boundary"]["parent"]["current_base"]
                advanced = publication.advance_base(db, lane_id, generation, base, pins, authority)
                jobs = manifest["inputs"]["jobs"]
                count = insert_packets(db, manifest, advanced["generation"])
                reservation = {"authority": authority, "lane_id": lane_id, "previous_generation": generation,
                    "generation": advanced["generation"], "previous_base": saved["base_commit"], "base_commit": base,
                    "source_digests": pins, "budget_event_id": remaining["budget_event_id"], **manifest["publication"],
                    "source_admission_sha256": checksum, "discovered_sources": [job["job_id"] for job in jobs]}
                store.record_event(db, "lane", lane_id, continuation.RESERVED, reservation)
                seal_packet(db, lane_id, advanced["generation"], checksum, [job["job_id"] for job in jobs])
                receipt = {"manifest_sha256": checksum, "manifest": manifest, "generation": advanced["generation"],
                           "card_count": count, "job_ids": [job["job_id"] for job in jobs]}
                store.record_event(db, "lane", lane_id, EVENT, receipt)
                return {"status": "admitted", **receipt}
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

SOURCE = _source_policy()

def _packet_policy():
    policy = ModuleType("card_agent_lane_packet_admission")
    """Admit one explicitly bounded fresh cohort from already approved source pins.

    This is not a scheduler or a standing model-work authorization. Every apply
    requires a new exact published-boundary manifest. Old Oracle histories are
    filtered before four-card batching, and inventory/receipts are never rewritten.
    """

    from contextlib import closing
    import copy
    import json
    from pathlib import Path

    sources = SOURCE
    adoption, continuation, lanes, publication, store = (sources.adoption, sources.continuation, sources.lanes, sources.publication, sources.store)
    from card_agent_workset_batch import card_capacity, lane_cohort
    import card_agent_legacy_release as release

    CONTRACT = "card-lane-fresh-packets-v1"
    EVENT = "lane-fresh-packets-admitted"


    class Held(ValueError):
        """An ordinary pool/resource wait, not a corrupt admission proof."""

        def __init__(self, reason, message, **details):
            super().__init__(message)
            self.report = {"status": "held", "reason": reason, "message": message, **details}


    def ownership_conflicts(db, job, selected=()):
        epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
        # A claim whose job an owner released (card_agent_legacy_release) no longer holds anything.
        kept, released = release.unreleased(db, "job_id")
        return [key for key, _ in store.job_requirement_rows(job) if key in selected or db.execute(
            "SELECT 1 FROM claims WHERE claim_key=?" + kept + " UNION ALL SELECT 1 FROM owner_reservations "
            "WHERE claim_key=? AND (expires_epoch IS NULL OR expires_epoch>=?)", (key, *released, key, epoch)).fetchone()]


    def _approval(value):
        if not isinstance(value, dict) or set(value) != {"sets", "max_cards", "approved_by", "reason"}:
            raise ValueError("fresh packets require exact approved sets, card bound, approver and reason")
        sets = value["sets"]
        if (not isinstance(sets, list) or not sets or any(not isinstance(code, str) or
                sources.contract.SET_CODE.fullmatch(code) is None for code in sets) or sorted(set(sets)) != sets):
            raise ValueError("fresh packet source sets must be sorted and distinct")
        if type(value["max_cards"]) is not int or not 1 <= value["max_cards"] <= lanes.MAX_INFLIGHT_CARDS:
            raise ValueError("fresh packets require a bounded card allowance")
        for key in ("approved_by", "reason"):
            if not isinstance(value[key], str) or not 1 <= len(value[key].strip()) <= 2000:
                raise ValueError("fresh packets require an explicit " + key)


    def _source_receipts(db, database, saved, sets):
        from card_agent_lane_empty_admission import CONTRACT as EMPTY_SOURCE_CONTRACT
        from card_agent_lane_settled_admission import CONTRACT as SETTLED, EVENT as SETTLED_EVENT
        import card_agent_lane_expansion as expansion
        if not set(sets) <= saved["source_digests"].keys():
            raise ValueError("fresh packets cannot append or change source pins")
        covered, receipts = set(), []
        for row in db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type IN (?,?,?) ORDER BY id",
                              (saved["id"], sources.EVENT, SETTLED_EVENT, expansion.EVENT)):
            value = json.loads(row["payload_json"])
            if row["event_type"] == expansion.EVENT:
                value = expansion.require_receipt(db, database, row)
            manifest = value["manifest"]
            old = manifest["boundary"]["lane"]
            expected = {SETTLED} if row["event_type"] == SETTLED_EVENT else {sources.CONTRACT, EMPTY_SOURCE_CONTRACT}
            if row["event_type"] == expansion.EVENT:
                expected = {expansion.CONTRACT}
            if (sources.digest(manifest) != value["manifest_sha256"] or manifest["contract"] not in expected
                    or manifest["database"] != str(Path(database).resolve()) or old["id"] != saved["id"]
                    or old["authority"] != saved["authority"] or value["generation"] != old["generation"] + 1
                    or value["generation"] > saved["generation"]):
                raise ValueError("retained source approval receipt changed")
            matching = set(sets) & set(manifest["approval"]["sets"])
            if any(manifest["inputs"]["source_digest"] != saved["source_digests"][code] for code in matching):
                raise ValueError("source pin differs from its retained additive approval")
            if matching:
                covered.update(matching)
                receipts.append({"event_id": row["id"], "manifest_sha256": value["manifest_sha256"]})
        if covered != set(sets):
            raise ValueError("fresh packets need the prior checked additive source approval")
        return receipts


    def excluded_oracles(db, sets):
        """A failed, parked, promoted or unissued old job is never a fresh source.

        The exception is a job an owner has released: the retired route abandoned it, and the release
        record (card_agent_legacy_release) says it no longer owns its cards. A verified card stays out.
        """
        marks = ",".join("?" for _ in sets)
        kept, released = release.unreleased(db, "j.id")
        return [row[0] for row in db.execute(
            "SELECT DISTINCT json_extract(c.value,'$.oracle_id') AS oracle_id FROM jobs j,json_each(j.job_json,'$.cards') c "
            "JOIN card_sets s ON s.oracle_id=json_extract(c.value,'$.oracle_id') WHERE s.set_code IN (" + marks + ")" + kept + " "
            "UNION SELECT i.oracle_id FROM card_identities i JOIN card_sets s ON s.oracle_id=i.oracle_id "
            "WHERE i.implementation_status='verified' AND s.set_code IN (" + marks + ") ORDER BY oracle_id",
            (*sets, *released, *sets))]


    def packet_identity(job):
        """An ordinal disappearing after publication cannot alias another packet."""
        job = copy.deepcopy(job)
        del job["job_id"], job["capability_id"]
        job["claims"]["source_domains"] = []
        token = sources.digest(job)[:32]
        code = job["set_code"]
        job["job_id"] = f"{code.lower()}-fresh-{token}"
        job["capability_id"] = f"{code.lower()}.fresh.{token}"
        job["claims"]["source_domains"] = [f"compliance.set.{code}.{token}"]
        return sources.contract.parse_job(job)


    def select_packets(db, repo, snapshot, base, approval, limit):
        """Filter every old Oracle before batching; share exact fresh identities."""
        excluded = excluded_oracles(db, approval["sets"])
        inputs, possible, _ = sources.catalog_pool(repo, base, snapshot, approval["sets"], excluded_oracles=excluded)
        jobs, cards, blocked, selected = [], set(), [], set()
        for original in possible.values():
            job = packet_identity(original)
            identities = {card["oracle_id"] for card in job["cards"]}
            if identities & cards or len(cards) + len(identities) > limit:
                continue
            conflicts = ownership_conflicts(db, job, selected)
            if conflicts:
                blocked.append({"job_id": job["job_id"], "reason": "selected packet has a global ownership conflict: " + conflicts[0]})
                continue
            sources._eligible(db, [job])
            jobs.append(job)
            cards.update(identities)
            selected.update(key for key, _ in store.job_requirement_rows(job))
        if not jobs:
            reason = "pool-empty" if not possible else "claims" if blocked else "capacity"
            raise Held(reason, "no unused parsed packet fits the current ownership and card allowance",
                       card_capacity=limit, blocked_packets=blocked)
        return {"excluded_oracles": excluded, "inputs": {**inputs, "jobs": jobs}, "blocked_packets": blocked}


    def insert_packets(db, manifest, generation):
        """Insert into exact accepted waves, retaining existing source inventory."""
        saved, jobs = manifest["boundary"]["lane"], manifest["inputs"]["jobs"]
        base, checksum = manifest["boundary"]["parent"]["current_base"], sources.digest(manifest)
        count = sum(len(job["cards"]) for job in jobs)
        if count > card_capacity(db, lane_id=saved["id"], generation=generation):
            raise Held("capacity", "shared card horizon or lane card budget is exhausted")
        for code in sorted({job["set_code"] for job in jobs}):
            wave = f"{code.lower()}-{base[:12]}"
            old = db.execute("SELECT * FROM waves WHERE id=?", (wave,)).fetchone()
            if old is not None and (old["set_code"], old["base_commit"], old["green_base"]) != (code, base, 1):
                raise ValueError("fresh packets need the exact accepted green wave")
            if old is None:
                db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES(?,?,?,1,?)",
                           (wave, code, base, store.now()))
                store.record_event(db, "wave", wave, "wave-created", {"set_code": code, "base_commit": base,
                    "green_base": True, "publication": manifest["publication"], "packet_admission_sha256": checksum})
            for job in jobs:
                if job["set_code"] == code:
                    sources.coordinator.insert_job(db, wave, job)
        lanes.assign_jobs(db, saved["id"], generation, [job["job_id"] for job in jobs], saved["authority"])
        return count


    def plan(database, repo, snapshot, *, lane_id, generation, authority, approval, policy=None):
        _approval(approval)
        with closing(adoption._open(database, readonly=True)) as db:
            db.execute("BEGIN")
            if not continuation.budget(db, authority)["remaining_epochs"]:
                raise Held("parent-budget", "parent cohort budget is exhausted")
            boundary = sources.published_boundary(db, lane_id, generation, authority)
            saved = boundary["lane"]
            receipts = _source_receipts(db, database, saved, approval["sets"])
            if policy is not None:
                from card_agent_lane_packet_policy import require_binding
                require_binding(db, database, saved, approval, policy)
            proof = continuation._published(db, database, saved, repo)
            limit = min(approval["max_cards"], lane_cohort(db, lane_id, generation)["max_cards"],
                        lanes.MAX_INFLIGHT_CARDS, card_capacity(db))
            selected = select_packets(db, repo, snapshot, boundary["parent"]["current_base"], approval, limit)
            if any(saved["source_digests"][code] != selected["inputs"]["source_digest"] for code in approval["sets"]):
                raise ValueError("current catalog snapshot differs from the unchanged lane source pins")
            return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
                "snapshot": str(Path(snapshot).resolve()), "approval": approval, "boundary": boundary,
                "publication": proof, "source_receipts": receipts, **selected,
                **({"policy": policy} if policy is not None else {})}


    def _previous(db, lane_id, authority, checksum):
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.manifest_sha256')=?", (lane_id, EVENT, checksum)).fetchone()
        if old:
            lanes._parent(db, authority, include_paused=True)
            receipt = json.loads(old[0])
            if sources.digest(receipt["manifest"]) != checksum:
                raise ValueError("retained fresh-packet manifest changed")
            return {"status": "already-admitted", **receipt}
        return None


    def require_same_plan(db, before, after):
        """Only a changed shared pool is a wait; authority/catalog/history stay exact."""
        def fixed(value):
            return {**{k: v for k, v in value.items() if k not in {"blocked_packets", "excluded_oracles", "inputs"}},
                    "inputs": {k: v for k, v in value["inputs"].items() if k != "jobs"}}
        if fixed(before) != fixed(after):
            raise ValueError("fresh-packet plan changed: publication, sources or retained history changed")
        if before["excluded_oracles"] != after["excluded_oracles"]:
            raise Held("oracle-history-changed", "another packet consumed fresh Oracle inventory")
        jobs = before["inputs"]["jobs"]
        if jobs != after["inputs"]["jobs"]:
            if any(ownership_conflicts(db, job) for job in jobs):
                raise Held("claims", "another owner reserved the prepared fresh packet")
            if sum(len(job["cards"]) for job in jobs) > card_capacity(db):
                raise Held("capacity", "shared card horizon changed during preparation")
            raise ValueError("fresh-packet selected jobs changed without a shared pool change")


    def apply(database, manifest):
        if (not isinstance(manifest, dict) or manifest.get("contract") != CONTRACT
                or manifest.get("database") != str(Path(database).resolve())):
            raise ValueError("fresh-packet manifest belongs to another contract or database")
        saved = manifest["boundary"]["lane"]
        lane_id, generation, authority = saved["id"], saved["generation"], saved["authority"]
        checksum = sources.digest(manifest)
        with closing(adoption._open(database)) as db:
            old = _previous(db, lane_id, authority, checksum)
            if old:
                return old
            checked = policy.plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]), lane_id=lane_id,
                           generation=generation, authority=authority, approval=manifest["approval"],
                           **({"policy": manifest["policy"]} if "policy" in manifest else {}))
            # Retain preparation-time diagnostics; they do not authorize selected
            # work. Every binding, selected job and source-history field stays exact.
            require_same_plan(db, manifest, checked)
            with db:
                db.execute("BEGIN IMMEDIATE")
                old = _previous(db, lane_id, authority, checksum)
                if old:
                    return old
                if not continuation.budget(db, authority)["remaining_epochs"]:
                    raise Held("parent-budget", "parent cohort budget is exhausted")
                if (sources.published_boundary(db, lane_id, generation, authority) != manifest["boundary"]
                        or _source_receipts(db, database, saved, manifest["approval"]["sets"]) != manifest["source_receipts"]):
                    raise ValueError("fresh-packet boundary or Oracle history changed before apply")
                if excluded_oracles(db, manifest["approval"]["sets"]) != manifest["excluded_oracles"]:
                    raise Held("oracle-history-changed", "another packet consumed fresh Oracle inventory before admission")
                jobs = manifest["inputs"]["jobs"]
                if "policy" in manifest:
                    from card_agent_lane_packet_policy import require_binding
                    require_binding(db, database, saved, manifest["approval"], manifest["policy"])
                conflicts = sorted({key for job in jobs for key in ownership_conflicts(db, job)})
                if conflicts:
                    raise Held("claims", "fresh packet ownership changed before apply", claims=conflicts)
                sources._eligible(db, jobs)
                remaining = continuation.budget(db, authority, initialize=True)
                base = manifest["boundary"]["parent"]["current_base"]
                advanced = publication.advance_base(db, lane_id, generation, base, saved["source_digests"], authority)
                count = sum(len(job["cards"]) for job in jobs)
                if count > card_capacity(db, lane_id=lane_id, generation=advanced["generation"]):
                    raise Held("capacity", "shared card horizon or lane card budget is exhausted")
                store.record_event(db, "lane", lane_id, continuation.RESERVED, {
                    "authority": authority, "lane_id": lane_id, "previous_generation": generation,
                    "generation": advanced["generation"], "previous_base": saved["base_commit"], "base_commit": base,
                    "source_digests": saved["source_digests"], "budget_event_id": remaining["budget_event_id"],
                    **manifest["publication"], "packet_admission_sha256": checksum,
                    "discovered_sources": [job["job_id"] for job in jobs],
                    **({"packet_policy": manifest["policy"]} if "policy" in manifest else {})})
                insert_packets(db, manifest, advanced["generation"])
                receipt = {"manifest_sha256": checksum, "manifest": manifest, "generation": advanced["generation"],
                           "card_count": count, "job_ids": [job["job_id"] for job in jobs]}
                sources.seal_packet(db, lane_id, advanced["generation"], checksum, receipt["job_ids"])
                store.record_event(db, "lane", lane_id, EVENT, receipt)
                return {"status": "admitted", **receipt}
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

PACKET = _packet_policy()

def _empty_policy():
    policy = ModuleType("card_agent_lane_empty_admission")
    """Admit approved sources after a spent, candidate-free planning cohort.

    The previous real publication supplies ancestry, not credit for this empty
    generation. Every old row and cohort charge remains; one fresh charge is added.
    """

    from contextlib import closing
    import json
    from pathlib import Path

    sources = SOURCE
    adoption, continuation, lanes, store = (sources.adoption, sources.continuation, sources.lanes, sources.store)
    from card_agent_epoch_checkpoint import artifact
    from card_agent_publish import require_completed_receipt

    CONTRACT = "card-lane-empty-source-admission-v1"
    CLOSED = "lane-empty-cohort-closed"


    def _rows(db, sql, args=()):
        return [dict(row) for row in db.execute(sql, args)]


    def _publication(db, saved, charge):
        value = json.loads(charge["payload_json"])
        rows = _rows(db, "SELECT * FROM lane_publications WHERE token=? AND lane_id=? AND status='published'",
                     (value.get("publication_token"), saved["id"]))
        if len(rows) != 1 or rows[0]["generation"] >= saved["generation"]:
            raise ValueError("empty cohort requires its authentic previous lane publication")
        published = rows[0]
        build = db.execute("SELECT b.*,e.status AS epoch_status,e.delivery_commit AS epoch_delivery,m.lane_id,m.generation "
            "FROM epoch_builds b JOIN epochs e ON e.id=b.epoch_id JOIN lane_epochs m ON m.epoch_id=e.id WHERE b.id=?",
            (published["build_id"],)).fetchone()
        event = db.execute("SELECT * FROM events WHERE id=? AND entity_type='lane' AND entity_id=? AND event_type='lane-published'",
                           (value.get("publication_event_id"), saved["id"])).fetchone()
        if (not build or build["status"] != "accepted" or build["epoch_status"] != "completed"
                or build["epoch_delivery"] != build["delivery_commit"]
                or (build["lane_id"], build["generation"]) != (saved["id"], published["generation"])
                or not event or json.loads(event["payload_json"]) != {
                    "token": published["token"], "generation": published["generation"],
                    "delivery_commit": build["delivery_commit"], "receipt_digest": published["receipt_digest"]}):
            raise ValueError("empty cohort previous publication changed")
        proof = {"publication_token": published["token"], "publication_event_id": event["id"],
                 "receipt_digest": published["receipt_digest"], "build_id": build["id"],
                 "epoch_id": build["epoch_id"], "delivery_commit": build["delivery_commit"]}
        if any(value.get(key) != item for key, item in proof.items()):
            raise ValueError("empty cohort charge lost its original publication ancestry")
        artifact(db, published["receipt_digest"])
        return proof, {"publication": published, "publication_event": dict(event), "build": dict(build)}


    def _terminal_review(db, row, attempts):
        from card_agent_foundation_intake_contract import parse_job
        plan = parse_job(json.loads(row["job_json"]))
        if (row["status"] not in {"failed", "investigated", "reviewed", "needs_review", "refused"}
                or len(attempts) != 1 or not attempts[0]["finished_at"]
                or attempts[0]["stage"] not in {"executor-failed", "investigated"}
                or attempts[0]["base_commit"] != json.loads(row["job_json"])["base_ref"]):
            raise ValueError("empty cohort review lacks its exact terminal execution")
        attempt = attempts[0]
        if row["status"] == "failed":
            from card_agent_foundation_failure import require_terminal
            require_terminal(db, row, plan)
        else:
            finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                "AND event_type IN ('supervisor-finished','semantic-review-finished') ORDER BY id DESC LIMIT 1", (row["id"],)).fetchone()
            checksum = json.loads(finished[0]).get("artifact_digest") if finished else None
            if (attempt["stage"] != "investigated" or not checksum or not row["result_json"]
                    or json.loads(artifact(db, checksum).read_text()) != json.loads(row["result_json"])):
                raise ValueError("empty cohort review lost its retained completion")
            from card_agent_foundation_intake import checked_receipt, COLLECTED, BLOCKED
            from card_agent_foundation_intake_contract import parse_result
            receipt, checksum = checked_receipt(db, row, plan)
            result = parse_result(receipt["result"], plan)
            collected = _rows(db, "SELECT event_type,payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                              "AND event_type IN (?,?)", (row["id"], COLLECTED, BLOCKED))
            expected = {"job_id": row["id"], "receipt_digest": checksum, "job_digest": receipt["job_digest"],
                        "decision": result["decision"], "proposal_digest": None, "implementation_authorized": False}
            if (result["decision"] not in {"park", "refused"} or len(collected) != 1
                    or collected[0]["event_type"] != COLLECTED or json.loads(collected[0]["payload_json"]) != expected):
                raise ValueError("empty cohort cannot abandon a planned or unresolved foundation decision")


    def boundary(db, lane_id, generation, authority, sets):
        """Scoped CAS inputs only; unrelated live peer attempts are not inputs."""
        saved = lanes.require_lane(db, lane_id, generation, authority)
        parent = lanes._parent(db, authority)
        if (saved["phase"] != "planning" or any(saved[key] is not None for key in
                ("active_epoch_id", "ready_build_id", "ready_proof_json")) or lanes.live_lane_leases(db, lane_id)):
            raise ValueError("empty source admission requires a drained planning lane")
        from card_agent_workset_batch import cohort_pending
        if cohort_pending(db, lane_id, generation):
            raise ValueError("empty cohort cannot abandon an unresolved review or assignment")
        from card_agent_lane_retirement import APPLIED
        if db.execute("SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=?", (lane_id, APPLIED)).fetchone():
            raise ValueError("retirement lineage cannot change its retained source pins")
        if set(sets) & saved["source_digests"].keys() or any(db.execute(
                "SELECT 1 FROM set_inventory WHERE set_code=? UNION ALL SELECT 1 FROM card_sets WHERE set_code=? "
                "UNION ALL SELECT 1 FROM job_sets WHERE set_code=? LIMIT 1", (code, code, code)).fetchone() for code in sets):
            raise ValueError("empty source admission requires new, unattempted inventory")
        remaining = continuation.budget(db, authority)
        if not remaining["remaining_epochs"]:
            raise ValueError("parent cohort budget is exhausted")
        charges = _rows(db, "SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.generation')=?", (lane_id, continuation.RESERVED, generation))
        if len(charges) != 1:
            raise ValueError("empty cohort requires its original retained cohort charge")
        charge = json.loads(charges[0]["payload_json"])
        if any(charge.get(key) != value for key, value in {"authority": authority, "lane_id": lane_id,
                "generation": generation, "base_commit": saved["base_commit"], "source_digests": saved["source_digests"],
                "budget_event_id": remaining["budget_event_id"]}.items()):
            raise ValueError("empty cohort changed its original charged boundary")
        members = _rows(db, "SELECT * FROM lane_jobs WHERE lane_id=? AND generation=? ORDER BY job_id", (lane_id, generation))
        if any(row["role"] not in {"source", "review"} for row in members):
            raise ValueError("empty cohort cannot abandon implementation membership")
        ids = [row["job_id"] for row in members]
        encoded = store.canonical_json(ids)
        def owned(table, field="job_id"):
            return _rows(db, f"SELECT * FROM {table} WHERE {field} IN (SELECT value FROM json_each(?)) ORDER BY rowid", (encoded,))
        jobs, attempts = owned("jobs", "id"), owned("attempts")
        if (owned("candidates") or owned("claims") or owned("owner_reservations", "owner")
                or owned("card_worksets", "source_id") or owned("card_worksets", "review_job_id")
                or any(row["status"] in {"pending", "queued", "leased"} for row in owned("refresh_requests"))
                or _rows(db, "SELECT * FROM lane_epochs WHERE lane_id=? AND generation=?", (lane_id, generation))
                or _rows(db, "SELECT * FROM lane_publications WHERE lane_id=? AND generation=?", (lane_id, generation))):
            raise ValueError("empty cohort retains candidate, implementation, ownership or epoch work")
        for row in jobs:
            if (row["status"] not in lanes.TERMINAL_JOBS | {"reviewed"} or row["candidate_json"] is not None
                    or row["worker"] or row["lease_expires_at"] or row["validation_worker"] or row["validation_lease_expires_at"]):
                raise ValueError("empty cohort cannot abandon unfinished jobs")
            execution = [a for a in attempts if a["job_id"] == row["id"]]
            if any(not a["finished_at"] or a["stage"] in store.LIVE_ATTEMPT_STATES for a in execution):
                raise ValueError("empty cohort cannot abandon a live or ambiguous attempt")
            if next(m["role"] for m in members if m["job_id"] == row["id"]) == "review":
                _terminal_review(db, row, execution)
        proof, published = _publication(db, saved, charges[0])
        lanes.require_published_descendant(db, proof["delivery_commit"], saved["base_commit"])
        lanes.require_published_descendant(db, saved["base_commit"], parent["current_base"])
        lanes._accepted_base(db, parent, parent["current_base"])
        lanes._sources(db, saved["source_digests"])
        return {"lane": {key: value for key, value in saved.items() if key != "updated_at"},
            "parent": {key: parent[key] for key in ("id", "initial_base", "current_base", "config_json", "target_epochs")},
            "charge": charges[0], "published": published, "members": members, "jobs": jobs, "attempts": attempts,
            "refreshes": owned("refresh_requests"),
            "cards": owned("job_cards"), "sets": owned("job_sets"), "dependencies": owned("dependencies"),
            "dependency_jobs": _rows(db, "SELECT id,kind,status,job_json,result_json FROM jobs WHERE id IN "
                "(SELECT dependency_id FROM dependencies WHERE job_id IN (SELECT value FROM json_each(?))) ORDER BY id", (encoded,)),
            "events": _rows(db, "SELECT * FROM events WHERE entity_type IN ('job','attempt') "
                "AND entity_id IN (SELECT value FROM json_each(?)) ORDER BY id", (store.canonical_json(ids + [a["id"] for a in attempts]),)),
            "policy": sources._rows(db, "SELECT * FROM planner_policy"),
            "pins": sources._rows(db, "SELECT i.*,s.digest FROM set_inventory i JOIN sources s ON s.id=i.source_id "
                "WHERE i.set_code IN (SELECT key FROM json_each(?)) ORDER BY i.set_code", (saved["source_digests_json"],)),
            "publication": proof}


    def plan(database, repo, snapshot, *, lane_id, generation, authority, approval):
        sources._approval(approval)
        with closing(adoption._open(database, readonly=True)) as db:
            db.execute("BEGIN")
            checked = boundary(db, lane_id, generation, authority, approval["sets"])
            from card_agent_foundation_intake import retained_packet
            review_ids = {row["job_id"] for row in checked["members"] if row["role"] == "review"}
            for row in checked["jobs"]:
                if row["id"] in review_ids:
                    retained_packet(db, row["id"], repo, authority=authority, lane_id=lane_id,
                                    generation=generation, historical=True)
            proof = checked["publication"]
            require_completed_receipt(db, Path(database), proof["epoch_id"], proof["delivery_commit"], proof["receipt_digest"], Path(repo))
            inputs = sources._catalogs(repo, checked["parent"]["current_base"], snapshot, approval)
            sources._eligible(db, inputs["jobs"])
            return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
                    "snapshot": str(Path(snapshot).resolve()), "approval": approval, "boundary": checked,
                    "publication": proof, "inputs": inputs}


    def apply(database, manifest):
        if (not isinstance(manifest, dict) or manifest.get("contract") != CONTRACT
                or manifest.get("database") != str(Path(database).resolve())):
            raise ValueError("empty source admission belongs to another contract or database")
        checksum, saved = sources.digest(manifest), manifest["boundary"]["lane"]
        lane_id, generation, authority = saved["id"], saved["generation"], saved["authority"]
        with closing(adoption._open(database)) as db:
            previous = sources._previous(db, lane_id, authority, checksum)
            if previous:
                return previous
            checked = policy.plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]), lane_id=lane_id,
                           generation=generation, authority=authority, approval=manifest["approval"])
            if checked != manifest:
                raise ValueError("empty source admission plan changed")
            with db:
                db.execute("BEGIN IMMEDIATE")
                previous = sources._previous(db, lane_id, authority, checksum)
                if previous:
                    return previous
                if boundary(db, lane_id, generation, authority, manifest["approval"]["sets"]) != manifest["boundary"]:
                    raise ValueError("empty cohort changed before source admission")
                sources._eligible(db, manifest["inputs"]["jobs"])
                remaining = continuation.budget(db, authority, initialize=True)
                sources._register(db, manifest)
                pins = {**saved["source_digests"], **{code: manifest["inputs"]["source_digest"] for code in manifest["approval"]["sets"]}}
                base = manifest["boundary"]["parent"]["current_base"]
                lanes._sources(db, pins)
                closure = {"contract": CONTRACT, "manifest_sha256": checksum, "generation": generation,
                           "next_generation": generation + 1, "charged_event_id": manifest["boundary"]["charge"]["id"],
                           "publication_credit": False}
                store.record_event(db, "lane", lane_id, CLOSED, closure)
                db.execute("UPDATE pipeline_lanes SET generation=generation+1,base_commit=?,source_digests_json=?,updated_at=? "
                           "WHERE id=? AND generation=?", (base, store.canonical_json(pins), store.now(), lane_id, generation))
                store.record_event(db, "lane", lane_id, "lane-base-advanced", {"previous_generation": generation,
                    "generation": generation + 1, "previous_base": saved["base_commit"], "base_commit": base})
                count = sources.insert_packets(db, manifest, generation + 1)
                reservation = {"authority": authority, "lane_id": lane_id, "previous_generation": generation,
                    "generation": generation + 1, "previous_base": saved["base_commit"], "base_commit": base,
                    "source_digests": pins, "budget_event_id": remaining["budget_event_id"], **manifest["publication"],
                    "source_admission_sha256": checksum, "empty_cohort_contract": CONTRACT,
                    "discovered_sources": [job["job_id"] for job in manifest["inputs"]["jobs"]]}
                store.record_event(db, "lane", lane_id, continuation.RESERVED, reservation)
                sources.seal_packet(db, lane_id, generation + 1, checksum, reservation["discovered_sources"])
                receipt = {"manifest_sha256": checksum, "manifest": manifest, "generation": generation + 1,
                           "card_count": count, "job_ids": reservation["discovered_sources"]}
                store.record_event(db, "lane", lane_id, sources.EVENT, receipt)
                return {"status": "admitted", **receipt}


    def require_transition(db, database, authority, saved, current, reservation):
        """Verify the exact retained empty closure when a parent observes its CAS."""
        checksum = reservation.get("source_admission_sha256")
        receipt = sources._previous(db, saved["id"], authority, checksum)
        manifest = receipt["manifest"] if receipt else None
        closures = _rows(db, "SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.generation')=?", (saved["id"], CLOSED, saved["generation"]))
        if (not manifest or manifest.get("contract") != CONTRACT or manifest.get("database") != str(Path(database).resolve())
                or len(closures) != 1 or json.loads(closures[0]["payload_json"]) != {"contract": CONTRACT,
                    "manifest_sha256": checksum, "generation": saved["generation"], "next_generation": current["generation"],
                    "charged_event_id": manifest["boundary"]["charge"]["id"], "publication_credit": False}
                or any(manifest["boundary"]["lane"][key] != saved[key] for key in
                       ("id", "authority", "generation", "base_commit", "source_digests"))
                or manifest["boundary"]["parent"]["current_base"] != current["base_commit"]
                or any(reservation.get(key) != value for key, value in {"authority": authority, "lane_id": saved["id"],
                    "previous_generation": saved["generation"], "generation": current["generation"],
                    "previous_base": saved["base_commit"], "base_commit": current["base_commit"],
                    "source_digests": current["source_digests"], **manifest["publication"]}.items())
                or current["source_digests"] != {**saved["source_digests"], **{code: manifest["inputs"]["source_digest"]
                    for code in manifest["approval"]["sets"]}}):
            raise ValueError("advanced lane lacks its exact empty cohort closure and source admission")
        jobs = [job["job_id"] for job in manifest["inputs"]["jobs"]]
        if (receipt != {"status": "already-admitted", "manifest": manifest, "manifest_sha256": checksum,
                "generation": current["generation"], "card_count": sum(len(job["cards"]) for job in manifest["inputs"]["jobs"]),
                "job_ids": jobs} or reservation.get("discovered_sources") != jobs):
            raise ValueError("empty cohort receipt changed its exact admitted packet")
        old = manifest["boundary"]
        ids = store.canonical_json([row["job_id"] for row in old["members"]])
        for table, field, key in (("jobs", "id", "jobs"), ("attempts", "job_id", "attempts"),
                                 ("refresh_requests", "job_id", "refreshes"), ("job_cards", "job_id", "cards"),
                                 ("job_sets", "job_id", "sets"), ("dependencies", "job_id", "dependencies")):
            if _rows(db, f"SELECT * FROM {table} WHERE {field} IN (SELECT value FROM json_each(?)) ORDER BY rowid", (ids,)) != old[key]:
                raise ValueError("empty cohort changed retained job, attempt or refresh history")
        if _rows(db, "SELECT id,kind,status,job_json,result_json FROM jobs WHERE id IN "
                "(SELECT dependency_id FROM dependencies WHERE job_id IN (SELECT value FROM json_each(?))) ORDER BY id", (ids,)) != old["dependency_jobs"]:
            raise ValueError("empty cohort changed its retained dependency evidence")
        if (_rows(db, "SELECT * FROM lane_jobs WHERE lane_id=? AND generation=? ORDER BY job_id",
                  (saved["id"], saved["generation"])) != old["members"]
                or _rows(db, "SELECT * FROM events WHERE entity_type IN ('job','attempt') "
                    "AND entity_id IN (SELECT value FROM json_each(?)) ORDER BY id",
                    (store.canonical_json([r["job_id"] for r in old["members"]] + [a["id"] for a in old["attempts"]]),)) != old["events"]):
            raise ValueError("empty cohort changed retained membership or execution receipts")
        for table, field in (("candidates", "job_id"), ("claims", "job_id"), ("owner_reservations", "owner"),
                             ("card_worksets", "source_id"), ("card_worksets", "review_job_id")):
            if db.execute(f"SELECT 1 FROM {table} WHERE {field} IN (SELECT value FROM json_each(?))", (ids,)).fetchone():
                raise ValueError("empty cohort acquired new candidate or owned work")
        if any(db.execute(f"SELECT 1 FROM {table} WHERE lane_id=? AND generation=?", (saved["id"], saved["generation"])).fetchone()
               for table in ("lane_epochs", "lane_publications")):
            raise ValueError("empty cohort acquired an epoch or publisher")
        charge = db.execute("SELECT * FROM events WHERE id=?", (manifest["boundary"]["charge"]["id"],)).fetchone()
        if not charge or dict(charge) != manifest["boundary"]["charge"]:
            raise ValueError("empty cohort lost its original charged history")
        _publication(db, saved, dict(charge))
        lanes.require_published_descendant(db, manifest["publication"]["delivery_commit"], current["base_commit"])
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

EMPTY = _empty_policy()

def _settled_policy():
    policy = ModuleType("card_agent_lane_settled_admission")
    """Adopt published, already-approved catalog sources after a settled cohort."""

    from contextlib import closing
    import json
    from pathlib import Path

    import card_agent_catalog_publication as catalog
    packets = PACKET
    import card_agent_lane_settled_history as settled
    adoption, continuation, lanes, store = (SOURCE.adoption, SOURCE.continuation, SOURCE.lanes, SOURCE.store)
    from card_agent_workset_batch import card_capacity

    sources = packets.sources
    CONTRACT = "card-lane-settled-source-admission-v1"
    EVENT = "lane-settled-sources-admitted"
    CLOSED = "lane-settled-cohort-closed"


    def source_authority(db, database, checked, catalog_id, donor_lane, sets):
        """Existing inventory is adopted, never inserted again or re-pinned."""
        saved, parent = checked["lane"], checked["parent"]
        if donor_lane == saved["id"] or set(sets) & saved["source_digests"].keys():
            raise ValueError("settled adoption requires new lane pins from an approved peer inventory")
        donor = lanes.lane(db, donor_lane)
        if donor["authority"] != saved["authority"]:
            raise ValueError("settled source approval belongs to another parent")
        receipts = packets._source_receipts(db, database, donor, sets)
        subject, job = catalog.retained(db, catalog_id)
        published = catalog._event(db, catalog_id, catalog.proof.PUBLISHED)
        if (not published or published["authority"] != saved["authority"] or subject["authority"] != saved["authority"]
                or subject["parent"]["initial_base"] != parent["initial_base"]
                or not set(sets) <= set(subject["patch"]["sets"])
                or subject["patch"]["target"] != published["delivery_commit"]):
            raise ValueError("settled admission needs the actual same-parent published catalog")
        catalog.published_edges(db)
        lanes.require_published_descendant(db, published["delivery_commit"], parent["current_base"])
        pins = {code: donor["source_digests"][code] for code in sets}
        lanes._sources(db, pins)
        inventory = settled.rows(db, "SELECT i.*,s.digest FROM set_inventory i JOIN sources s ON s.id=i.source_id "
            "WHERE i.set_code IN (SELECT value FROM json_each(?)) ORDER BY i.set_code", (store.canonical_json(sets),))
        if {row["set_code"]: row["digest"] for row in inventory} != pins:
            raise ValueError("existing source inventory differs from its approved pins")
        return {"catalog_id": catalog_id, "published": published, "subject_digest": catalog_id,
            "catalog_review": dict(db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()),
            "catalog_attempts": settled.rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY id", (job["job_id"],)),
            "catalog_review_events": settled.rows(db, "SELECT * FROM events WHERE entity_type='job' AND entity_id=? ORDER BY id",
                                                  (job["job_id"],)),
            "catalog_events": settled.rows(db, "SELECT * FROM events WHERE entity_type=? AND entity_id=? ORDER BY id",
                                          (catalog.proof.ENTITY, catalog_id)),
            "donor_lane": donor_lane, "source_receipts": [dict(db.execute("SELECT * FROM events WHERE id=?", (r["event_id"],)).fetchone())
                                                       for r in receipts], "source_digests": pins, "inventory": inventory}


    def plan(database, repo, snapshot, *, lane_id, generation, authority, approval, catalog_id, donor_lane):
        packets._approval(approval)
        with closing(adoption._open(database, readonly=True)) as db:
            db.execute("BEGIN")
            boundary = settled.boundary(db, lane_id, generation, authority)
            evidence = settled.terminal_evidence(db, boundary, repo)
            approved = source_authority(db, database, boundary, catalog_id, donor_lane, approval["sets"])
            publication = catalog.accepted_proof(database, catalog_id, repo)
            if (publication["delivery_commit"] != approved["published"]["delivery_commit"]
                    or publication["acceptance_digest"] != approved["published"]["acceptance_digest"]):
                raise ValueError("published catalog lost its full exact-tree acceptance")
            limit = min(approval["max_cards"], boundary["cohort"]["max_cards"], lanes.MAX_INFLIGHT_CARDS, card_capacity(db))
            selected = packets.select_packets(db, repo, snapshot, boundary["parent"]["current_base"], approval, limit)
            if any(value != selected["inputs"]["source_digest"] for value in approved["source_digests"].values()):
                raise ValueError("fresh catalog snapshot differs from the approved existing inventory")
            return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
                "snapshot": str(Path(snapshot).resolve()), "approval": approval, "boundary": boundary,
                "terminal_evidence": evidence, "source_authority": approved, "publication": publication, **selected}


    def previous(db, lane_id, authority, checksum):
        found = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.manifest_sha256')=?", (lane_id, EVENT, checksum)).fetchall()
        if found:
            lanes._parent(db, authority, include_paused=True)
            value = json.loads(found[0][0])
            if len(found) != 1 or sources.digest(value["manifest"]) != checksum or value["manifest"]["contract"] != CONTRACT:
                raise ValueError("settled source receipt changed")
            return {"status": "already-admitted", **value}
        return None


    def reservation(manifest):
        saved, boundary = manifest["boundary"]["lane"], manifest["boundary"]
        return {"authority": saved["authority"], "lane_id": saved["id"], "previous_generation": saved["generation"],
            "generation": saved["generation"] + 1, "previous_base": saved["base_commit"],
            "base_commit": boundary["parent"]["current_base"],
            "source_digests": {**saved["source_digests"], **manifest["source_authority"]["source_digests"]},
            "budget_event_id": json.loads(boundary["charge"]["payload_json"])["budget_event_id"],
            "settled_cohort_contract": CONTRACT, "source_admission_sha256": sources.digest(manifest),
            "catalog_publication": manifest["source_authority"]["published"],
            "discovered_sources": [job["job_id"] for job in manifest["inputs"]["jobs"]]}


    def closure(manifest):
        saved = manifest["boundary"]["lane"]
        return {"contract": CONTRACT, "manifest_sha256": sources.digest(manifest), "previous_generation": saved["generation"],
            "generation": saved["generation"] + 1, "charged_event_id": manifest["boundary"]["charge"]["id"],
            "retirement_event_id": manifest["boundary"]["retirement"]["id"], "publication_credit": False,
            "released_claims": [], "retry_authorized": False}


    def apply(database, manifest):
        if (not isinstance(manifest, dict) or manifest.get("contract") != CONTRACT
                or manifest.get("database") != str(Path(database).resolve())):
            raise ValueError("settled source plan belongs to another contract or database")
        saved, approved = manifest["boundary"]["lane"], manifest["source_authority"]
        lane_id, generation, authority = saved["id"], saved["generation"], saved["authority"]
        checksum = sources.digest(manifest)
        with closing(adoption._open(database)) as db:
            old = previous(db, lane_id, authority, checksum)
            if old:
                return old
            checked = policy.plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]), lane_id=lane_id,
                generation=generation, authority=authority, approval=manifest["approval"],
                catalog_id=approved["catalog_id"], donor_lane=approved["donor_lane"])
            if {k: v for k, v in checked.items() if k != "blocked_packets"} != {k: v for k, v in manifest.items() if k != "blocked_packets"}:
                raise ValueError("settled source plan changed")
            with db:
                db.execute("BEGIN IMMEDIATE")
                old = previous(db, lane_id, authority, checksum)
                if old:
                    return old
                if (settled.boundary(db, lane_id, generation, authority) != manifest["boundary"]
                        or source_authority(db, database, manifest["boundary"], approved["catalog_id"], approved["donor_lane"],
                                            manifest["approval"]["sets"]) != approved
                        or packets.excluded_oracles(db, manifest["approval"]["sets"]) != manifest["excluded_oracles"]):
                    raise ValueError("settled history, source authority or Oracle inventory changed before apply")
                jobs = manifest["inputs"]["jobs"]
                if any(packets.ownership_conflicts(db, job) for job in jobs):
                    raise ValueError("fresh packet acquired a global ownership conflict")
                sources._eligible(db, jobs)
                value = reservation(manifest)
                receipt = {"manifest_sha256": checksum, "manifest": manifest, "generation": generation + 1,
                           "card_count": sum(len(job["cards"]) for job in jobs), "job_ids": value["discovered_sources"]}
                store.record_event(db, "lane", lane_id, CLOSED, closure(manifest))
                store.record_event(db, "lane", lane_id, continuation.RESERVED, value)
                store.record_event(db, "lane", lane_id, EVENT, receipt)
                db.execute("UPDATE pipeline_lanes SET generation=generation+1,base_commit=?,source_digests_json=?,updated_at=? "
                           "WHERE id=? AND generation=?", (value["base_commit"], store.canonical_json(value["source_digests"]),
                                                         store.now(), lane_id, generation))
                store.record_event(db, "lane", lane_id, "lane-base-advanced", {k: value[k] for k in
                    ("previous_generation", "generation", "previous_base", "base_commit")})
                packets.insert_packets(db, manifest, generation + 1)
                sources.seal_packet(db, lane_id, generation + 1, checksum, receipt["job_ids"])
                return {"status": "admitted", **receipt}


    def require_transition(db, database, authority, saved, current, value):
        """DB-only validation used by both parent polling and every retired-lane claim."""
        receipt = previous(db, saved["id"], authority, value.get("source_admission_sha256"))
        manifest = receipt["manifest"] if receipt else None
        if (not manifest or manifest["database"] != str(Path(database).resolve()) or reservation(manifest) != value
                or any(manifest["boundary"]["lane"][key] != saved[key] for key in
                       ("id", "authority", "generation", "base_commit", "source_digests"))
                or current["base_commit"] != value["base_commit"] or current["source_digests"] != value["source_digests"]
                or current["generation"] != value["generation"]
                or receipt != {"status": "already-admitted", "manifest_sha256": sources.digest(manifest), "manifest": manifest,
                    "generation": value["generation"], "card_count": sum(len(j["cards"]) for j in manifest["inputs"]["jobs"]),
                    "job_ids": value["discovered_sources"]}):
            raise ValueError("settled generation lacks its exact source admission")
        closed = settled.rows(db, "SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
                              "AND json_extract(payload_json,'$.generation')=?", (saved["id"], CLOSED, current["generation"]))
        if (len(closed) != 1 or json.loads(closed[0]["payload_json"]) != closure(manifest)
                or settled.history(db, saved["id"], saved["generation"]) != manifest["boundary"]["history"]):
            raise ValueError("settled generation changed its old terminal history or closure")
        approved = manifest["source_authority"]
        # Current peer activity is not authority to rewrite the original source receipt.
        for event in approved["source_receipts"] + approved["catalog_events"] + approved["catalog_review_events"]:
            row = db.execute("SELECT * FROM events WHERE id=?", (event["id"],)).fetchone()
            if not row or dict(row) != event:
                raise ValueError("settled source publication or approval receipt changed")
        job_id = approved["catalog_review"]["id"]
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        if (not row or dict(row) != approved["catalog_review"] or settled.rows(db,
                "SELECT * FROM attempts WHERE job_id=? ORDER BY id", (job_id,)) != approved["catalog_attempts"]):
            raise ValueError("settled catalog changed its retained review execution")
        catalog.published_edges(db)
        lanes.require_published_descendant(db, approved["published"]["delivery_commit"], current["base_commit"])
        return manifest
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

SETTLED = _settled_policy()

_POLICIES = {AdmissionPolicy.SOURCE: SOURCE, AdmissionPolicy.PACKET: PACKET, AdmissionPolicy.EMPTY: EMPTY, AdmissionPolicy.SETTLED: SETTLED}

def implementation(value):
    """Return the exact immutable implementation for an admission policy."""
    return _POLICIES[AdmissionPolicy(value)]
