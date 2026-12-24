//! CR 702.175: a printed additional casting cost and its conditional entry copy.
use crate::CardCoverage;

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("offspring") {
        card.keywords.retain(|keyword| keyword != "Offspring");
    } else if card.keywords.iter().any(|keyword| keyword == "Offspring") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 9,
            detail: "Offspring requires its printed additional cost".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_cost_copy_and_catalog_roundtrip() {
        let source = include_str!("../../../fixtures/cards/offspring.jsonl");
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(source.trim(), &rules).unwrap();
        assert!(
            card.coverage.diagnostics.is_empty(),
            "{:?}",
            card.coverage.diagnostics
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        let catalog = loaded.catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), "Offspring {2}");
    }
}
