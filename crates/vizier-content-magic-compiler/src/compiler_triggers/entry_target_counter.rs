//! A source-entry trigger that places fixed counters on one target creature.

use std::collections::BTreeSet;

#[cfg(test)]
use crate::AbilityAst;
use crate::{AbilityKind, CounterChangeAmount, EffectRecipient, EffectSpec};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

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
            // The trigger lowers through nodes: it validates its target and
            // proposes the counters.
            let ability = &card.abilities[0];
            let AbilityAst::TriggeredEffects { targets, .. } = &ability.ast else {
                panic!("expected targeted trigger")
            };
            assert_eq!(targets.len(), 1);
            assert!(crate::catalog_builder::display::is_node_lowered(ability));
            let steps = crate::compiler_drk_capability_tests::steps(ability);
            assert!(
                steps.contains(&crate::compiler_drk_capability_tests::Step::Int(count)),
                "{text}: {steps:?}"
            );
            assert!(
                steps.contains(&crate::compiler_drk_capability_tests::Step::Event(
                    vizier_rules::ProposalKind::CounterChange
                ))
            );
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
