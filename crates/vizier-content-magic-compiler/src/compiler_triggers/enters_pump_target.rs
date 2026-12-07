use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn entry_pump(
    predicate: crate::TargetSpecPredicate,
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: Some(AbilityZone::Battlefield),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![crate::ability_spec::one(predicate)],
            mode_choice: None,
            effects: vec![EffectSpec::Pump {
                power: crate::NumberExpr::Constant(power),
                toughness: crate::NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Target,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "trigger.source_enters_pump_target",
        "modify.target_power_toughness_entry_eot",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::NumberExpr;

    pub(crate) fn assert_enters_pump_target_contract() {
        super::opponent_tests::opponent_entry_reductions_compile_and_render_without_card_identity();
        for (text, expected) in [
            ("+1/+1", (1, 1)),
            ("+2/+0", (2, 0)),
            ("+2/+2", (2, 2)),
            ("-1/-1", (-1, -1)),
        ] {
            let clause = format!(
                "When this creature enters, target creature gets {text} until end of turn."
            );
            let card = crate::compiler_activated_tests::compile_activation_fixture(
                &clause,
                "Creature — Spirit",
            );
            let ast = &card.abilities[0].ast;
            let AbilityAst::TriggeredEffects {
                targets,
                effects,
                duration,
                ..
            } = ast
            else {
                panic!("expected targeted trigger");
            };
            assert_eq!(targets.len(), 1);
            assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
            assert!(
                matches!(&effects[..], [EffectSpec::Pump { power: NumberExpr::Constant(p), toughness: NumberExpr::Constant(t), recipient: EffectRecipient::Target }] if (*p, *t) == expected)
            );
        }
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001731","name":"Generic Entering Guide","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Spirit","oracle_text":"When this creature enters, target creature gets +1/+1 until end of turn.","power":"2","toughness":"2"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("entry pump compiles");
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .expect("catalog")
        .catalog;
        assert!(
            vizier_content_magic::decode_enters_pump_target(&catalog, &catalog.abilities[0])
                .is_some(),
            "{:#?}",
            catalog.abilities[0]
        );
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    }
}

#[cfg(test)]
#[path = "enters_pump_opponent_tests.rs"]
mod opponent_tests;
