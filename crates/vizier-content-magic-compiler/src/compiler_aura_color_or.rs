#[cfg(test)]
pub(super) fn assert_support() {
    tests::controlled_instincts_text_compiles_and_renders_without_card_identity();
}

#[cfg(test)]
pub(super) mod tests {
    use crate::{ManaColor, PermanentType, TargetSpecPredicate};

    pub(super) fn controlled_instincts_text_compiles_and_renders_without_card_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009341","name":"Generic Color Aura","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant red or green creature\nEnchanted creature doesn't untap during its controller's untap step.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("color Aura");
        assert!(matches!(
            &compiled.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypeColors { card_types, colors }
                if card_types == &[PermanentType::Creature]
                    && colors == &[ManaColor::Green, ManaColor::Red]
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rendered text"),
            "Enchant red or green creature\nEnchanted creature doesn't untap during its controller's untap step."
        );
    }
}
