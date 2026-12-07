//! CR 702.161: living metal is a conditional type-layer contribution.
use crate::{
    AbilityAst, CardTypeChangeMode, EffectCondition, EffectSpec, PermanentType,
    StaticControllerScope, StaticObjectRelation, StaticPermanentEffect, StaticPermanentSelector,
};

pub(crate) fn living_metal() -> (AbilityAst, &'static str, &'static str) {
    let selector = StaticPermanentSelector {
        permanent_types: Vec::new(),
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Source,
    };
    let effect = EffectSpec::StaticSelectedPermanentEffects {
        selector,
        effects: vec![StaticPermanentEffect::ChangeCardTypes {
            card_types: vec![PermanentType::Creature],
            subtype: None,
            type_change: CardTypeChangeMode::RetainExisting,
        }],
    };
    (
        crate::ability_spec::static_effect_ast(
            crate::compiler_permanent_condition::wrap_static_effect(
                effect,
                Some(EffectCondition::SourceControllerIsActivePlayer),
            ),
        ),
        "keyword.living_metal",
        "continuous.living_metal",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn oracle_living_metal_round_trips_without_vehicle_or_keyword_metadata() {
        for (kind, reminder) in [
            (
                "Artifact — Vehicle",
                " (During your turn, this Vehicle is also a creature.)",
            ),
            ("Enchantment", ""),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a161",
                "name": "Generic Living Metal", "layout": "normal",
                "type_line": kind, "power": "3", "toughness": "4",
                "oracle_text": format!("Living metal{reminder}"),
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let rules = crate::default_ruleset().unwrap();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), "Living metal");
        }
        for text in ["Living metal\nFlying", "Flying\nLiving metal"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a161",
                "name": "Generic Living Metal", "layout": "normal",
                "type_line": "Artifact — Vehicle", "power": "3", "toughness": "4",
                "oracle_text": text, "keywords": ["Flying", "Living metal"],
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let rules = crate::default_ruleset().unwrap();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let printed = report.plain_text(&catalog).unwrap();
            assert_eq!(printed.matches("Living metal").count(), 1, "{printed}");
            let keywords = vec!["Flying".to_owned(), "Living metal".to_owned()];
            assert_eq!(
                crate::normalize_oracle_for_comparison(&printed, &keywords).unwrap(),
                crate::normalize_oracle_for_comparison(text, &keywords).unwrap()
            );
        }
    }
}
