use crate::{AbilityAst, EffectSpec, PermanentType};

pub(crate) fn control_attached(
    mut selector: crate::StaticPermanentSelector,
) -> (AbilityAst, &'static str, &'static str) {
    let syntax = if selector.permanent_types.is_empty() {
        // Preserve the existing all-permanent encoding.
        selector.permanent_types = PermanentType::ALL.to_vec();
        "static.control_attached_permanent"
    } else {
        "static.control_attached"
    };
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticControl { selector }),
        syntax,
        "continuous.control_attached",
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{PermanentType, StaticObjectRelation};

    pub(crate) fn attached_enchantment_control_compiles_and_renders() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000928",
            "name": "Generic Enchantment Control Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": "{U}{U}",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant enchantment\nYou control enchanted enchantment."
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).expect("card compiles");
        assert!(matches!(
            &compiled.abilities[1].ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticControl { selector }]
                    if selector.permanent_types == [PermanentType::Enchantment]
                        && selector.object_relation == StaticObjectRelation::AttachedToSource)
        ));

        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered rules text"),
            "Enchant enchantment\nYou control enchanted enchantment."
        );
    }

    pub(crate) fn attached_artifact_creature_control_compiles_and_renders() {
        let rules = crate::default_ruleset().expect("ruleset");
        let oracle_text = "Enchant artifact creature\nYou control enchanted artifact creature.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001202",
            "name": "Generic Artifact Creature Control Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_json_line(&source, &rules)
            .unwrap_or_else(|failure| panic!("compile control Aura: {:#?}", failure.diagnostics));
        let control = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "continuous.control_attached")
            .expect("attached control ability");
        assert!(matches!(
            &control.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticControl { selector }]
                    if selector.permanent_types == [PermanentType::Artifact, PermanentType::Creature]
                        && selector.attached_to_source())
        ));
        assert_eq!(
            crate::decode_static_operation(&control.program),
            Ok(crate::StaticOperation::SetControllerToSourceController)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link Aura ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("plain text"),
            oracle_text
        );
    }
}

#[cfg(test)]
pub(super) fn assert_support() {
    permanent_tests::generic_control_aura_compiles_and_renders_control_of_a_permanent();
}

#[cfg(test)]
pub(super) mod permanent_tests {
    use super::*;

    pub(super) fn generic_control_aura_compiles_and_renders_control_of_a_permanent() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009343","name":"Generic Permanent Control Aura","layout":"normal","mana_cost":"{4}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant permanent\nYou control enchanted permanent.","keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("control Aura");
        assert!(matches!(
            compiled.abilities[1].spec.effects.as_slice(),
            [EffectSpec::StaticControl { selector }]
                if selector.permanent_types == PermanentType::ALL
                    && selector.attached_to_source()
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rendered text"),
            "Enchant permanent\nYou control enchanted permanent."
        );
    }
}
