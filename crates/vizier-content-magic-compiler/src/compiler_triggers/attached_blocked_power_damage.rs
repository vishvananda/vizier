use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetChooser, TargetSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn attached_blocked_power_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_targets(
            TriggerSpec {
                event: TriggerEventKind::BecomesBlocked,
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
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::PermanentTypes(vec![
                    crate::PermanentType::Creature,
                ]),
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }],
            vec![EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage],
        ),
        "trigger.attached_blocked_power_damage",
        "trigger.attached_blocked_power_damage",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const CLAUSE: &str = "Whenever enchanted creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.";

    pub(crate) fn laccolith_rig_compiles_and_renders_the_complete_trigger() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let source = r#"{"oracle_id":"0b583980-1508-4247-8a28-7127241d8ec0","name":"Laccolith Rig","layout":"normal","mana_cost":"{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("Laccolith Rig should compile: {error:?}"));
        assert_eq!(compiled.abilities.len(), 2);
        let ability = &compiled.abilities[1];
        let AbilityAst::TriggeredEffects {
            trigger,
            targets,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("triggered effects");
        };
        assert_eq!(trigger.event, TriggerEventKind::BecomesBlocked);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].minimum, 1);
        assert_eq!(targets[0].maximum, 1);
        assert_eq!(
            targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
        );
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage]
        );
        assert_eq!(ability.mechanic_id, "trigger.attached_blocked_power_damage");
        assert_eq!(ability.syntax_form, "trigger.attached_blocked_power_damage");
        let compiled = vec![compiled];
        let evidence = crate::draft_evidence(&compiled).expect("Laccolith Rig evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Laccolith Rig artifact");
        let pack = crate::load_cardpack(&artifact).expect("Laccolith Rig cardpack");
        let card = &pack.catalog.cards[0];
        for face in &card.faces {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&pack.catalog)
                    .expect("plain rules text")
                    .contains(CLAUSE)
            );
        }
    }
}
