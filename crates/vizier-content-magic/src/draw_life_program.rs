//! One bound quantity shared by ordered draw and life-change proposals.
use crate::{ManaColor, SubtypeId};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    ChosenX,
    CommanderManaValue,
    ControllerSpeed,
    Devotion(ManaColor),
    Creatures(Option<SubtypeId>),
    ManaColorsSpent,
}

#[must_use]
pub fn program(count: Count, kind: ProgramKind) -> Program {
    if count == Count::CommanderManaValue {
        return crate::commander_draw_life_program::program(kind);
    }
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let filter = Register::new(2, ValueType::Int);
    let loss = Register::new(
        if count == Count::ControllerSpeed {
            2
        } else {
            3
        },
        ValueType::Int,
    );
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    let mut required_capabilities =
        BTreeSet::from([Capability::DrawProposal, Capability::LifeChangeProposal]);
    match count {
        Count::CommanderManaValue => unreachable!("commander count lowers its choice first"),
        Count::ChosenX => parameters.push(amount),
        Count::ControllerSpeed => {
            required_capabilities.insert(Capability::StateQuery);
            operations.push(Operation::Query {
                out: amount,
                kind: QueryKind::PlayerSpeed,
                inputs: vec![player],
            });
        }
        Count::ManaColorsSpent => {
            required_capabilities.insert(Capability::StateQuery);
            operations.push(Operation::Query {
                out: amount,
                kind: QueryKind::SpellManaColorsSpent,
                inputs: vec![],
            });
        }
        Count::Devotion(_) | Count::Creatures(_) => {
            let (query, value) = match count {
                Count::Devotion(color) => (
                    QueryKind::ControllerDevotion,
                    i64::from(color.runtime_bit()),
                ),
                Count::Creatures(subtype) => (
                    QueryKind::ControlledPermanentCount,
                    subtype.map_or(-1, |id| i64::from(id.index())),
                ),
                Count::ChosenX
                | Count::CommanderManaValue
                | Count::ControllerSpeed
                | Count::ManaColorsSpent => unreachable!(),
            };
            required_capabilities.insert(Capability::StateQuery);
            operations.extend([
                Operation::ConstInt { out: filter, value },
                Operation::Query {
                    out: amount,
                    kind: query,
                    inputs: vec![player, filter],
                },
            ]);
        }
    }
    operations.extend([
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![player, amount],
        },
        Operation::CheckedNegate {
            out: loss,
            input: amount,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, loss],
        },
        Operation::Return,
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: vec![],
        required_capabilities,
        operations,
    }
}

/// Use the same announced X for both effects on one required player target.
#[must_use]
pub fn targeted_chosen_x() -> Program {
    let mut program = program(Count::ChosenX, ProgramKind::Resolution);
    program
        .required_capabilities
        .insert(Capability::TargetValidation);
    program.operations.insert(
        0,
        Operation::ValidateTarget {
            target: program.parameters[0],
            target_spec: 1,
        },
    );
    program
}
