#!/usr/bin/env python3
"""Build bounded implementation context for one reviewed card-agent job."""

from __future__ import annotations

from pathlib import Path
import re


MAX_BYTES = 40 * 1024
MAX_OWNER_LINES = 36
MAX_CASE_LINES = 90
MAX_TERMS = 20
OWNER_BUDGET = 24 * 1024
ROUNDTRIP_BUDGET = 31 * 1024
REQUIRED_CASE_BUDGET = 35 * 1024
REGENERATION_CASE = "foundation.effects.regeneration_replaces_destruction"
GAME_OWNER = "crates/vizier-magic/src/game/"
CHECKPOINT_OWNER = "crates/vizier-magic-wire/src/wire/checkpoint"
CONTINUATION_EXAMPLE_BUDGET = 3 * 1024
PROOF_BUDGET = 6 * 1024
PROVEN_FEATURES = "policy/proven-features.json"


def build_implementation_context(root: Path, job: dict) -> str:
    terms = context_terms(job)
    identifiers = owner_identifiers(job)
    sections = [
        "# Execution notes",
        "\n".join(
            (
                "Edit only the granted production, test, and compliance source paths.",
                "Use `foundation-cases ORACLE_ID CASE_ID...` to select existing per-card proof; `check` regenerates evidence hashes.",
                "Use `read` only if an exact granted owner excerpt below is insufficient.",
                "Do not search the repository; the examples below are selected deterministically.",
                "Copy assigned case IDs exactly, including hyphens. Do not derive them from names.",
                "Set `controlled_since = before_current_turn;` when a creature must be ready to attack/use {T}.",
                "Use `mana A = { green: 1 };` for payment setup; `.check` zones use `battlefield`, `A.hand`, or `A.graveyard`.",
                "Use separate card_types and subtypes facts. Copy existing actions/facts; never invent commands or hidden-state checks.",
                "Prove generated mana by spending it on a spell, as in the mana-payment examples.",
                "Do not guess mana-pool expectation fields. Unspent-mana observations are not check syntax.",
                "A passing parser/audit is not a passing test. Wait for `check` to exit successfully.",
                "Use `check-status` while a check runs; do not audit or abandon until it finishes. Printed ability numbers include keyword abilities before activations.",
                "Owner-approved Rust timing policy: 10s hard ceiling, 2s advisory target. Retain slow timings; defer target-only optimization. Validators migrate older source gates.",
            )
        ),
        "# Exact assigned case IDs",
        "\n".join(f"{card['case_path']}: id = \"{card['case_id']}\";" for card in job["cards"]),
    ]
    if uses_regeneration(job):
        sections.insert(2, f"For regeneration, reuse {REGENERATION_CASE}: "
                        "activate, cast a typed destruction spell, then check battlefield, tapped and damage. "
                        "There is no raw destroy action or regeneration_shields fact.")
    sections.extend(continuation_context(root, job))
    sections.extend(registered_proof(root, job))
    sections.append("# Exact owner excerpts")
    owner_count = 0
    omitted_owners = 0
    for relative in job["path_grant"]["exact"]:
        path = root / relative
        if not path.is_file() or path.suffix != ".rs":
            continue
        excerpt = relevant_excerpt(path, terms, MAX_OWNER_LINES, identifiers)
        if excerpt:
            addition = [f"## {relative}", excerpt]
            if rendered_size([*sections, *addition]) > OWNER_BUDGET:
                omitted_owners += 1
                continue
            sections.extend(addition)
            owner_count += 1
    if owner_count == 0:
        sections.append("(no existing granted Rust owner files)")
    elif omitted_owners:
        sections.append(
            f"[{omitted_owners} additional granted Rust owners omitted; use bounded `read`]"
        )

    sections.append("# Read-only roundtrip API examples")
    roundtrip_examples = read_only_roundtrip_examples(root, job)
    if roundtrip_examples:
        for path, excerpt in roundtrip_examples:
            addition = [f"## {path.relative_to(root).as_posix()}", excerpt]
            if rendered_size([*sections, *addition]) <= ROUNDTRIP_BUDGET:
                sections.extend(addition)
    else:
        sections.append("(none)")

    required_cases = existing_required_cases(root, job)
    sections.append("# Required existing evidence examples")
    if required_cases:
        for path in required_cases[:2]:
            addition = case_example(root, path)
            if rendered_size([*sections, *addition]) <= REQUIRED_CASE_BUDGET:
                sections.extend(addition)
    else:
        sections.append("(none)")

    sections.append("# Similar canonical case examples")
    examples = similar_cases(root, job, terms, excluded=set(required_cases))
    if examples:
        for path in examples[:2]:
            addition = case_example(root, path)
            if rendered_size([*sections, *addition]) > MAX_BYTES:
                break
            sections.extend(addition)
    else:
        sections.append("(none)")

    rendered = "\n\n".join(sections) + "\n"
    if len(rendered.encode("utf-8")) > MAX_BYTES:
        raise ValueError("implementation context exceeds 40 KiB")
    return rendered


