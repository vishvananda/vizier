use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn combat_assignment_actions_emit_rule_effects() {
    let target = TargetRef::Player(PlayerId(2));
    for (kind, continuation_slot, item_bound, expected) in [
        (
            ActionKind::ReassignCombatBlocks,
            Some(0),
            MAXIMUM_BOUNDED_ITEMS,
            ProgramEffect::ReassignDefendingBlocker {
                target: target.clone(),
            },
        ),
        (
            ActionKind::ForceTargetBlocksAllAttackers,
            None,
            2,
            ProgramEffect::ForceBlockAllAttackers {
                target: target.clone(),
            },
        ),
    ] {
        let mut required_capabilities = BTreeSet::from([Capability::CoreAction(kind)]);
        let mut builder = RulesetBuilder::default();
        builder.provide_capability(Capability::CoreAction(kind));
        if kind == ActionKind::ReassignCombatBlocks {
            for capability in [Capability::CandidateSelection, Capability::PlayerDecision] {
                required_capabilities.insert(capability);
                builder.provide_capability(capability);
            }
        }
        let ruleset = builder.freeze().expect("combat-assignment ruleset");
        let reassign = kind == ActionKind::ReassignCombatBlocks;
        let target_register = Register::new(
            0,
            if reassign {
                ValueType::TargetSet
            } else {
                ValueType::Target
            },
        );
        let mode = Register::new(2, ValueType::Bool);
        let inputs = if reassign {
            vec![target_register, mode]
        } else {
            vec![target_register]
        };
        let mut parameters = vec![target_register, Register::new(1, ValueType::Target)];
        let mut values = vec![
            if reassign {
                RuntimeValue::TargetSet(vec![target.clone()])
            } else {
                RuntimeValue::Target(target.clone())
            },
            RuntimeValue::Target(TargetRef::Player(PlayerId(1))),
        ];
        if reassign {
            parameters.push(mode);
            values.push(RuntimeValue::Bool(false));
        }

        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters,
            captures: Vec::new(),
            required_capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind,
                    inputs,
                    continuation_slot,
                    item_bound,
                },
                Operation::Return,
            ],
        };

        assert_eq!(
            evaluate(&NoQueries, &ruleset, &program, values,),
            Ok(vec![expected])
        );
    }
}

#[test]
fn blocker_swap_uses_two_explicit_targets() {
    let targets = Register::new(3, ValueType::TargetSet);
    let exchange = Register::new(7, ValueType::Bool);
    let unrelated = Register::new(1, ValueType::Target);
    let kind = ActionKind::ReassignCombatBlocks;
    let capabilities = BTreeSet::from([
        Capability::CoreAction(kind),
        Capability::CandidateSelection,
        Capability::PlayerDecision,
    ]);
    let mut builder = RulesetBuilder::default();
    for capability in &capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("swap ruleset");
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![targets, exchange, unrelated],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: vec![targets, exchange],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    let a = TargetRef::Player(PlayerId(1));
    let b = TargetRef::Player(PlayerId(2));
    let values = |targets| {
        vec![
            RuntimeValue::TargetSet(targets),
            RuntimeValue::Bool(true),
            RuntimeValue::Target(a.clone()),
        ]
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            values(vec![a.clone(), b.clone()])
        ),
        Ok(vec![ProgramEffect::ReassignBlocksBetweenAttackers {
            first: a.clone(),
            second: b.clone()
        }])
    );
    for fewer_legal_targets in [vec![], vec![b.clone()]] {
        assert_eq!(
            evaluate(&NoQueries, &ruleset, &program, values(fewer_legal_targets)),
            Ok(vec![])
        );
    }
    assert!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            values(vec![a.clone(), b.clone(), a.clone()])
        )
        .is_err()
    );
    let mut missing_mode = program.clone();
    let Operation::ApplyAction { inputs, .. } = &mut missing_mode.operations[0] else {
        unreachable!()
    };
    inputs.pop();
    assert!(ruleset.verify(&missing_mode).is_err());
    assert_eq!(ActionKind::from_tag(kind.tag()), Some(kind));
    assert_eq!(kind.tag(), 41);
    assert_eq!(ActionKind::from_tag(u16::MAX), None);
    assert_eq!(ActionKind::from_tag(0), None);
}
