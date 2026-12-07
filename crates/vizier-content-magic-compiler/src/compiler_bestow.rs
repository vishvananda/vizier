//! Bestow reuses the canonical Aura spell program and owns its alternative cost.

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.bestow.mana",
            mechanic: "casting.bestow",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("bestow frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn bestow_cost_and_aura_program_round_trip() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007103","name":"Generic Gift","layout":"normal","mana_cost":"{W}","type_line":"Enchantment Creature — Spirit","oracle_text":"Bestow {2}{W} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nEnchanted creature gets +1/+2.","power":"1","toughness":"2","keywords":["Bestow"]}"#;
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(source, &ruleset).expect("bestow compiles");
        assert_eq!(
            compiled.card.faces[0].bestow_cost,
            Some(crate::ManaCostExpr {
                symbols: vec![
                    crate::ManaSymbol::Generic(2),
                    crate::ManaSymbol::Kind(crate::ManaKind::White)
                ]
            })
        );
        assert!(compiled.card.keywords.is_empty());
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert!(loaded.catalog.registries.subtypes.id_for("Aura").is_some());
        let face = &loaded.catalog.faces[0];
        assert_ne!(face.bestow_cost.unwrap(), face.mana_cost);
        assert!(
            loaded
                .catalog
                .abilities
                .iter()
                .any(|ability| ability.traits.contains(&crate::AbilityTrait::AuraSpell))
        );
        let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(text, "Bestow {2}{W}\nEnchanted creature gets +1/+2.");
    }
}
