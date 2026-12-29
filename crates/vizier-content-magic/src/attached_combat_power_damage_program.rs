//! Resolution of a combatant's optional damage and assignment restriction.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatDamageAmount {
    Fixed(i64),
    PowerPlus(i64),
}

/// The unblocked attachment trigger refers to the attacker at observation.
#[must_use]
pub fn observes_attached_attacker(ability: &crate::AbilityDefinition) -> bool {
    ability
        .traits
        .contains(&crate::AbilityTrait::OptionalResolution)
        && !ability.targets.is_empty()
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::AttackerUnblocked
                && trigger.subject == crate::TriggerSubject::AttachedObject
        })
}

#[must_use]
pub fn program() -> Program {
    for_amount(CombatDamageAmount::PowerPlus(0))
}

#[must_use]
pub fn for_amount(value: CombatDamageAmount) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let targets = Register::new(2, ValueType::TargetSet);
    let subject_target = Register::new(3, ValueType::Target);
    let power = Register::new(4, ValueType::Int);
    let target = Register::new(5, ValueType::Target);
    let rule = Register::new(6, ValueType::CapturedRule);
    let duration = Register::new(9, ValueType::Duration);
    let zero = Register::new(7, ValueType::Int);
    let amount = Register::new(8, ValueType::Int);
    let mut required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::DamageProposal,
        Capability::CoreAction(ActionKind::CreateRuleEffect),
    ]);
    let mut operations = vec![
        Operation::Capture {
            capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            value: subject,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
        },
        Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![ability],
            maximum: 1,
        },
        Operation::AsTarget {
            out: subject_target,
            input: subject,
        },
    ];
    match value {
        CombatDamageAmount::Fixed(value) => {
            operations.push(Operation::ConstInt { out: amount, value });
        }
        CombatDamageAmount::PowerPlus(extra) => {
            required_capabilities.insert(Capability::StateQuery);
            operations.push(Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![subject],
            });
            let total = if extra == 0 {
                power
            } else {
                let offset = Register::new(10, ValueType::Int);
                let total = Register::new(11, ValueType::Int);
                operations.extend([
                    Operation::ConstInt {
                        out: offset,
                        value: extra,
                    },
                    Operation::CheckedAdd {
                        out: total,
                        left: power,
                        right: offset,
                    },
                ]);
                total
            };
            operations.extend([
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CheckedSubtractFloorZero {
                    out: amount,
                    left: total,
                    right: zero,
                },
            ]);
        }
    }
    operations.extend([
        Operation::ForEach {
            collection: targets,
            item: target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, amount],
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    inputs: vec![rule, subject_target, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
        Operation::Return,
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, ability],
        captures: vec![CaptureSpec {
            tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities,
        operations,
    }
}

#[must_use]
pub fn decode(program: &Program) -> Option<CombatDamageAmount> {
    let amount = match program.operations.get(5)? {
        Operation::ConstInt { value, .. } if *value > 0 => CombatDamageAmount::Fixed(*value),
        Operation::Query {
            kind: QueryKind::ObjectPower,
            ..
        } => {
            let extra = match program.operations.get(6)? {
                Operation::ConstInt { value, .. } if *value >= 0 => *value,
                _ => return None,
            };
            CombatDamageAmount::PowerPlus(extra)
        }
        _ => return None,
    };
    (*program == for_amount(amount)).then_some(amount)
}

/// Damage followed by prevention of combat damage from that same source.
/// The marker is local to this one prevention action; the damage proposal
/// continues to use the separate explicit-source capture.
#[must_use]
pub fn prevent_source_combat_damage_after(amount: i64) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let targets = Register::new(2, ValueType::TargetSet);
    let source_target = Register::new(3, ValueType::Target);
    let target = Register::new(5, ValueType::Target);
    let amount_register = Register::new(8, ValueType::Int);
    let marker = Register::new(12, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability],
        captures: vec![
            CaptureSpec {
                tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: vizier_rules::SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Bool,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::CreateObjectCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                value: source,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: 1,
            },
            Operation::ConstInt {
                out: amount_register,
                value: amount,
            },
            Operation::ConstBool {
                out: marker,
                value: true,
            },
            Operation::Capture {
                capture_tag: vizier_rules::SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
                value: marker,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![target, amount_register],
                    },
                    // Convert after damage so a departed source cannot bind a successor.
                    Operation::AsTarget {
                        out: source_target,
                        input: source,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateObjectCombatDamagePrevention,
                        inputs: vec![source_target],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

/// Recognize only the exact source-prevention composition.
#[must_use]
pub fn decode_source_combat_prevention(program: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = program.operations.get(2)? else {
        return None;
    };
    (*value > 0 && *program == prevent_source_combat_damage_after(*value)).then_some(*value)
}

#[cfg(test)]
mod source_prevention_tests {
    use super::*;
    #[test]
    fn source_prevention_is_distinct_and_marker_is_isolated() {
        let program = prevent_source_combat_damage_after(1);
        assert_eq!(decode_source_combat_prevention(&program), Some(1));
        assert_eq!(decode(&program), None);
        assert_eq!(
            decode_source_combat_prevention(&for_amount(CombatDamageAmount::Fixed(1))),
            None
        );
        let Operation::ForEach { operations, .. } = &program.operations[5] else {
            panic!("target loop")
        };
        assert!(matches!(
            operations.as_slice(),
            [
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                },
                Operation::AsTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::CreateObjectCombatDamagePrevention,
                    ..
                }
            ]
        ));
        let mut wrong = program.clone();
        wrong.operations.insert(
            5,
            Operation::Capture {
                capture_tag: vizier_rules::SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
                value: Register::new(12, ValueType::Bool),
            },
        );
        assert_eq!(decode_source_combat_prevention(&wrong), None);
        let mut ruleset = vizier_rules::RulesetBuilder::default();
        for capability in &program.required_capabilities {
            ruleset.provide_capability(*capability);
        }
        assert!(ruleset.freeze().unwrap().verify(&program).is_ok());
    }
}
