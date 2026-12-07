use crate::{AbilityAst, EffectPrimitive, EffectSpec};
use vizier_content_text::effect::CountBasis;

#[cfg(test)]
pub(super) fn assert_support() {
    tests::generic_death_aura_compiles_lowers_and_renders_the_graveyard_count();
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::CharacteristicCount;

    pub(super) fn generic_death_aura_compiles_lowers_and_renders_the_graveyard_count() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009344","name":"Generic Graveyard Count Aura","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -X/-X, where X is the number of creature cards in its controller's graveyard.","keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("graveyard count Aura");
        assert!(matches!(
            &compiled.abilities[1].ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::Primitive(EffectPrimitive::ScaleCharacteristics {
                    count: CountBasis::SubjectMeasure(CharacteristicCount::SourceControllerGraveyardCreatureCards),
                    changes: crate::CharacteristicValues { values: [-1, -1], .. },
                    selector,
                })] if selector.object_relation == crate::StaticObjectRelation::AttachedToSource)
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rendered text"),
            "Enchant creature\nEnchanted creature gets -X/-X, where X is the number of creature cards in its controller's graveyard."
        );
    }
}