def registered_proof(root: Path, job: dict) -> list[str]:
    """The proof of every registered feature the assigned cards name, for `foundation-cases`.

    A harvest packet is admitted because every shared rule its cards name is registered with proof, and its
    contract says so, but its assignment lists no foundation cases and the notes forbid searching. Packet
    12eb8bd2 (2026-10-23, five bounce lands) found no proof to select, tried a sibling's set case, and
    returned needs_foundation, though `foundation.land_entry_return.*` and `enters-tapped` proved both rules.
    """
    import card_agent_proven_features as proven_features

    path = root / PROVEN_FEATURES
    if not path.is_file() or not job.get("cards"):
        return []
    entries = {entry["name"]: entry for entry in proven_features.features(path)}
    cards: dict[str, list[str]] = {}
    for card in job["cards"]:
        for name in sorted(proven_features.named(card.get("source") or {}, path)):
            if entries[name]["proof"]:
                cards.setdefault(name, []).append(f"{card['name']} ({card['oracle_id']})")
    if not cards:
        return []
    sections = [
        "# Registered foundation proof",
        "Each assigned card names these registered rules. Select the cases that prove the card's behavior with "
        "`foundation-cases ORACLE_ID CASE_ID...`; a set case is not foundation proof.",
    ]
    shown = 0
    for name, named in sorted(cards.items()):
        addition = "\n".join((f"## {name}: {entries[name]['description']}",
                               "proof: " + ", ".join(entries[name]["proof"]),
                               "cards: " + "; ".join(named)))
        if rendered_size([*sections, addition]) > PROOF_BUDGET:
            break
        sections.append(addition)
        shown += 1
    if shown < len(cards):
        sections.append(f"[{len(cards) - shown} more registered rules omitted; their proof is in {PROVEN_FEATURES}]")
    return sections


def continuation_context(root: Path, job: dict) -> list[str]:
    owners = job["path_grant"]["exact"]
    if (job.get("job_kind") != "typed-foundation"
            or not any(path.startswith((GAME_OWNER, CHECKPOINT_OWNER)) for path in owners)
            or not all((root / f"{GAME_OWNER}{name}.rs").is_file()
                       for name in ("resolution_evaluation", "evaluator"))):
        return []
    sections = [
        "# Continuation owners and evidence (read-only guidance)",
        "Use crates/vizier-magic/src/game/resolution_evaluation*.rs for live staged "
        "draw/discard/source/damage requests and game/evaluator*.rs for shared typed evaluation. "
        "Preserve typed operands and completed results across pauses; do not add a raw-IR decoder "
        "or another resolution owner. These references do not extend the write grant.",
        "Audit invocation as well as the program: optional actions, resolution payments, sacrifices, "
        "object/number choices and subgames must precede dependent effects through a typed invocation "
        "context. Preserve published_live_programs_do_not_bypass_separate_resolution_handlers. "
        "If the contract needs unsupported composition or ungranted owners, return needs_review; "
        "do not bypass costs or weaken the catalog guard.",
        "Keep fine-grained work-budget matrices in evaluator tests; compare cursor, effects and "
        "remaining work. For live tests, choose a budget that hits the intended pause and assert it; "
        "restore each tested decision/work yield. Compare full state/events with unsliced execution "
        "in production and checked modes, then prove replay and exact retries. Cover affected "
        "source departures and applied replacement facts. Keep production work prices and test "
        "time limits unchanged. Use SetupSnapshot only after audited quiescent setup, retaining "
        "complete setup-plus-suffix replay.",
    ]
    examples = (
        (f"{GAME_OWNER}resolution_evaluation_catalog_tests.rs",
         "definition.resolution_payment.is_none()", 28),
        (f"{CHECKPOINT_OWNER}_evaluation_work_tests.rs",
         "let retry = engine.submit_tracked(meta, command.clone());", 36),
    )
    for relative, needle, limit in examples:
        path = root / relative
        if path.is_file():
            addition = [f"## Read-only example: {relative}", excerpt_around(path, needle, limit)]
            if rendered_size([*sections, *addition]) <= CONTINUATION_EXAMPLE_BUDGET:
                sections.extend(addition)
    return sections


