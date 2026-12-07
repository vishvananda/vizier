#!/usr/bin/env python3
"""Scaffold independently owned case and support drafts from a card-set audit."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
from card_agent_paths import ROOT


SET_CODE = re.compile(r"^[A-Z0-9]{3}$")
ROUTES = ("A", "B", "C", "D", "E")
DELIVERY_SCOPES = ("card-local", "engine-local", "systemic/publication")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", required=True, type=set_code)
    parser.add_argument("audit", type=Path)
    parser.add_argument("rank", type=int)
    parser.add_argument("slug", type=slug)
    parser.add_argument("--gap", choices=("semantic", "exact"), default="semantic")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--route", choices=ROUTES, required=True)
    parser.add_argument("--delivery-scope", choices=DELIVERY_SCOPES, required=True)
    parser.add_argument("--serialization-owner", default="none")
    parser.add_argument("--reserve", action="append", default=[])
    parser.add_argument("--review-started-at", default=utc_now())
    arguments = parser.parse_args()
    output = arguments.output or (
        ROOT / "target" / "card-sets" / arguments.set_code / "scaffolds"
    )
    return scaffold(
        arguments.set_code,
        arguments.audit,
        arguments.rank,
        arguments.slug,
        output,
        arguments.gap,
        route=arguments.route,
        delivery_scope=arguments.delivery_scope,
        serialization_owner=arguments.serialization_owner,
        reserved_format_boundaries=arguments.reserve,
        review_started_at=arguments.review_started_at,
    )


def batch_main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", required=True, type=set_code)
    parser.add_argument("--route", choices=ROUTES, required=True)
    parser.add_argument("--delivery-scope", choices=DELIVERY_SCOPES, required=True)
    parser.add_argument("--serialization-owner", default="none")
    parser.add_argument("--reserve", action="append", default=[])
    parser.add_argument("--review-started-at", default=utc_now())
    parser.add_argument("--output", type=Path)
    parser.add_argument("audit", type=Path)
    parser.add_argument("slug", type=slug)
    parser.add_argument("oracle_ids", nargs="+")
    arguments = parser.parse_args()
    output = arguments.output or (
        ROOT / "target" / "card-sets" / arguments.set_code / "scaffolds"
    )
    return scaffold_batch(
        arguments.set_code,
        arguments.audit,
        arguments.slug,
        arguments.oracle_ids,
        output,
        route=arguments.route,
        delivery_scope=arguments.delivery_scope,
        serialization_owner=arguments.serialization_owner,
        reserved_format_boundaries=arguments.reserve,
        review_started_at=arguments.review_started_at,
    )


def scaffold(
    set_code_value: str,
    audit: Path,
    rank: int,
    cluster_slug: str,
    output: Path,
    gap_kind: str = "semantic",
    *,
    repository_root: Path = ROOT,
    route: str,
    delivery_scope: str,
    serialization_owner: str = "none",
    reserved_format_boundaries: list[str] | None = None,
    review_started_at: str | None = None,
) -> int:
    set_code_value = set_code(set_code_value)
    report = json.loads(audit.read_text(encoding="utf-8"))
    if report.get("schema_version") != 3:
        raise ValueError("scaffolding requires audit schema 3")
    collection_name = "semantic_clusters" if gap_kind == "semantic" else "ranked_gaps"
    cluster = next(
        (item for item in report[collection_name] if item["rank"] == rank), None
    )
    if cluster is None:
        raise ValueError(f"audit has no {gap_kind} gap {rank}")
    cards_by_id = {card["oracle_id"]: card for card in report["cards"]}
    destination = output / cluster_slug
    destination.mkdir(parents=True, exist_ok=False)
    review_started_at = review_started_at or utc_now()
    validate_scope(route, delivery_scope, serialization_owner, review_started_at)

    foundation = destination / "compliance" / "cases" / "foundation" / f"TODO-{cluster_slug}"
    foundation_identity = f"foundation.TODO_{cluster_slug.replace('-', '_')}"
    write_pair(foundation, foundation_identity, "foundation", cluster)
    for clustered_card in cluster["blocked_cards"]:
        card = cards_by_id[clustered_card["oracle_id"]]
        card_slug = slug(card["name"])
        pair = destination / "compliance" / "cases" / "sets" / set_code_value / card_slug
        set_identity = f"set.{set_code_value}.TODO_{card_slug.replace('-', '_')}"
        write_pair(
            pair,
            set_identity,
            "set",
            cluster,
            card,
        )
        write_support_draft(
            destination,
            repository_root,
            set_code_value,
            card,
            foundation_identity,
            set_identity,
        )
    write_verification(
        destination,
        set_code_value,
        cluster_slug,
        gap_kind,
        cluster,
        cards_by_id,
        route,
        delivery_scope,
        serialization_owner,
        reserved_format_boundaries or [],
        review_started_at,
    )
    write_batch_close_template(
        destination,
        cluster_slug,
        [cards_by_id[item["oracle_id"]] for item in cluster["blocked_cards"]],
        route,
        delivery_scope,
        review_started_at,
    )
    shown = destination.relative_to(repository_root) if destination.is_relative_to(repository_root) else destination
    print(f"scaffolded {len(cluster['blocked_cards']) + 1} case pairs in {shown}")
    return 0


def scaffold_batch(
    set_code_value: str,
    audit: Path,
    batch_slug: str,
    oracle_ids: list[str],
    output: Path,
    *,
    repository_root: Path = ROOT,
    route: str,
    delivery_scope: str,
    serialization_owner: str = "none",
    reserved_format_boundaries: list[str] | None = None,
    review_started_at: str | None = None,
) -> int:
    code = set_code(set_code_value)
    report = json.loads(audit.read_text(encoding="utf-8"))
    if report.get("schema_version") != 3:
        raise ValueError("scaffolding requires audit schema 3")
    if not oracle_ids or len(oracle_ids) != len(set(oracle_ids)):
        raise ValueError("batch scaffold requires unique Oracle IDs")
    cards_by_id = {card["oracle_id"]: card for card in report["cards"]}
    unknown = [oracle_id for oracle_id in oracle_ids if oracle_id not in cards_by_id]
    if unknown:
        raise ValueError(f"audit has no Oracle ID {unknown[0]}")
    review_started_at = review_started_at or utc_now()
    validate_scope(route, delivery_scope, serialization_owner, review_started_at)
    destination = output / batch_slug
    destination.mkdir(parents=True, exist_ok=False)
    cards = [cards_by_id[oracle_id] for oracle_id in oracle_ids]
    cluster = {"semantic_fragments": ["existing-composition"]}
    for card in cards:
        card_slug = slug(card["name"])
        set_identity = f"set.{code}.TODO_{card_slug.replace('-', '_')}"
        pair = destination / "compliance" / "cases" / "sets" / code / card_slug
        write_pair(pair, set_identity, "set", cluster, card)
        write_support_draft(
            destination, repository_root, code, card, None, set_identity
        )
    write_batch_verification(
        destination,
        code,
        batch_slug,
        cards,
        route,
        delivery_scope,
        serialization_owner,
        reserved_format_boundaries or [],
        review_started_at,
    )
    write_batch_close_template(
        destination, batch_slug, cards, route, delivery_scope, review_started_at
    )
    shown = (
        destination.relative_to(repository_root)
        if destination.is_relative_to(repository_root)
        else destination
    )
    print(f"scaffolded {len(cards)} card case pairs in {shown}")
    return 0


def write_pair(
    path: Path,
    identity: str,
    scope: str,
    cluster: dict,
    card: dict | None = None,
) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    title = "shared semantic matrix" if card is None else card["name"]
    cluster_tag = "+".join(cluster.get("semantic_fragments", [])) or cluster.get("gap_kind", "unknown")
    source = "\n".join(
        [
            "compliance = 3;",
            f'id = "{identity}";',
            f'case = "TODO: {title}";',
            'rules = "mcr-2026-08-07";',
            'oracle = "oracle-2026-08-22";',
            "defaults = isolated_action_v3;",
            f'tags = ["{scope}", "TODO:{cluster_tag}"];',
            'covers = ["TODO"];',
            "",
            "definitions {",
            "  // TODO: smallest typed shared definitions.",
            "}",
            "",
            "state {",
            "  // TODO: only state required to prove this behavior.",
            "}",
            "",
            "actions {",
            (
                "  // TODO: only actions proving this composition; put checkpoint/replay "
                "matrices in the foundation when a contract changes."
            ),
            "}",
            "",
        ]
    )
    expectation = "\n".join(
        [
            "# Intentionally incomplete: choose typed assertions before moving this pair into compliance/cases.",
            "# Do not infer expected results from the importer audit.",
            "",
        ]
    )
    path.with_suffix(".mtg.template").write_text(source, encoding="utf-8")
    path.with_suffix(".check.template").write_text(expectation, encoding="utf-8")


def write_support_draft(
    destination: Path,
    repository_root: Path,
    set_code_value: str,
    card: dict,
    foundation_identity: str | None,
    set_identity: str,
) -> None:
    oracle_id = card["oracle_id"]
    relative = Path("fixtures") / "card-support" / set_code_value / "cards" / oracle_id[:2] / f"{oracle_id}.json"
    checked = repository_root / relative
    if checked.is_file():
        record = json.loads(checked.read_text(encoding="utf-8"))
    else:
        record = {
            "schema": 2,
            "name": card["name"],
            "oracle_id": oracle_id,
            "collector_numbers": [],
            "import_status": "unsupported",
            "verification_status": "pending",
            "foundation_cases": [],
            "set_cases": [],
        }
    record["foundation_cases"] = [foundation_identity] if foundation_identity else []
    record["set_cases"] = [set_identity]
    support_path = destination / relative.with_suffix(".json.template")
    support_path.parent.mkdir(parents=True, exist_ok=True)
    support_path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")


def write_verification(
    destination: Path,
    set_code_value: str,
    cluster_slug: str,
    gap_kind: str,
    cluster: dict,
    cards_by_id: dict[str, dict],
    route: str,
    delivery_scope: str,
    serialization_owner: str,
    reserved_format_boundaries: list[str],
    review_started_at: str,
) -> None:
    lines = [
        "verification_version = 3",
        f"set_code = {json.dumps(set_code_value)}",
        f"cluster = {json.dumps(cluster_slug)}",
        f"gap_kind = {json.dumps(gap_kind)}",
        f"audit_rank = {cluster['rank']}",
        f"provisional_route = {json.dumps(cluster['provisional_route'])}",
        f"route = {json.dumps(route)}",
        f"delivery_scope = {json.dumps(delivery_scope)}",
        f"representation_review_started_at = {json.dumps(review_started_at)}",
        f"serialization_owner = {json.dumps(serialization_owner)}",
        f"reserved_format_boundaries = {json.dumps(reserved_format_boundaries)}",
        f"complete_unlock_count = {cluster['complete_unlock_count']}",
        'foundation_case = "TODO"',
        'canonical_rendering = "pending"',
        'effective_rendering = "pending"',
        "",
    ]
    if gap_kind == "semantic":
        lines.append(f"semantic_fragments = {json.dumps(cluster['semantic_fragments'])}")
    else:
        lines.extend(
            [
                f"diagnostic_kind = {json.dumps(cluster['gap_kind'])}",
                f"ability_clause = {json.dumps(cluster['normalized_template'])}",
            ]
        )
    lines.append("")
    for clustered_card in cluster["blocked_cards"]:
        card = cards_by_id[clustered_card["oracle_id"]]
        lines.extend(
            [
                "[[cards]]",
                f"name = {json.dumps(card['name'])}",
                f"oracle_id = {json.dumps(card['oracle_id'])}",
                f"provisional_route = {json.dumps(card['provisional_route'])}",
                f"route = {json.dumps(route)}",
                f"blocker_count = {len(card['blockers'])}",
                'verification_status = "pending"',
                'set_case = "TODO"',
                'focused_evidence_elapsed_seconds = "pending"',
                "",
            ]
        )
        for blocker in card["blockers"]:
            lines.extend(
                [
                    "[[cards.blockers]]",
                    f"gap_kind = {json.dumps(blocker['gap_kind'])}",
                    f"ability_clause = {json.dumps(blocker['ability_clause'])}",
                    f"provisional_route = {json.dumps(blocker['provisional_route'])}",
                    f"semantic_fragments = {json.dumps(blocker['semantic_fragments'])}",
                    f"likely_primitives = {json.dumps(blocker['likely_primitives'])}",
                    "",
                ]
            )
    (destination / "verification.conf").write_text("\n".join(lines), encoding="utf-8")


def write_batch_close_template(
    destination: Path,
    cluster_slug: str,
    cards: list[dict],
    route: str,
    delivery_scope: str,
    review_started_at: str,
) -> None:
    lines = [
        f"# {cluster_slug} batch close",
        "",
        f"Representation review started: `{review_started_at}`",
        "Batch closed: `TODO`",
        "Start head: `TODO`",
        "End head: `TODO`",
        "Cache state: `TODO`",
        "",
        "| Card | Route | Delivery scope | Focused evidence (s) | Set case | Rendering |",
        "|---|---|---|---:|---|---|",
    ]
    for card in cards:
        lines.append(
            f"| {card['name']} | {route} | {delivery_scope} | TODO | TODO | TODO |"
        )
    lines.extend(
        [
            "",
            "Record the focused gate's measured evidence time for every card before publication.",
            "",
            "## Throughput evidence",
            "",
            "| Stage | Wall (s) | Build/preparation (s) | Test execution (s) | Reruns | Evidence |",
            "|---|---:|---:|---:|---:|---|",
            "| Audit and scaffold | TODO | TODO | TODO | TODO | TODO |",
            "| Shared foundation | TODO | TODO | TODO | TODO | TODO |",
            "| Card consumers and cases | TODO | TODO | TODO | TODO | TODO |",
            "| Focused gates | TODO | TODO | TODO | TODO | TODO |",
            "| Merge or rebase repair | TODO | TODO | TODO | TODO | TODO |",
            "| Publication refresh | TODO | TODO | TODO | TODO | TODO |",
            "| Full verification | TODO | TODO | TODO | TODO | TODO |",
            "",
            "Record failed and repeated gates with their cause. Use `unavailable` for data that was not captured.",
            "Keep cold, source-edited and restored-cache samples separate. Copy build and test times from the gate JSON.",
            "Report publication-window minutes/card and cards/hour, plus per-route focused median/p95 and sample counts.",
            "Amortize each foundation across its named consumers separately; do not charge the whole foundation to each card.",
            "",
            "## Performance evidence",
            "",
            "| Work family / immutable input | Binary hash and counter process | Mode / cache state | Before / after | Checked reference / limits |",
            "|---|---|---|---|---|",
            "| TODO or unchanged runtime with reason | TODO | TODO | TODO | TODO |",
            "",
            "Select affected workloads from process section 2.5. Include candidate/cache/work counters and peak/retained heap where affected.",
            "Measure uninstrumented timing separately from allocations. Launcher retired instructions exclude child processes.",
            "Retain the exact test inventory, complete raw adapter-result equivalence for runner changes, and individual timing limits.",
            "For cache changes, record the complete key, storage bound, invalidation and fresh/checked-reference evidence.",
            "",
            "## Consolidation review",
            "",
            "| Semantic addition or extension | Consumers | Shared owner | Consolidation result |",
            "|---|---|---|---|",
            "| TODO | TODO | TODO | TODO |",
            "",
            "For boundary cases, record the preceding stable phase and remove incidental turn-advance combat.",
            "For mana-production witnesses, declare an empty or constrained initial pool so first-cast convenience cannot fund the consumer.",
            "For replacement or retrieval effects, assert the positive result as well as the suppressed action.",
            "For keyword grants, name the behavioral witness; for multi-action rejections, verify the intended final rejection point and a legal control.",
            "For created tokens, check the produced object's keywords through production execution; reuse the shared keyword matrix without expanding the card case.",
            "For native state/action variants, share immutable cardpacks only after checking typed definition equality; retain separate game execution, replay, and outcome assertions.",
            "For nested effects and generated abilities, verify census traversal of every payload and owner, with a regression for the new container.",
            "For multi-part continuous effects, trace one committed effect identity, shared provenance, bounded per-part captures, and group retirement; keep separate requests independent.",
            "For query/selector operands, name the shared tag decoder and test unknown tags in evaluation and rendering while preserving existing encodings.",
            "For shared state reads, compare IR query and characteristic-expression callers, including defaults, explicit zero, slot/history selection, and last-known snapshots.",
            "For delayed work, separate immediate effects, captures, registration conditions, cancellation, timing, and payload; test crossed payload/timing combinations and source-blind rendering of the linked program.",
            "For scheduled steps, cross step and player scope: pass the other player's matching step before the controller's, assert trigger and payload, and compare checked execution and checkpoint restoration.",
            "Keep fixture activation timing and scheduled payloads separate from immediate operations; test Oracle parity, reject unsupported combinations, and preserve unchanged input identity when replacing a versioned alias.",
            "After changing catalog ability owners or links, finish assembly to rebuild indexes before rendering or encoding.",
            "Summarize route corrections, late clauses, merge repairs, versions, publication churn, and process changes.",
            "For systemic changes, record foundation validation, shard admission, and aggregate publication as separate phases; do not combine --systemic with --promote.",
            "",
        ]
    )
    (destination / "batch-close.md.template").write_text("\n".join(lines), encoding="utf-8")


def write_batch_verification(
    destination: Path,
    set_code_value: str,
    batch_slug: str,
    cards: list[dict],
    route: str,
    delivery_scope: str,
    serialization_owner: str,
    reserved_format_boundaries: list[str],
    review_started_at: str,
) -> None:
    lines = [
        "verification_version = 3",
        f"set_code = {json.dumps(set_code_value)}",
        f"cluster = {json.dumps(batch_slug)}",
        'gap_kind = "named-batch"',
        f"route = {json.dumps(route)}",
        f"delivery_scope = {json.dumps(delivery_scope)}",
        f"representation_review_started_at = {json.dumps(review_started_at)}",
        f"serialization_owner = {json.dumps(serialization_owner)}",
        f"reserved_format_boundaries = {json.dumps(reserved_format_boundaries)}",
        'canonical_rendering = "pending"',
        'effective_rendering = "pending"',
        "",
    ]
    for card in cards:
        lines.extend(
            [
                "[[cards]]",
                f"name = {json.dumps(card['name'])}",
                f"oracle_id = {json.dumps(card['oracle_id'])}",
                f"provisional_route = {json.dumps(card['provisional_route'])}",
                f"route = {json.dumps(route)}",
                f"blocker_count = {len(card['blockers'])}",
                'verification_status = "pending"',
                'set_case = "TODO"',
                'focused_evidence_elapsed_seconds = "pending"',
                "",
            ]
        )
    (destination / "verification.conf").write_text("\n".join(lines), encoding="utf-8")


def validate_scope(
    route: str, delivery_scope: str, serialization_owner: str, review_started_at: str
) -> None:
    if route not in ROUTES or delivery_scope not in DELIVERY_SCOPES:
        raise ValueError("scaffold requires an actual route and delivery scope")
    if not serialization_owner.strip() or not review_started_at.strip():
        raise ValueError("scaffold requires serialization ownership and review start")


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def set_code(value: str) -> str:
    result = value.upper()
    if not SET_CODE.fullmatch(result):
        raise argparse.ArgumentTypeError("set code must be three letters or digits")
    return result


def slug(value: str) -> str:
    result = re.sub(r"[^a-z0-9]+", "-", value.lower()).strip("-")
    if not result:
        raise argparse.ArgumentTypeError("slug must contain a letter or digit")
    return result


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(error)
        raise SystemExit(2) from error
