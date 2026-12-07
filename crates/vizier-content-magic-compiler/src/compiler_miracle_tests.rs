//! Printed costs retain source provenance, typed mana and their own hash identity.
use crate::{CatalogRulesTextPolicy, FrameSyntaxSubject, ReminderPolicy, RulesTextRenderer};
const FIXTURE: &str = include_str!("../../../fixtures/cards/registered-miracle-costs.jsonl");

pub(super) fn printed_costs_roundtrip_with_spell_effects_and_distinct_hashes() {
    let ruleset = crate::default_ruleset().unwrap();
    let cards = FIXTURE
        .lines()
        .map(|source| crate::compile_json_line(source, &ruleset).unwrap())
        .collect::<Vec<_>>();
    for card in &cards {
        assert!(!card.abilities.is_empty(), "the spell body is retained");
        assert!(card.coverage.diagnostics.is_empty(), "{:?}", card.coverage);
        assert!(
            !card
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Miracle")
        );
        assert_eq!(
            card.frame_syntax[0].value().subject,
            FrameSyntaxSubject::MiracleCost
        );
        assert_eq!(card.frame_syntax[0].identity().id, "mtg.frame.miracle.mana");
        assert!(card.coverage.mechanic_ids.contains("casting.miracle"));
        card.validate_frame_sources().unwrap();
    }
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_cardpack_artifact(FIXTURE, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    for (card, face) in cards.iter().zip(&loaded.catalog.faces) {
        let cost = face.miracle_cost.unwrap();
        assert_ne!(cost, face.mana_cost);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(face.card)
            .plain_text(&loaded.catalog)
            .unwrap();
        let symbols = card.card.faces[0].miracle_cost.as_ref().unwrap();
        let printed: String = symbols
            .symbols
            .iter()
            .map(crate::mana_symbol_text)
            .collect();
        assert_eq!(rendered, format!("Draw a card.\nMiracle {printed}"));
    }
    let mut changed = loaded.catalog.clone();
    changed.faces[0].miracle_cost = None;
    assert_ne!(loaded.catalog.canonical_hash(), changed.canonical_hash());
    let complete = crate::compile_catalog(
        &ruleset,
        cards,
        None,
        CatalogRulesTextPolicy::RequireComplete,
    );
    assert!(complete.is_ok());
}

pub(super) fn duplicate_costs_are_refused() {
    let mut source: serde_json::Value =
        serde_json::from_str(FIXTURE.lines().next().unwrap()).unwrap();
    source["oracle_text"] =
        serde_json::Value::String("Draw a card.\nMiracle {R}\nMiracle {2}{R}".into());
    assert!(
        crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap()).is_err()
    );
}

pub(super) fn a_changed_or_missing_cost_cannot_reuse_source_provenance() {
    let card = crate::compile_json_line(
        FIXTURE.lines().next().unwrap(),
        &crate::default_ruleset().unwrap(),
    )
    .unwrap();
    for replace in [
        None,
        Some(crate::ManaCostExpr {
            symbols: vec![
                crate::ManaSymbol::Generic(2),
                crate::ManaSymbol::Kind(crate::ManaKind::Red),
            ],
        }),
    ] {
        let mut changed = card.clone();
        changed.card.faces[0].miracle_cost = replace;
        assert!(changed.validate_frame_sources().is_err());
        assert!(crate::draft_evidence(&[changed]).is_err());
    }
}
