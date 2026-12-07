use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerEffect, TriggerSpec, TriggerSubject,
};

pub(crate) fn defending_player_poison(amount: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::AttackerUnblocked,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: crate::TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PutCounterOnPlayer {
                    counter: crate::CounterKind::Poison,
                    amount,
                },
            }],
        ),
        "trigger.source_attacks_unblocked_defending_poison",
        "trigger.attacker_unblocked_defending_poison",
    )
}

#[cfg(test)]
pub(crate) fn assert_unblocked_poison_contract() {
    let ruleset = crate::default_ruleset().expect("base ruleset");
    let card = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000392","name":"Generic Mosquito","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Insect","oracle_text":"Flying\nWhenever this creature attacks and isn't blocked, defending player gets a poison counter. (A player with ten or more poison counters loses the game.)","power":"0","toughness":"1","keywords":["Flying"]}"#,
            &ruleset,
        )
        .expect("compile unblocked poison");
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .expect("compiled unblocked poison trigger");
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &ability.ast
    else {
        panic!("expected triggered ability");
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackerUnblocked);
    assert_eq!(trigger.subject, TriggerSubject::Source);
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::PutCounterOnPlayer {
                counter: crate::CounterKind::Poison,
                amount: 1
            }
        }]
    ));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Flying\nWhenever this creature attacks and isn't blocked, defending player gets a poison counter. (A player with ten or more poison counters loses the game.)"
    );
}