def context_terms(job: dict) -> list[str]:
    # Spend the bounded term budget fairly before considering planner metadata.
    # A long reminder on the first card must not hide later cards' mechanics.
    groups = [iter(text_terms(card.get("source", {}).get("oracle_text", "")))
              for card in job.get("cards", [])]
    result: list[str] = ["mana"] if produces_mana(job) else []
    while groups and len(result) < MAX_TERMS:
        remaining = []
        for group in groups:
            term = next((term for term in group if term not in result), None)
            if term is not None:
                result.append(term)
                remaining.append(group)
                if len(result) == MAX_TERMS:
                    return result
        groups = remaining
    metadata = [job.get("capability_id", "")]
    metadata.extend(job.get("cluster", {}).get("semantic_fragments", []))
    return list(dict.fromkeys([*result, *text_terms("\n".join(metadata))]))[:MAX_TERMS]


def text_terms(value: str) -> list[str]:
    ignored = {
        "ability", "card", "compiler", "creature", "existing", "generic",
        "oracle", "permanent", "source", "target", "typed", "this", "with",
    }
    return list(dict.fromkeys(
        term.lower() for term in re.findall(r"[A-Za-z_][A-Za-z0-9_]{3,}", value)
        if term.lower() not in ignored
    ))


def uses_regeneration(job: dict) -> bool:
    # Guidance must not depend on which terms fit in the excerpt search budget.
    return any(
        {"regenerate", "regeneration"}.intersection(text_terms(value))
        for value in [job.get("capability_id", ""),
                      *job.get("cluster", {}).get("semantic_fragments", []),
                      *(card.get("source", {}).get("oracle_text", "")
                        for card in job.get("cards", []))]
    )


def produces_mana(job: dict) -> bool:
    return any(
        re.search(r"\badd\s+\{[WUBRGC0-9]+\}", card.get("source", {}).get("oracle_text", ""), re.IGNORECASE)
        for card in job.get("cards", [])
    )


def owner_identifiers(job: dict) -> list[str]:
    capability = re.split(r"[.-]", job.get("capability_id", ""))
    identifiers: list[str] = []
    if "target" in capability:
        target = capability.index("target")
        if target:
            identifiers.append(f"parse_{capability[target - 1]}_target")
    identifiers.extend(
        value
        for value in re.findall(r"[A-Za-z_][A-Za-z0-9_]{3,}", job.get("contract_spec", ""))
        if "_" in value
    )
    return list(dict.fromkeys(value.lower() for value in identifiers))[:12]


def relevant_excerpt(
    path: Path, terms: list[str], limit: int, identifiers: list[str] | None = None
) -> str:
    lines = path.read_text(encoding="utf-8").splitlines()
    identifiers = identifiers or []
    scores = [
        sum(term in line.lower() for term in terms)
        + sum(
            (len(identifiers) - index) * 50
            for index, identifier in enumerate(identifiers)
            if identifier in line.lower()
        )
        for line in lines
    ]
    matches = sorted(
        ((score, index) for index, score in enumerate(scores) if score),
        key=lambda item: (-item[0], item[1]),
    )
    windows: list[tuple[int, int]] = []
    for _, index in matches:
        start = max(0, index - 12)
        end = min(len(lines), index + 28)
        if any(start <= prior_end and end >= prior_start for prior_start, prior_end in windows):
            continue
        windows.append((start, end))
        if sum(end - start for start, end in windows) >= limit or len(windows) == 3:
            break
    if not windows:
        windows = [(0, min(len(lines), limit))]
    output: list[str] = []
    used = 0
    for start, end in sorted(windows):
        if used >= limit:
            break
        if output:
            output.append("...")
        for index in range(start, min(end, start + limit - used)):
            output.append(f"{index + 1}: {lines[index]}")
            used += 1
    return "\n".join(output)


