"""Standing approval for fresh packets, spent only at published boundaries.

The activation event does not change parent configuration. The ordinary packet
admission event is the spend receipt, committed with jobs and the cohort reserve.
"""

from contextlib import closing
import json
from pathlib import Path

from card_agent_lane_admission import PACKET as packets
adoption, continuation, lanes, sources, store = (packets.adoption, packets.continuation,
                                                  packets.lanes, packets.sources, packets.store)

CONTRACT = "card-lane-packet-policy-v1"
ACTIVATED = "lane-packet-policy-activated"


def _approval(value):
    if not isinstance(value, dict) or set(value) != {
            "sets", "max_cards", "max_additional_cohorts", "approved_by", "reason"}:
        raise ValueError("packet policy requires exact sets, card/cohort bounds and approval")
    packets._approval({key: item for key, item in value.items() if key != "max_additional_cohorts"})
    if value["max_cards"] > 12:
        raise ValueError("standing packet policy permits at most twelve cards per cohort")
    if type(value["max_additional_cohorts"]) is not int or not 1 <= value["max_additional_cohorts"] <= 24:
        raise ValueError("standing packet policy requires one to twenty-four additional cohorts")


def _parent_binding(parent):
    return {key: parent[key] for key in ("id", "initial_base", "target_epochs")}


def active(db, database, lane_id, authority):
    """Read one exact activation; a second activation cannot reset its spend."""
    parent = lanes._parent(db, authority)
    rows = db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? ORDER BY id",
                      (lane_id, ACTIVATED)).fetchall()
    if not rows:
        return None
    if len(rows) != 1:
        raise ValueError("lane has more than one standing packet policy")
    row = rows[0]
    try:
        value = json.loads(row["payload_json"])
        manifest = value["manifest"]
        _approval(manifest["approval"])
        if (set(value) != {"manifest", "policy_sha256"} or sources.digest(manifest) != value["policy_sha256"]
                or set(manifest) != {"contract", "database", "repo", "snapshot", "parent", "lane_id",
                    "activation_generation", "activation_base", "source_digests", "source_receipts", "catalog_inputs", "approval"}
                or manifest["contract"] != CONTRACT or manifest["database"] != str(Path(database).resolve())
                or manifest["parent"] != _parent_binding(parent) or manifest["lane_id"] != lane_id
                or type(manifest["activation_generation"]) is not int or manifest["activation_generation"] < 1
                or not isinstance(manifest["source_digests"], dict) or not isinstance(manifest["source_receipts"], list)
                or not all(isinstance(manifest[key], str) for key in ("repo", "snapshot", "activation_base"))):
            raise ValueError("standing packet policy receipt or parent binding changed")
    except (KeyError, TypeError) as error:
        raise ValueError("invalid standing packet policy receipt shape") from error
    return {"event_id": row["id"], **value}


def _pins(db, database, saved, manifest):
    expected = {code: saved["source_digests"].get(code) for code in manifest["approval"]["sets"]}
    if (saved["generation"] < manifest["activation_generation"] or expected != manifest["source_digests"]
            or packets._source_receipts(db, database, saved, manifest["approval"]["sets"]) != manifest["source_receipts"]):
        raise ValueError("standing packet policy source pins or admission receipts changed")


def activate(database, repo, snapshot, *, lane_id, generation, authority, approval):
    _approval(approval)
    with closing(adoption._open(database)) as db:
        db.execute("BEGIN")
        saved = lanes.require_lane(db, lane_id, generation, authority)
        previous = active(db, database, lane_id, authority)
        if previous:
            manifest = previous["manifest"]
            _pins(db, database, saved, manifest)
            if (manifest["approval"] != approval or manifest["repo"] != str(Path(repo).resolve())
                    or manifest["snapshot"] != str(Path(snapshot).resolve())):
                raise ValueError("standing packet policy already activated; cannot renew or change its allowance")
            return {"status": "already-active", **previous}
        parent = lanes._parent(db, authority)
        remaining = continuation.budget(db, authority)
        if approval["max_cards"] > packets.lane_cohort(db, lane_id, generation)["max_cards"]:
            raise ValueError("packet policy exceeds the retained lane card allowance")
        if parent["target_epochs"] > 24 or approval["max_additional_cohorts"] > remaining["remaining_epochs"]:
            raise ValueError("packet policy exceeds the remaining parent cohort allowance")
        receipts = packets._source_receipts(db, database, saved, approval["sets"])
        lanes._accepted_base(db, parent, parent["current_base"])
        inputs, _, _ = sources.catalog_pool(repo, parent["current_base"], snapshot, approval["sets"])
        pins = {code: saved["source_digests"][code] for code in approval["sets"]}
        if any(value != inputs["source_digest"] for value in pins.values()):
            raise ValueError("packet policy catalog snapshot differs from approved source pins")
        manifest = {"contract": CONTRACT, "database": str(Path(database).resolve()),
            "repo": str(Path(repo).resolve()), "snapshot": str(Path(snapshot).resolve()),
            "parent": _parent_binding(parent), "lane_id": lane_id, "activation_generation": generation,
            "activation_base": parent["current_base"], "source_digests": pins, "source_receipts": receipts,
            "catalog_inputs": inputs, "approval": approval}
        value = {"manifest": manifest, "policy_sha256": sources.digest(manifest)}
        db.rollback()
        with db:
            db.execute("BEGIN IMMEDIATE")
            current = lanes.require_lane(db, lane_id, generation, authority)
            current_parent = lanes._parent(db, authority)
            if (active(db, database, lane_id, authority) is not None
                    or _parent_binding(current_parent) != manifest["parent"]
                    or current_parent["current_base"] != manifest["activation_base"]):
                raise ValueError("packet policy activation boundary changed")
            _pins(db, database, current, manifest)
            if approval["max_cards"] > packets.lane_cohort(db, lane_id, generation)["max_cards"]:
                raise ValueError("packet policy exceeds the retained lane card allowance")
            remaining = continuation.budget(db, authority, initialize=True)
            if approval["max_additional_cohorts"] > remaining["remaining_epochs"]:
                raise ValueError("packet policy exceeds the remaining parent cohort allowance")
            event_id = store.record_event(db, "lane", lane_id, ACTIVATED, value)
            return {"status": "active", "event_id": event_id, **value}


