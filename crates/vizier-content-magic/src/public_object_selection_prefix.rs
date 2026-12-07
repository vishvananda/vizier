//! Compose output-free targeted operations with a terminal public selection.

use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, ValueType,
};

use super::{SelectedEffect, Selection};

const TARGET: Register = Register::new(32, ValueType::Target);
const OWNER: Register = Register::new(33, ValueType::Player);
const HAND: Register = Register::new(34, ValueType::Region);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetedPrefix {
    Counter,
    ReturnToOwnerHand,
}

pub struct PrefixedSelection {
    pub prefix: TargetedPrefix,
    pub selection: Selection,
    pub effect: SelectedEffect,
    pub start: usize,
    pub target: Register,
}

impl TargetedPrefix {
    /// The owner and hand registers written by a return prefix.
    #[must_use]
    pub const fn owner_hand_registers(self) -> Option<(Register, Register)> {
        match self {
            Self::Counter => None,
            Self::ReturnToOwnerHand => Some((OWNER, HAND)),
        }
    }

    fn prepend(self, program: &mut Program) {
        program.parameters.push(TARGET);
        program
            .required_capabilities
            .insert(Capability::TargetValidation);
        let validate = Operation::ValidateTarget {
            target: TARGET,
            target_spec: 1,
        };
        let operations = match self {
            Self::Counter => {
                let kind = ActionKind::CounterStackObject;
                program
                    .required_capabilities
                    .insert(Capability::CoreAction(kind));
                program
                    .required_capabilities
                    .extend(kind.contract().required_capabilities.iter().copied());
                vec![
                    validate,
                    Operation::ApplyAction {
                        kind,
                        inputs: vec![TARGET],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ]
            }
            Self::ReturnToOwnerHand => {
                program
                    .required_capabilities
                    .extend([Capability::OwnerQuery, Capability::ZoneMoveProposal]);
                vec![
                    validate,
                    Operation::Query {
                        out: OWNER,
                        kind: QueryKind::Owner,
                        inputs: vec![TARGET],
                    },
                    Operation::ResolveRegion {
                        out: HAND,
                        kind: RegionKind::Hand,
                        owner: Some(OWNER),
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![TARGET, HAND, OWNER],
                    },
                ]
            }
        };
        program.operations.splice(0..0, operations);
    }
}

#[must_use]
pub fn prefixed_program(
    prefix: TargetedPrefix,
    selection: &Selection,
    effect: SelectedEffect,
) -> Program {
    let mut program = super::program(selection, effect, ProgramKind::Resolution);
    prefix.prepend(&mut program);
    program
}

/// Decode only exact prefixes over an independently valid selection and consumer.
#[must_use]
pub fn decode_prefixed(candidate: &Program) -> Option<PrefixedSelection> {
    let (prefix, start) = match candidate.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target: TARGET,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                ..
            },
            ..,
        ] => (TargetedPrefix::Counter, 2),
        [
            Operation::ValidateTarget {
                target: TARGET,
                target_spec: 1,
            },
            Operation::Query {
                kind: QueryKind::Owner,
                out: OWNER,
                ..
            },
            Operation::ResolveRegion {
                kind: RegionKind::Hand,
                out: HAND,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            },
            ..,
        ] => (TargetedPrefix::ReturnToOwnerHand, 4),
        _ => return None,
    };
    let (selection, effect) = super::decode_effects(candidate.operations.get(start..)?)?;
    (prefixed_program(prefix, &selection, effect) == *candidate).then_some(PrefixedSelection {
        prefix,
        selection,
        effect,
        start,
        target: TARGET,
    })
}
