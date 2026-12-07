//! Typed untargeted and ordered Suspect resolution programs.
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, Operation, Program, ProgramKind, ProposalKind,
    Register, SelectorKind, ValueType,
};

fn program(
    parameters: Vec<Register>,
    mut operations: Vec<Operation>,
    capabilities: &[Capability],
) -> Program {
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities.iter().copied().collect(),
        operations,
    }
}
/// Life gain happens before suspecting the surviving optional target.
#[must_use]
pub fn gain_life_then_suspect(amount: i64) -> Option<Program> {
    if !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&amount) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let quantity = Register::new(2, ValueType::Int);
    let group = Register::new(3, ValueType::Int);
    let targets = Register::new(4, ValueType::TargetSet);
    let target = Register::new(5, ValueType::Target);
    Some(program(
        vec![player, ability],
        vec![
            Operation::ConstInt {
                out: quantity,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, quantity],
            },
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
                operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SuspectObject,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
        ],
        &[
            Capability::LifeChangeProposal,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SuspectObject),
        ],
    ))
}

/// Clear every current battlefield creature; unsuspected objects are no-ops.
#[must_use]
pub fn clear_battlefield_creatures() -> Program {
    use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, RegionKind};
    let region = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let object = Register::new(3, ValueType::Object);
    let target = Register::new(4, ValueType::Target);
    program(
        vec![],
        vec![
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: MAXIMUM_BOUNDED_ITEMS,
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
            },
        ],
        &[
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::RemoveSuspectedObject),
        ],
    )
}

#[cfg(test)]
mod set_removal_draft_tests {
    #[test]
    fn life_gain_precedes_optional_suspect_selection() {
        use vizier_rules::{ActionKind, Operation, ProposalKind, SelectorKind};
        let program = super::gain_life_then_suspect(3).unwrap();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(matches!(
            program.operations[1],
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            }
        ));
        assert!(matches!(
            program.operations[3],
            Operation::Select {
                selector: SelectorKind::LegalTargetsInGroup,
                maximum: 1,
                ..
            }
        ));
        assert!(
            matches!(&program.operations[4], Operation::ForEach { operations, .. } if matches!(operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::SuspectObject, .. }]))
        );
        assert!(super::gain_life_then_suspect(-1).is_none());
    }

    #[test]
    fn clearance_program_verifies_and_limits_selection_to_creatures() {
        let program = super::clear_battlefield_creatures();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ConstInt { value, .. }
                if *value == i64::from(crate::PermanentType::Creature.runtime_bit()))));
        assert!(program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ForEach { operations, .. }
                if operations.iter().any(|op| matches!(op,
                    vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::RemoveSuspectedObject, .. })))));
    }
}