def spends(db, policy):
    """Failed/parked jobs never remove their atomic admission spend."""
    binding = {key: policy[key] for key in ("event_id", "policy_sha256")}
    result = []
    for row in db.execute("SELECT * FROM events WHERE event_type=? "
            "AND json_extract(payload_json,'$.manifest.policy.event_id')=? ORDER BY id", (packets.EVENT, policy["event_id"])):
        receipt = json.loads(row["payload_json"])
        manifest = receipt["manifest"]
        from card_agent_lane_terminal_cohort import CONTRACT as TERMINAL
        if manifest.get("contract") not in {packets.CONTRACT, TERMINAL}:
            raise ValueError("standing packet spend has an unknown admission contract")
        saved = manifest["boundary"]["lane"]
        checksum = receipt["manifest_sha256"]
        reservations = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type=? AND json_extract(payload_json,'$.packet_admission_sha256')=?",
            (saved["id"], continuation.RESERVED, checksum)).fetchall()
        reserve = json.loads(reservations[0][0]) if len(reservations) == 1 else {}
        if (sources.digest(manifest) != checksum or manifest.get("policy") != binding
                or row["entity_type"] != "lane" or row["entity_id"] != policy["manifest"]["lane_id"]
                or saved["id"] != row["entity_id"] or saved["authority"] != policy["manifest"]["parent"]["id"]
                or receipt["generation"] != saved["generation"] + 1
                or reserve.get("generation") != receipt["generation"] or reserve.get("packet_policy") != binding
                or reserve.get("discovered_sources") != receipt["job_ids"]
                or receipt["generation"] in result):
            raise ValueError("standing packet policy spend lost its exact admission/reservation receipt")
        result.append(receipt["generation"])
    if len(result) > policy["manifest"]["approval"]["max_additional_cohorts"]:
        raise ValueError("standing packet policy exceeded its immutable allowance")
    return result


def require_binding(db, database, saved, approval, binding):
    if (not isinstance(binding, dict) or set(binding) != {"event_id", "policy_sha256"}
            or type(binding["event_id"]) is not int):
        raise ValueError("fresh packet requires an exact typed standing policy binding")
    policy = active(db, database, saved["id"], saved["authority"])
    if not policy or binding != {key: policy[key] for key in ("event_id", "policy_sha256")}:
        raise ValueError("fresh packet does not bind its exact standing policy")
    manifest = policy["manifest"]
    _pins(db, database, saved, manifest)
    if approval != {key: value for key, value in manifest["approval"].items() if key != "max_additional_cohorts"}:
        raise ValueError("fresh packet approval differs from its standing policy")
    if len(spends(db, policy)) >= manifest["approval"]["max_additional_cohorts"]:
        raise packets.Held("policy-exhausted", "standing packet policy consumed its cohort allowance")
    return policy


def tick(database, *, lane_id, generation, authority):
    """One non-model preparation/admission; invalid proof remains a failure."""
    try:
        with closing(adoption._open(database, readonly=True)) as db:
            db.execute("BEGIN")
            saved = lanes.require_lane(db, lane_id, generation, authority)
            from card_agent_lane_drain import held
            stopped=held(db,lane_id,generation,authority)
            if stopped:
                return stopped
            policy = active(db, database, lane_id, authority)
            if policy is None:
                return {"status": "held", "reason": "inactive"}
            manifest = policy["manifest"]
            binding = {key: policy[key] for key in ("event_id", "policy_sha256")}
            approval = {key: value for key, value in manifest["approval"].items() if key != "max_additional_cohorts"}
            require_binding(db, database, saved, approval, binding)
            admission = packets
            if saved["phase"] != "published":
                if packets.lane_cohort(db, lane_id, generation)["status"] != "cohort-exhausted":
                    return {"status": "held", "reason": "not-published"}
                from card_agent_workset_batch import cohort_pending
                if cohort_pending(db, lane_id, generation):
                    return {"status": "held", "reason": "draining"}
                import card_agent_lane_terminal_cohort as admission
                if admission.enabled(db, database, lane_id, authority) is None:
                    return {"status": "held", "reason": "not-published"}
            if lanes.live_lane_leases(db, lane_id):
                return {"status": "held", "reason": "draining"}
            if not continuation.budget(db, authority)["remaining_epochs"]:
                return {"status": "held", "reason": "parent-budget"}
        prepared = admission.plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]),
            lane_id=lane_id, generation=generation, authority=authority, approval=approval, policy=binding)
        result = admission.apply(database, prepared)
        return {key: value for key, value in result.items() if key != "manifest"}
    except packets.Held as held:
        return held.report
