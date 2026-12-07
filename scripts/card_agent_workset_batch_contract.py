"""One read-only review prepares several independently admitted worksets."""

import copy
import json

import card_agent_workset_contract as single
from card_agent_review import bounded_text, digest, parse_readonly_job
from card_agent_review_evidence import attachment, binding, decode_attachment, materialize as files
from card_agent_supervisor import evidence

CONTRACT = "card-workset-batch-v1"
POLICY = "card-workset-batch-intake-v1"
PROMPT = "card-agent-workset-batch-prompt-v1.txt"
MAX_ITEMS = 4


def items(plan):
    result = {}
    for entry in plan["evidence"]:
        if not entry["label"].startswith("workset-item-"):
            continue
        decoded = decode_attachment(entry)
        if decoded is None:
            raise ValueError("batch workset requires its retained source envelope")
        child = single.parse_job(json.loads(decoded[1]))
        header, _ = single.context(child)
        if child["base_ref"] != plan["base_ref"] or header["source_id"] in result:
            raise ValueError("batch sources must be distinct and on one accepted base")
        result[header["source_id"]] = child
    if not 1 <= len(result) <= MAX_ITEMS:
        raise ValueError("batch requires one to four worksets")
    return result


def parse_job(value):
    parse_readonly_job(value, CONTRACT, "astra-supervise", "supervisor")
    items(value)
    return value


def make(plans, repo):
    base = plans[0]["base_ref"]
    identity = digest(plans)[:24]
    cards = [card for child in plans for card in single.context(child)[1]["cards"]]
    return parse_job({"contract": CONTRACT, "job_id": "workset-batch-" + identity,
        "base_ref": base, "execution_profile": "astra-supervise", "job_kind": "supervisor",
        "subject": ("Prepare worksets: " + ", ".join(card["name"] for card in cards))[:400],
        "scope": sorted({path for child in plans for path in child["scope"]})[:32],
        "questions": ["Prepare complete, disjoint Luna assignments; group shared foundations before consumers."],
        "evidence": [evidence("batch-context", {"cards": cards, "max_items": MAX_ITEMS,
            "policy": POLICY, "independent_admission": True}), *[
            attachment(f"workset-item-{index}", f"workset-{index}.json", json.dumps(child).encode(),
                       binding(repo, base, base)) for index, child in enumerate(plans)]],
        "lineage_id": "workset-batch-" + identity, "failure_fingerprint": digest(plans)})


def parse_result(value, plan):
    parse_job(plan)
    if not isinstance(value, dict) or set(value) != {"decision", "summary", "items"} or value["decision"] != "planned":
        raise ValueError("batch requires planned decision, summary and items")
    bounded_text(value["summary"], "summary", 2000)
    sources = items(plan)
    results = value["items"]
    if not isinstance(results, list) or len(results) != len(sources):
        raise ValueError("batch result must account for every source once")
    seen = set()
    for item in results:
        if not isinstance(item, dict) or set(item) != {"source_id", "result"}:
            raise ValueError("batch item requires source_id and result")
        if not isinstance(item["source_id"], str) or item["source_id"] not in sources or item["source_id"] in seen:
            raise ValueError("batch source identity changed or repeated")
        seen.add(item["source_id"])
    return value


def preflight(value, plan, repo):
    parse_result(value, plan)
    sources = items(plan)
    failures = []
    for item in value["items"]:
        try:
            single.preflight(item["result"], sources[item["source_id"]], repo)
        except ValueError as error:
            failures.append(f"{item['source_id']}: {error}")
    if failures:
        raise ValueError("\n".join(failures))
    return value


def finalize_preflight(value, plan, repo):
    """After one correction, park invalid items and retain the valid peers."""
    parse_result(value, plan)
    value, sources = copy.deepcopy(value), items(plan)
    for item in value["items"]:
        try:
            single.preflight(item["result"], sources[item["source_id"]], repo)
        except ValueError as error:
            item["result"] = {"decision": "park", "assignment": None,
                "summary": ("Intake preflight still invalid after one correction: " + str(error))[:2000]}
    return value


def preserve_preflight_result(original, corrected, plan, repo):
    # A correction of one item must not rewrite a valid peer's decision/proof.
    try:
        parse_result(original, plan)
    except ValueError:
        return
    new = {item["source_id"]: item["result"] for item in corrected["items"]}
    for item in original["items"]:
        try:
            single.preflight(item["result"], items(plan)[item["source_id"]], repo)
        except ValueError:
            continue
        if new[item["source_id"]] != item["result"]:
            raise ValueError("batch correction changed a valid peer")


def select(plan, result, source_id):
    parse_result(result, plan)
    child = copy.deepcopy(items(plan)[source_id])
    # Admission names the actual shared reviewer. Source identity and exact
    # assignment remain the child's immutable envelope in the parent receipt.
    child["job_id"] = plan["job_id"]
    return child, next(item["result"] for item in result["items"] if item["source_id"] == source_id)


def materialize(plan, directory, *, target_commit, target_tree):
    directory.mkdir()
    return [{**child, "evidence": files(child["evidence"], directory / str(index),
                target_commit=target_commit, target_tree=target_tree)}
            for index, child in enumerate(items(plan).values())]
