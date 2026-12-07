//! Flashback frame evidence and typed casting cost registration.

use crate::CardCoverage;

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(crate) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.flashback_mana".to_owned());
    coverage.mechanic_ids.insert("casting.flashback".to_owned());
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.flashback.mana",
            mechanic: "casting.flashback",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("flashback frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

#[cfg(test)]
pub(crate) fn assert_flashback_mana_cost_compiles_as_typed_alternative() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000003421","name":"Generic Reprise","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Destroy target artifact.\nFlashback {5}{U}{U} (You may cast this card from your graveyard for its flashback cost. Then exile it.)","keywords":["Flashback"]}"#;
    let compiled = crate::compile_json_line(source, &ruleset).expect("flashback compiles");
    assert_eq!(
        compiled.card.faces[0].flashback_cost,
        Some(crate::ManaCostExpr {
            symbols: vec![
                crate::ManaSymbol::Generic(5),
                crate::ManaSymbol::Kind(crate::ManaKind::Blue),
                crate::ManaSymbol::Kind(crate::ManaKind::Blue)
            ]
        })
    );
    assert_eq!(compiled.abilities.len(), 1);
    assert!(compiled.card.keywords.is_empty());
    assert!(compiled.coverage.mechanic_ids.contains("casting.flashback"));
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let pack = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
    let loaded = crate::load_cardpack(&pack).expect("load cardpack");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("render rules text");
    assert_eq!(rendered, "Destroy target artifact.\nFlashback {5}{U}{U}");
}
