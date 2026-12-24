//! Compose repeated counter instructions with an independent target group per clause.

use crate::{AbilityKind, CounterChangeAmount, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell
        || spec.targets.len() != 2
        || spec.effects.len() != 2
        || spec.targets[0] != spec.targets[1]
        || spec.duration.is_some()
        || spec.mode_choice.is_some()
    {
        return None;
    }
    let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(counter),
        amount: CounterChangeAmount::Fixed(1),
        recipient: EffectRecipient::Target,
    }) = &spec.effects[0]
    else {
        return None;
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(second_counter),
        amount: CounterChangeAmount::Fixed(1),
        recipient: EffectRecipient::Target,
    }) = &spec.effects[1]
    else {
        return None;
    };
    if counter != second_counter {
        return None;
    }

    let first_target = Register::new(0, ValueType::Target);
    let second_target = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let count = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![first_target, second_target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: first_target,
                target_spec: 1,
            },
            Operation::ValidateTarget {
                target: second_target,
                target_spec: 2,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![first_target, counter_kind, count],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![second_target, counter_kind, count],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn repeated_targeted_counter_clauses_keep_independent_targets() {
        let oracle =
            "Put a +1/+1 counter on target creature.\nPut a +1/+1 counter on target creature.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000d24",
            "name": "Generic Repeated Target Counter",
            "layout": "normal",
            "mana_cost": "{1}{G}{W}",
            "type_line": "Instant",
            "oracle_text": oracle,
        });
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .expect("repeated targeted counter spell compiles");

        assert_eq!(compiled.abilities.len(), 1);
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.targets.len(), 2);
        assert_eq!(ability.spec.targets[0], ability.spec.targets[1]);
        let changes = ability
            .program
            .operations
            .iter()
            .filter_map(|op| match op {
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs,
                } => Some(inputs[0]),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(changes.len(), 2);
        assert_ne!(changes[0], changes[1]);
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        crate::catalog_ability_shapes(&loaded.catalog).unwrap();
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&loaded.catalog).unwrap();
        assert_eq!(text, oracle);
    }
}
