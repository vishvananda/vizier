//! A source-entry trigger that places fixed counters on one target creature.

use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityKind, AbilityZone, CounterChangeAmount, EffectRecipient, EffectSpec,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(crate) fn entry_counter(
    targets: Vec<crate::TargetSpec>,
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_entry_effect(targets, effect),
        "trigger.source_enters_counter_target",
        "counter.change_target_on_entry",
    )
}

pub(crate) fn source_entry_effect(
    targets: Vec<crate::TargetSpec>,
    effect: EffectSpec,
) -> AbilityAst {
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
        targets,
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}

pub(crate) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(counter),
        amount: CounterChangeAmount::Fixed(amount),
        recipient: EffectRecipient::Target,
    }) = effect
    else {
        return None;
    };
    (kind == AbilityKind::Triggered && *amount > 0).then_some(())?;
    let target = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: count,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, count],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn assert_entry_target_counter_contract() {
        for (text, count) in [
            ("a +1/+1 counter", 1),
            ("two +1/+1 counters", 2),
            ("a +2/+2 counter", 1),
        ] {
            let clause = format!("When this creature enters, put {text} on target creature.");
            let card = crate::compiler_activated_tests::compile_activation_fixture(
                &clause,
                "Creature — Insect",
            );
            let ast = &card.abilities[0].ast;
            let AbilityAst::TriggeredEffects {
                targets, effects, ..
            } = ast
            else {
                panic!("expected targeted trigger")
            };
            assert_eq!(targets.len(), 1);
            assert!(
                matches!(&effects[..], [EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{
                amount: CounterChangeAmount::Fixed(amount),
                recipient: EffectRecipient::Target,
                ..
            })] if *amount == count)
            );
            assert!(lower(&effects[0], AbilityKind::Triggered).is_some());
        }
        let oracle = "When this creature enters, put a +1/+1 counter on target creature.";
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000001732","name":"Generic Entry Counter Guide","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Creature — Insect","oracle_text":"{oracle}","power":"1","toughness":"1"}}"#
        );
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(&source, &ruleset).expect("counter entry compiles");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered text");
        assert_eq!(rendered, oracle);
    }
}
