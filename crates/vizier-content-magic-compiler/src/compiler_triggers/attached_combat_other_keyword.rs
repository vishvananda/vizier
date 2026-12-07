use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn attached_combat_other_keyword(
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                observation_condition: None,
                event: TriggerEventKind::CombatBlock,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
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
            vec![EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::TriggerEventObject,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "trigger.attached_combat_opponent_keyword",
        "trigger.attached_combat_opponent_keyword_until_end_of_turn",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectRecipient, EffectSpec, GrantedKeyword, TriggerEventKind, TriggerSubject,
    };

    pub(crate) fn attached_combat_opponent_keyword_compiles_and_renders() {
        let oracle = "Whenever enchanted creature blocks or becomes blocked by a creature, the other creature gains first strike until end of turn.";
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000005401","name":"Generic Combat Aura","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{oracle}"}}"#
        );
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_json_line(&source, &ruleset).expect("generic combat Aura");
        assert!(matches!(
            &card.abilities[1].ast,
            AbilityAst::TriggeredEffects { trigger, effects, duration, .. }
                if trigger.event == TriggerEventKind::CombatBlock
                    && trigger.additional_events.is_empty()
                    && trigger.subject == TriggerSubject::AttachedObject
                    && *duration == Some(crate::EffectDuration::UntilEndOfTurn)
                    && effects == &[EffectSpec::GrantKeyword {
                        keyword: GrantedKeyword::FirstStrike,
                        recipient: EffectRecipient::TriggerEventObject,
                    }]
        ));

        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("valid ability shapes");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.errors.is_empty(),
            "render errors: {:#?}",
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            format!("Enchant creature\n{oracle}")
        );
    }
}
