use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn tapped_creature_controller_damage(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::PermanentTapped,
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
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
            }],
        ),
        "trigger.attached_permanent_becomes_tapped_damage_controller",
        "trigger.attached_permanent_tap_controller_damage",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectSpec, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject,
    };

    pub(crate) fn attached_creature_tap_damage_targets_its_controller_and_renders() {
        let text = "Enchant creature\nWhenever enchanted creature becomes tapped, this Aura deals 3 damage to that creature's controller.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f713",
            "name": "Generic Creature Tap Aura",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile Aura");
        assert!(matches!(
            compiled.abilities.last().map(|ability| &ability.ast),
            Some(AbilityAst::TriggeredEffects { trigger, effects, .. })
                if trigger.event == TriggerEventKind::PermanentTapped
                    && trigger.subject == TriggerSubject::AttachedObject
                    && effects == &[EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::DealDamage {
                            player: TriggerPlayer::SubjectController,
                            amount: 3,
                        }
                    }]
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        let catalog = pack.catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
    }
}