def read_only_roundtrip_examples(root: Path, job: dict) -> list[tuple[Path, str]]:
    if not job["evidence"]["roundtrip_tests"]:
        return []
    requested = (
        (
            root / "crates/vizier-content-magic-compiler/src/rules_text_tests.rs",
            "let rendered_again =",
            44,
        ),
        (
            root / "crates/vizier-content-magic-compiler/src/artifact_tests.rs",
            "fn artifact_round_trip_is_byte_deterministic_without_source_parsing",
            42,
        ),
    )
    examples = []
    for path, needle, lines in requested:
        if path.is_file():
            examples.append((path, excerpt_around(path, needle, lines)))
    return examples


def excerpt_around(path: Path, needle: str, limit: int) -> str:
    lines = path.read_text(encoding="utf-8").splitlines()
    index = next((position for position, line in enumerate(lines) if needle in line), 0)
    start = max(0, index - limit // 2)
    end = min(len(lines), start + limit)
    return "\n".join(f"{position + 1}: {lines[position]}" for position in range(start, end))


def existing_required_cases(root: Path, job: dict) -> list[Path]:
    wanted = set(job["evidence"]["foundation_cases"])
    if uses_regeneration(job):
        wanted.add(REGENERATION_CASE)
    if not wanted:
        return []
    found = []
    for path in sorted((root / "compliance" / "cases" / "foundation").rglob("*.mtg")):
        head = "\n".join(path.read_text(encoding="utf-8").splitlines()[:8])
        if any(f'id = "{case_id}";' in head for case_id in wanted):
            found.append(path)
    return found


def similar_cases(root: Path, job: dict, terms: list[str], excluded: set[Path]) -> list[Path]:
    assigned = {Path(card["case_path"]) for card in job["cards"]}
    oracle_text = "\n".join(
        card.get("source", {}).get("oracle_text", "").lower() for card in job["cards"]
    )
    documents = [
        (path, path.read_text(encoding="utf-8").lower())
        for path in (root / "compliance" / "cases" / "sets").rglob("*.mtg")
    ]
    frequencies = {
        term: sum(term in text for _, text in documents)
        for term in terms
    }
    mana_payment = produces_mana(job)
    scored: list[tuple[int, Path]] = []
    for path, text in documents:
        relative = path.relative_to(root)
        if relative in assigned or path in excluded:
            continue
        matching = [term for term in terms if term in text]
        score = sum(
            (1000 // max(1, frequencies[term])) * min(text.count(term), 2)
            for term in matching
        )
        score += len(matching) * len(matching) * 20
        if ":" in oracle_text and " activate " in text:
            score += 400
        if "sacrifice this" in oracle_text and "sacrifices itself" in text:
            score += 1200
        if "destroy target" in oracle_text and "destroy a target" in text:
            score += 600
        payment_example = mana_payment and '"mana"' in text and " cast " in text
        if payment_example:
            score += 5000
        if len(matching) >= 2 or payment_example:
            scored.append((score, path))
    if scored:
        return [
            path
            for _, path in sorted(scored, key=lambda item: (-item[0], item[1].as_posix()))
        ]
    # A corpus-wide packet's cards come from several sets; an example from any of them is close.
    sets = {card.get("source", {}).get("set", job["set_code"]).lower() for card in job["cards"]} | {
        job["set_code"].lower()}
    fallbacks = []
    for path, text in documents:
        relative = path.relative_to(root)
        check = path.with_suffix(".check")
        if relative in assigned or path in excluded or not check.is_file():
            continue
        same_set = any(f"/sets/{code}/" in f"/{relative.as_posix().lower()}" for code in sets)
        size = len(text.splitlines()) + len(check.read_text(encoding="utf-8").splitlines())
        fallbacks.append((not same_set, size, relative.as_posix(), path))
    return [path for _, _, _, path in sorted(fallbacks)[:2]]


def numbered(path: Path, limit: int) -> str:
    lines = path.read_text(encoding="utf-8").splitlines()
    output = [f"{index + 1}: {line}" for index, line in enumerate(lines[:limit])]
    if len(lines) > limit:
        output.append(f"[bounded: {len(lines) - limit} lines omitted]")
    return "\n".join(output)


def case_example(root: Path, path: Path) -> list[str]:
    sections = [f"## {path.relative_to(root).as_posix()}", numbered(path, MAX_CASE_LINES)]
    check = path.with_suffix(".check")
    if check.is_file():
        sections.extend([f"## {check.relative_to(root).as_posix()}", numbered(check, 40)])
    return sections


def rendered_size(sections: list[str]) -> int:
    return len(("\n\n".join(sections) + "\n").encode("utf-8"))
