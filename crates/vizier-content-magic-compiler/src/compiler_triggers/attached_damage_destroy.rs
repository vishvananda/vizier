//! Destruction when the object attached to an Aura is dealt damage.

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn trigger() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::Damage,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::DamageRecipientAttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::AttachedObject,
                regeneration_allowed: true,
            }],
        ),
        "trigger.attached_creature_dealt_damage_destroy",
        "trigger.attached_damage_destroy",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer};

    pub(crate) fn attached_damage_destroy_compiles_and_renders_without_card_identity() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000091",
            "name": "Generic Damage-Triggered Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhen enchanted creature is dealt damage, destroy it.",
            "keywords": ["Enchant"]
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).unwrap_or_else(|failure| {
            panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
        });
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "{:?}; programs: {:#?}",
            report.errors,
            catalog.programs
        );
        let id = catalog
            .abilities
            .iter()
            .find(|ability| ability.trigger.is_some())
            .unwrap()
            .programs
            .resolution
            .unwrap();
        let mut altered = catalog.clone();
        let vizier_rules::Operation::ConstBool { value, .. } =
            &mut altered.programs[usize::try_from(id.index()).unwrap()].operations[0]
        else {
            panic!("regeneration policy");
        };
        *value = false;
        let report =
            RulesTextRenderer::new(&altered, ReminderPolicy::None).render_card(altered.cards[0].id);
        assert!(
            !report.is_complete(),
            "must not erase a no-regeneration policy"
        );
        let mut extra = catalog.clone();
        let program = &mut extra.programs[usize::try_from(id.index()).unwrap()];
        crate::compiler_triggers::render_test_support::append_life_change(program);
        vizier_rules::verify(program, linked.native_registry()).unwrap();
        let report =
            RulesTextRenderer::new(&extra, ReminderPolicy::None).render_card(extra.cards[0].id);
        assert!(!report.is_complete(), "must not erase another effect");
    }
}
