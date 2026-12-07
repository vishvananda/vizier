//! Typed lowering of suspect and its ordinary target/source compositions.
use crate::{
    AbilityKind, AbilitySpec, CounterChangeAmount, EffectCondition, EffectRecipient, EffectSpec,
};
use vizier_rules::{
    ActionKind, Capability, DecisionKind, IterationAuthority, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};
fn action(target: Register) -> Operation {
    Operation::ApplyAction {
        kind: ActionKind::SuspectObject,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    }
}
fn program(
    kind: AbilityKind,
    parameters: Vec<Register>,
    mut operations: Vec<Operation>,
    capabilities: &[Capability],
) -> Program {
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: vec![],
        operations,
        required_capabilities: capabilities.iter().copied().collect(),
    }
}
fn replace_with_removal(operations: &mut [Operation]) {
    for operation in operations {
        match operation {
            Operation::ApplyAction { kind, .. } if *kind == ActionKind::SuspectObject => {
                *kind = ActionKind::RemoveSuspectedObject;
            }
            Operation::ForEach { operations, .. } => replace_with_removal(operations),
            _ => {}
        }
    }
}
pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    match spec.effects.as_slice() {
        [
            EffectSpec::ForEachObjectSet {
                selector: crate::ability_spec::ObjectSetOperand::Region(selector),
                effect,
            },
        ] if matches!(
            effect.as_ref(),
            EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
            })
        ) && spec.targets.is_empty() =>
        {
            remove_suspected_set(selector, spec.kind)
        }
        [
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: crate::NumberExpr::Constant(amount),
                recipient: EffectRecipient::AbilityController,
            }),
            EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
                optional: false,
            }),
        ] if spec.kind == AbilityKind::Triggered
            && matches!(spec.targets.as_slice(), [target]
                if target.minimum == 0 && target.maximum == 1
                    && target.predicate == crate::TargetSpecPredicate::OpponentPermanentTypes(
                        vec![crate::PermanentType::Creature])) =>
        {
            vizier_content_magic::suspect_program::gain_life_then_suspect(*amount)
        }
        [
            EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
            }),
        ] => {
            let mut result = targets(spec);
            replace_with_removal(&mut result.operations);
            result
                .required_capabilities
                .remove(&Capability::CoreAction(ActionKind::SuspectObject));
            result
                .required_capabilities
                .insert(Capability::CoreAction(ActionKind::RemoveSuspectedObject));
            Some(result)
        }

        [
            EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Source,
                optional,
            }),
        ] => Some(source(spec.kind, *optional)),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
                optional: false,
            }),
        ] => Some(targets(spec)),
        [
            EffectSpec::Conditional {
                condition: EffectCondition::ObjectIsSuspected,
                effect,
                otherwise: Some(otherwise),
            },
        ] if **otherwise
            == (EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Source,
                optional: false,
            })) =>
        {
            conditional(spec, effect)
        }
        [
            EffectSpec::CounterTargetUnlessControllerPays(_),
            EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
                optional: false,
            }),
        ] => counter_rider(spec),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
            EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
                optional: false,
            }),
        ] if movement.destination == crate::ZoneMoveDestination::SourceControllerBattlefield
            && !movement.optional
            && movement.granted.is_none()
            && !movement.exile_on_departure =>
        {
            Some(reanimate(spec.kind))
        }
        _ => None,
    }
}
fn source(kind: AbilityKind, optional: bool) -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let chosen = Register::new(3, ValueType::Bool);
    let (parameters, operations, capabilities) = if optional {
        (
            vec![target, controller],
            vec![
                Operation::Select {
                    out: options,
                    selector: SelectorKind::BooleanOptions,
                    inputs: vec![],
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
                Operation::If {
                    condition: chosen,
                    then_operations: vec![action(target)],
                    else_operations: vec![],
                },
            ],
            vec![
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::SuspectObject),
            ],
        )
    } else {
        (
            vec![target],
            vec![action(target)],
            vec![Capability::CoreAction(ActionKind::SuspectObject)],
        )
    };
    program(kind, parameters, operations, &capabilities)
}
fn targets(spec: &AbilitySpec) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let group = Register::new(1, ValueType::Int);
    let targets = Register::new(2, ValueType::TargetSet);
    let target = Register::new(3, ValueType::Target);
    program(
        spec.kind,
        vec![ability],
        vec![
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: 1,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![action(target)],
            },
        ],
        &[
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SuspectObject),
        ],
    )
}
fn conditional(spec: &AbilitySpec, effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        counter: Some(counter),
        amount: CounterChangeAmount::Fixed(amount),
        recipient: EffectRecipient::Source,
        optional: false,
    }) = effect
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let object = Register::new(1, ValueType::Object);
    let suspected = Register::new(2, ValueType::Bool);
    let counter_register = Register::new(3, ValueType::Int);
    let quantity = Register::new(4, ValueType::Int);
    Some(program(
        spec.kind,
        vec![target],
        vec![
            Operation::Query {
                out: object,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::Query {
                out: suspected,
                kind: QueryKind::ObjectIsSuspected,
                inputs: vec![object],
            },
            Operation::If {
                condition: suspected,
                then_operations: vec![
                    Operation::ConstInt {
                        out: counter_register,
                        value: counter.runtime_tag(),
                    },
                    Operation::ConstInt {
                        out: quantity,
                        value: *amount,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        inputs: vec![target, counter_register, quantity],
                    },
                ],
                else_operations: vec![action(target)],
            },
        ],
        &[
            Capability::StateQuery,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::SuspectObject),
        ],
    ))
}
fn counter_rider(spec: &AbilitySpec) -> Option<Program> {
    let mut result = crate::compiler_counter::lower_effect(&spec.effects[0])?;
    let ability = Register::new(4, ValueType::Ability);
    let group = Register::new(5, ValueType::Int);
    let targets = Register::new(6, ValueType::TargetSet);
    let target = Register::new(7, ValueType::Target);
    result.parameters.push(ability);
    result.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::CoreAction(ActionKind::SuspectObject),
    ]);
    result.operations.pop();
    result.operations.extend([
        Operation::ConstInt {
            out: group,
            value: 2,
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, group],
            maximum: 1,
        },
        Operation::ForEach {
            collection: targets,
            item: target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![action(target)],
        },
        Operation::Return,
    ]);
    Some(result)
}

