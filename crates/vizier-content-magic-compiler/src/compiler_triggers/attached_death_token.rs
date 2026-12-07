use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, TriggerControllerScope, TriggerEventKind,
};

pub(crate) fn create(
    effects: Vec<EffectSpec>,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            crate::TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: crate::SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Artifact,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: crate::TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            effects,
        ),
        "trigger.attached_artifact_put_into_graveyard_token",
        mechanic,
    )
}

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn generic_attached_artifact_aura_compiles_and_renders_both_triggers() {
        let oracle = "Enchant artifact\nAt the beginning of your end step, this Aura deals 2 damage to enchanted artifact's controller.\nWhen enchanted artifact is put into a graveyard, create a 2/2 red Gremlin creature token.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000002",
            "name": "Generic Artifact Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
            .expect("generic artifact Aura compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered text"),
            oracle
        );
    }
}
