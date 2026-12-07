"""Recognize a retained publication-to-next-cohort polling race."""

from contextlib import closing
import json

import card_agent_lanes as lanes
import card_agent_lane_publication as publication
import card_agent_store as store
from card_agent_lane_continuation import BUDGET, RESERVED


def advanced(database, authority, saved):
    """Return the new generation only for an exact checked cohort transition."""
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        parent = lanes._parent(db, authority, include_paused=True)
        current = lanes.lane(db, saved["id"])
        if current["authority"] != authority or saved["authority"] != authority:
            raise ValueError("lane authority changed during parent polling")
        if current["generation"] == saved["generation"]:
            return None
        if current["generation"] != saved["generation"] + 1:
            raise ValueError("unexplained lane generation change during parent polling")
        rows = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.generation')=?", (saved["id"], RESERVED, current["generation"])).fetchall()
        if len(rows) != 1:
            raise ValueError("advanced lane lacks its exact cohort reservation")
        value = json.loads(rows[0][0])
        changes = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type='lane-base-advanced' AND json_extract(payload_json,'$.generation')=?",
            (saved["id"], current["generation"])).fetchall()
        if len(changes) != 1 or json.loads(changes[0][0]) != {"previous_generation": saved["generation"],
                "generation": current["generation"], "previous_base": saved["base_commit"], "base_commit": current["base_commit"]}:
            raise ValueError("advanced lane lacks its exact baseline transition")
        budget = db.execute("SELECT * FROM events WHERE id=? AND entity_type='canary' AND entity_id=? AND event_type=?",
                            (value.get("budget_event_id"), authority, BUDGET)).fetchone()
        if value.get("terminal_cohort_contract") is not None:
            from card_agent_lane_terminal_cohort import CONTRACT, require_transition
            if (value["terminal_cohort_contract"] != CONTRACT or not budget
                    or json.loads(budget["payload_json"]).get("target_epochs") != parent["target_epochs"]):
                raise ValueError("advanced terminal cohort differs from its retained budget")
            require_transition(db, database, authority, saved, current, value)
            lanes._accepted_base(db, parent, current["base_commit"])
            return {"status": "generation-advanced", "lane_id": current["id"], "generation": current["generation"],
                    "previous_generation": saved["generation"]}
        if value.get("settled_cohort_contract") is not None:
            from card_agent_lane_settled_admission import CONTRACT, require_transition
            if (value["settled_cohort_contract"] != CONTRACT or not budget
                    or json.loads(budget["payload_json"]).get("target_epochs") != parent["target_epochs"]):
                raise ValueError("advanced settled cohort differs from its retained budget")
            require_transition(db, database, authority, saved, current, value)
            lanes._accepted_base(db, parent, current["base_commit"])
            return {"status": "generation-advanced", "lane_id": current["id"], "generation": current["generation"],
                    "previous_generation": saved["generation"]}
        if value.get("empty_cohort_contract") is not None:
            from card_agent_lane_empty_admission import CONTRACT, require_transition
            if (value["empty_cohort_contract"] != CONTRACT or not budget
                    or json.loads(budget["payload_json"]).get("target_epochs") != parent["target_epochs"]):
                raise ValueError("advanced empty cohort differs from its retained budget")
            require_transition(db, database, authority, saved, current, value)
            lanes._accepted_base(db, parent, current["base_commit"])
            return {"status": "generation-advanced", "lane_id": current["id"], "generation": current["generation"],
                    "previous_generation": saved["generation"]}
        proof = publication._ready_proof(db, saved, value.get("build_id"))
        expected = {"authority": authority, "lane_id": saved["id"], "previous_generation": saved["generation"],
            "generation": current["generation"], "previous_base": saved["base_commit"], "base_commit": current["base_commit"],
            "source_digests": current["source_digests"], "build_id": proof["id"], "epoch_id": proof["epoch_id"],
            "delivery_commit": proof["delivery_commit"]}
        published = db.execute("SELECT p.* FROM lane_publications p JOIN artifacts a ON a.digest=p.receipt_digest "
            "WHERE p.token=? AND p.status='published'", (value.get("publication_token"),)).fetchone()
        event = db.execute("SELECT * FROM events WHERE id=? AND entity_type='lane' AND entity_id=? AND event_type='lane-published'",
                           (value.get("publication_event_id"), saved["id"])).fetchone()
        if (any(value.get(key) != item for key, item in expected.items()) or not budget
                or json.loads(budget["payload_json"]).get("target_epochs") != parent["target_epochs"]
                or not published or (published["lane_id"], published["generation"], published["build_id"], published["receipt_digest"]) != (
                    saved["id"], saved["generation"], proof["id"], value.get("receipt_digest"))
                or not event or json.loads(event["payload_json"]) != {"token": published["token"],
                    "generation": saved["generation"], "delivery_commit": proof["delivery_commit"], "receipt_digest": published["receipt_digest"]}):
            raise ValueError("advanced lane differs from its retained publication boundary")
        lanes._accepted_base(db, parent, current["base_commit"])
        lanes.require_published_descendant(db, proof["delivery_commit"], current["base_commit"])
        if saved["source_digests"] != current["source_digests"]:
            from card_agent_lane_source_admission import EVENT, digest
            added = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
                "AND json_extract(payload_json,'$.manifest_sha256')=?", (saved["id"], EVENT, value.get("source_admission_sha256"))).fetchone()
            manifest = json.loads(added[0])["manifest"] if added else None
            if (not manifest or digest(manifest) != value.get("source_admission_sha256")
                    or any(manifest["boundary"]["lane"][key] != saved[key] for key in ("id", "authority", "generation", "base_commit", "source_digests"))
                    or current["source_digests"] != {**saved["source_digests"], **{code: manifest["inputs"]["source_digest"] for code in manifest["approval"]["sets"]}}):
                raise ValueError("advanced lane source pins lack their checked additive receipt")
        return {"status": "generation-advanced", "lane_id": current["id"], "generation": current["generation"],
                "previous_generation": saved["generation"]}
