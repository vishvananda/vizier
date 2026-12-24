//! Selection and choice envelopes around shared captured-rule applications.
use crate::compiler_continuous_effect::duration_kind as lower_duration;
use crate::{CapturedRuleProcedure, CapturedRuleSelection, EffectSpec, PermanentType};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::ApplyCapturedRules(procedure) = effect else {
        return None;
    };
    match (
        procedure.selection,
        procedure.optional,
        procedure.rules.len(),
    ) {
        (CapturedRuleSelection::Target, true, 1) => Some(optional_target_program(
            procedure.rules[0].0,
            lower_duration(procedure.rules[0].1.clone()),
        )),
        (CapturedRuleSelection::CreaturesNotControlled, false, 1) => {
            Some(creature_set_program(procedure))
        }
        _ => None,
    }
}

pub(super) fn lower_target_group(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    let [EffectSpec::ApplyCapturedRules(procedure)] = spec.effects.as_slice() else {
        return None;
    };
    let CapturedRuleSelection::LegalTargetGroup { maximum } = procedure.selection else {
        return None;
    };
    if maximum == 0
        || target.minimum != 0
        || target.maximum != maximum
        || procedure.optional
        || procedure.rules.is_empty()
    {
        return None;
    }
    Some(target_group_program(procedure, maximum))
}

fn target_group_program(procedure: &CapturedRuleProcedure, maximum: u16) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let group = Register::new(1, ValueType::Int);
    let targets = Register::new(2, ValueType::TargetSet);
    let target = Register::new(3, ValueType::Target);
    let mut constants = Vec::new();
    let mut applications = Vec::new();
    let count = u16::try_from(procedure.rules.len()).expect("bounded rule procedure");
    for (index, (_, duration)) in procedure.rules.iter().enumerate() {
        let index = u16::try_from(index).expect("bounded rule index");
        let duration_register = Register::new(4 + index, ValueType::Duration);
        let rule_register = Register::new(4 + count + index, ValueType::CapturedRule);
        constants.push(Operation::ConstDuration {
            out: duration_register,
            value: lower_duration(duration.clone()),
        });
        applications.push(Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs: vec![rule_register, target, duration_register],
            continuation_slot: None,
            item_bound: 1,
        });
        // Durations precede rule constants to retain the existing two-rule layout.
    }
    for (index, (rule, _)) in procedure.rules.iter().enumerate() {
        constants.push(Operation::ConstCapturedRule {
            out: Register::new(
                4 + count + u16::try_from(index).expect("bounded rule index"),
                ValueType::CapturedRule,
            ),
            value: *rule,
        });
    }
    let mut operations = vec![
        Operation::ConstInt {
            out: group,
            value: 1,
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, group],
            maximum,
        },
    ];
    operations.extend(constants);
    operations.push(Operation::ForEach {
        collection: targets,
        item: target,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations: applications,
    });
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations,
    }
}

pub(crate) fn optional_target_program(
    kind: vizier_rules::CapturedRuleKind,
    lifetime: vizier_rules::DurationKind,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let chosen = Register::new(3, ValueType::Bool);
    let duration = Register::new(4, ValueType::Duration);
    let rule = Register::new(5, ValueType::CapturedRule);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: chosen,
                player: controller,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: lifetime,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: kind,
            },
            Operation::If {
                condition: chosen,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    inputs: vec![rule, target, duration],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

fn creature_set_program(procedure: &crate::CapturedRuleProcedure) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let battlefield = Register::new(1, ValueType::Region);
    let creature_type = Register::new(2, ValueType::Int);
    let creatures = Register::new(3, ValueType::ObjectSet);
    let creature = Register::new(4, ValueType::Object);
    let creature_controller = Register::new(5, ValueType::Player);
    let is_opponent = Register::new(6, ValueType::Bool);
    let target = Register::new(7, ValueType::Target);
    let duration = Register::new(8, ValueType::Duration);
    let rule = Register::new(9, ValueType::CapturedRule);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstDuration {
                out: duration,
                value: lower_duration(procedure.rules[0].1.clone()),
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: procedure.rules[0].0,
            },
            Operation::ForEach {
                collection: creatures,
                item: creature,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: creature_controller,
                        kind: QueryKind::Controller,
                        inputs: vec![creature],
                    },
                    Operation::Query {
                        out: is_opponent,
                        kind: QueryKind::PlayersAreOpponents,
                        inputs: vec![controller, creature_controller],
                    },
                    Operation::If {
                        condition: is_opponent,
                        then_operations: vec![
                            Operation::AsTarget {
                                out: target,
                                input: creature,
                            },
                            Operation::ApplyAction {
                                kind: ActionKind::CreateRuleEffect,
                                inputs: vec![rule, target, duration],
                                continuation_slot: None,
                                item_bound: 1,
                            },
                        ],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EffectDuration;
    use vizier_rules::{CapturedRuleKind, NativeRegistry};

    #[test]
    fn captured_rule_procedures_use_typed_rules_without_goad_assumptions() {
        for rule in [
            CapturedRuleKind::Goad,
            CapturedRuleKind::CantBlock,
            CapturedRuleKind::AttackIfAble,
        ] {
            for selection in [
                CapturedRuleSelection::Target,
                CapturedRuleSelection::CreaturesNotControlled,
            ] {
                let procedure = CapturedRuleProcedure {
                    selection,
                    rules: vec![(rule, EffectDuration::UntilEndOfTurn)],
                    optional: selection == CapturedRuleSelection::Target,
                };
                let program = lower_effect(&EffectSpec::ApplyCapturedRules(procedure)).unwrap();
                vizier_rules::verify(&program, &NativeRegistry::default()).unwrap();
                assert!(program.operations.iter().any(|op| matches!(op,
                    Operation::ConstCapturedRule { value, .. } if *value == rule)));
                assert!(program.operations.iter().any(|op| matches!(
                    op,
                    Operation::ConstDuration {
                        value: vizier_rules::DurationKind::UntilEndOfTurn,
                        ..
                    }
                )));
            }
        }
        let mut targets =
            crate::ability_spec::one(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]));
        targets.minimum = 0;
        targets.maximum = 2;
        let procedure = CapturedRuleProcedure {
            selection: CapturedRuleSelection::LegalTargetGroup { maximum: 2 },
            rules: vec![
                (
                    CapturedRuleKind::AttackIfAble,
                    EffectDuration::UntilEndOfTurn,
                ),
                (CapturedRuleKind::CantBlock, EffectDuration::Permanent),
            ],
            optional: false,
        };
        let ast = crate::ability_spec::spell_effects(
            vec![targets],
            vec![EffectSpec::ApplyCapturedRules(procedure)],
            None,
        );
        let spec = crate::AbilitySpec::from_ast(&ast);
        let program = lower_target_group(&spec).unwrap();
        vizier_rules::verify(&program, &NativeRegistry::default()).unwrap();
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::Select { maximum: 2, .. }))
        );
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ForEach { maximum: 2, operations, .. } if operations.len() == 2)));
    }
}
