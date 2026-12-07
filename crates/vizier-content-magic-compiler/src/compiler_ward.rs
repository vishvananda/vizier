//! Ward's cost is paid by the controller of the stack object that targets its source.

use crate::{
    AbilityAst, EffectSpec, ResolutionPaymentCostSpec, ResolutionPaymentOutcome,
    ResolutionPaymentRepetition, ResolutionPaymentSpec, SourceTapCondition, TriggerControllerScope,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Ward"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "ward.counter_unless_paid")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 4,
            detail: "Ward requires its printed cost and trigger".to_owned(),
        });
    }
}

pub(super) fn ward(cost: ResolutionPaymentCostSpec) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        observation_condition: None,
        event: TriggerEventKind::BecomesTarget,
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
        controller_scope: TriggerControllerScope::OpponentOfSourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: Some(ResolutionPaymentSpec {
            cost,
            payer: TriggerPlayer::SubjectController,
            effect_on: ResolutionPaymentOutcome::Declined,
            repetition: ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }),
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
        ),
        "keyword.ward",
        "ward.counter_unless_paid",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
        default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn unprinted_ward_is_refused() {
        let hint = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a622","name":"Unprinted Ward","layout":"normal","type_line":"Creature — Soldier","oracle_text":"","power":"2","toughness":"2","keywords":["Ward"]}"#;
        assert!(compile_json_line(hint, &default_ruleset().expect("ruleset")).is_err());
    }

    pub(crate) fn ward_mana_and_life_oracle_text_compile_and_render() {
        let base = default_ruleset().expect("ruleset");
        for text in ["Ward {3}", "Ward—Pay 3 life."] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000a621","name":"Generic Ward Subject","layout":"normal","type_line":"Creature — Giant","oracle_text":"{text}","power":"3","toughness":"3","keywords":["Ward"]}}"#,
            );
            let compiled = compile_json_line(&source, &base).expect("ward compiles");
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            let AbilityAst::TriggeredEffects {
                trigger, effects, ..
            } = &compiled.abilities[0].ast
            else {
                panic!("ward is a targeting trigger");
            };
            assert_eq!(trigger.event, TriggerEventKind::BecomesTarget);
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::OpponentOfSourceController
            );
            assert_eq!(
                effects,
                &[EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
            );
            assert_eq!(
                trigger
                    .resolution_payment
                    .as_ref()
                    .expect("ward payment")
                    .effect_on,
                ResolutionPaymentOutcome::Declined,
            );
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("text"), text);
        }
    }
}