fn reanimate(kind: AbilityKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let battlefield = Register::new(2, ValueType::Region);
    program(
        kind,
        vec![target, controller],
        vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReanimateSuspectedObject,
                inputs: vec![target, battlefield, controller],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
        &[
            Capability::TargetValidation,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ReanimateSuspectedObject),
        ],
    )
}

/// Build the bounded untargeted operation; its controller parameter is the
/// ability controller even when selecting opponents' permanents.
pub(crate) fn remove_suspected_set(
    selector: &crate::ObjectSetSelector,
    kind: AbilityKind,
) -> Option<Program> {
    if !matches!(
        kind,
        AbilityKind::Triggered | AbilityKind::Spell | AbilityKind::Activated
    ) {
        return None;
    }
    if kind == AbilityKind::Triggered
        && *selector == crate::compiler_object_set::creature_selector(None, None)
    {
        return Some(vizier_content_magic::suspect_program::clear_battlefield_creatures());
    }
    let mut registers = crate::compiler_object_set::RegisterAllocator::at(0);
    let player = selector
        .controller
        .map(|_| registers.next(ValueType::Player));
    let operations = remove_suspected_set_operations(selector, player, &mut registers)?;
    Some(program(
        kind,
        player.into_iter().collect(),
        operations,
        &[
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::RemoveSuspectedObject),
        ],
    ))
}

/// Appendable form for a larger ordered resolving program. The caller owns
/// the controller register and must include the returned operations' capabilities.
pub(crate) fn remove_suspected_set_operations(
    selector: &crate::ObjectSetSelector,
    controller: Option<Register>,
    registers: &mut crate::compiler_object_set::RegisterAllocator,
) -> Option<Vec<Operation>> {
    let (mut operations, objects) = crate::compiler_object_set::select_objects(
        selector,
        None,
        controller.map(|player| (EffectRecipient::AbilityController, player)),
        registers,
    )?;
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    operations.push(Operation::ForEach {
        collection: objects,
        item: object,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ApplyAction {
                kind: ActionKind::RemoveSuspectedObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    });
    Some(operations)
}

#[cfg(test)]
mod selected_set_tests {
    use super::*;

    #[test]
    fn selected_creatures_preserve_legacy_program_and_opponent_scope() {
        let all = crate::compiler_object_set::creature_selector(None, None);
        let old = vizier_content_magic::suspect_program::clear_battlefield_creatures();
        assert_eq!(
            remove_suspected_set(&all, AbilityKind::Triggered),
            Some(old)
        );
        let opponents = crate::compiler_object_set::creature_selector(
            None,
            Some(EffectRecipient::OpponentsOfAbilityController),
        );
        let program = remove_suspected_set(&opponents, AbilityKind::Spell).unwrap();
        assert_eq!(program.kind, ProgramKind::Resolution);
        assert_eq!(program.parameters.len(), 1);
        assert_eq!(program.parameters[0].value_type, ValueType::Player);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::ObjectsInSetControlledByOpponent,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ForEach { operations, .. } if operations.iter().any(|nested|
                matches!(nested, Operation::ApplyAction { kind: ActionKind::RemoveSuspectedObject, .. })) )));
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(remove_suspected_set(&opponents, AbilityKind::Static).is_none());
    }
    #[test]
    fn legacy_clearance_hash_is_preserved_and_opponent_scope_is_distinct() {
        let all = crate::compiler_suspect::unsuspect_set(
            crate::compiler_object_set::creature_selector(None, None),
        );
        let opponents =
            crate::compiler_suspect::unsuspect_set(crate::compiler_object_set::creature_selector(
                None,
                Some(EffectRecipient::OpponentsOfAbilityController),
            ));
        let mut old = vizier_core::CanonicalHasher::new(b"suspect-set-hash-test");
        old.bytes(b"object.clear-battlefield-creature-suspected-v1");
        let mut all_hash = vizier_core::CanonicalHasher::new(b"suspect-set-hash-test");
        crate::hash::hash_effect_spec(&mut all_hash, &all);
        let mut opponent_hash = vizier_core::CanonicalHasher::new(b"suspect-set-hash-test");
        crate::hash::hash_effect_spec(&mut opponent_hash, &opponents);
        let all_hash = all_hash.finish();
        assert_eq!(all_hash, old.finish());
        assert_ne!(all_hash, opponent_hash.finish());
    }
}
