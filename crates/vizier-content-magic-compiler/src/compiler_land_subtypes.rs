#[cfg(test)]
pub(crate) mod tests {
    use crate::{EffectCondition, EffectRecipient};

    pub(crate) fn conditional_vigilance_on_a_gate_compiles_into_a_typed_static_effect() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000169","name":"Generic Gate Warden","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Giant Soldier","oracle_text":"This creature has vigilance as long as you control a Gate.","power":"2","toughness":"5"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset)
            .expect("conditional Gate vigilance compiles");

        let ability = &compiled.abilities[0];
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        assert!(matches!(
            &ability.static_condition,
            Some(EffectCondition::ObjectSetNonEmpty(condition))
                if condition.controller == Some(EffectRecipient::AbilityController)
                    && condition.permanent_types.is_empty()
                    && condition.required_subtypes == ["Gate"]
        ));
        assert_eq!(ability.keywords, [crate::GrantedKeyword::Vigilance]);

        let content_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("content ruleset");
        let catalog = crate::build_catalog(vec![compiled], &content_ruleset)
            .expect("conditional Gate vigilance catalog");
        crate::validate_rules_text_coverage(&catalog)
            .expect("conditional Gate vigilance rules text");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered Gate condition");
        assert_eq!(
            rendered,
            "This creature has vigilance as long as you control a Gate."
        );
    }
}
