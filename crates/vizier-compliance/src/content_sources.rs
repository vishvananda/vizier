const CONVERTED_CAST_FOUNDATION_CARDS: &str =
    include_str!("../../../fixtures/cards/foundation-converted-cast.jsonl");
const CONVERT_FOUNDATION_CARDS: &str =
    include_str!("../../../fixtures/cards/foundation-convert.jsonl");

// Assemble the canonical Oracle sources for compliance fixtures.
#[cfg(test)]
fn base_sources() -> Result<Vec<CardSource>, ComplianceError> {
    read_base_sources(fixture_base_lines().chain(VERIFIED_CARD_SOURCES.lines()))
}

fn fixture_base_lines() -> impl Iterator<Item = &'static str> {
    BASE_CARDS
        .lines()
        .chain(foundation_exemplars::SUSPECT_FOUNDATION_EXEMPLARS.lines())
        .chain(foundation_exemplars::MONARCH_FOUNDATION_EXEMPLARS.lines())
        .chain(foundation_exemplars::DRAW_LIFE_FOUNDATION_EXEMPLARS.lines())
        .chain(foundation_exemplars::REVOLT_FOUNDATION_EXEMPLARS.lines())
        .chain(CRAFT_FOUNDATION_CARDS.lines())
        .chain(CONVERT_FOUNDATION_CARDS.lines())
        .chain(include_str!("../../../fixtures/cards/foundation-token-damage.jsonl").lines())
        .chain(CONVERTED_CAST_FOUNDATION_CARDS.lines())
        .chain(include_str!("../../../fixtures/cards/foundation-convert-triggers.jsonl").lines())
        .chain(DISTURB_FOUNDATION_CARDS.lines())
        .chain(DAY_NIGHT_FOUNDATION_CARDS.lines())
        .chain(FLIP_FOUNDATION_CARDS.lines())
        .chain(FLIP_FOUNDATION_EXEMPLAR.lines())
        .chain(TRANSFORM_FOUNDATION_CARDS.lines())
        .chain(UPKEEP_TRANSFORM_FOUNDATION_CARDS.lines())
        .chain(PHYREXIAN_COST_FOUNDATION_CARDS.lines())
        .chain(SAGA_FOUNDATION_CARDS.lines())
        .chain(ADVENTURE_FOUNDATION_CARDS.lines())
        .chain(MELD_FOUNDATION_CARDS.lines())
        .chain(include_str!("../../../fixtures/cards/foundation-room.jsonl").lines())
}

fn read_base_sources(
    lines: impl Iterator<Item = &'static str>,
) -> Result<Vec<CardSource>, ComplianceError> {
    let mut sources = BTreeMap::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let source = serde_json::from_str::<CardSource>(line).map_err(|error| {
            ComplianceError::fault(format!("decode checked card source: {error}"))
        })?;
        sources.insert(source.oracle_id.clone(), source);
    }
    Ok(sources.into_values().collect())
}
