//! Counted draws for every player use the canonical draw proposal.
use crate::{
    AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, Register, SelectorKind, ValueType,
};

pub(crate) fn effect(count: NumberExpr) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::Draw {
        count,
        recipient: EffectRecipient::AllPlayers,
    })
}

pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::Draw {
        count,
        recipient: EffectRecipient::AllPlayers,
    }) = effect
    else {
        return None;
    };
    let amount = Register::new(0, ValueType::Int);
    let mut operations = Vec::new();
    let parameters = match count {
        NumberExpr::Constant(value) if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value) => {
            operations.push(Operation::ConstInt {
                out: amount,
                value: *value,
            });
            Vec::new()
        }
        NumberExpr::Variable(NumberVariable::ChosenX) => vec![amount],
        _ => return None,
    };
    let players = Register::new(1, ValueType::PlayerSet);
    let player = Register::new(2, ValueType::Player);
    operations.extend([
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ForEach {
            collection: players,
            item: player,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, amount],
            }],
        },
        Operation::Return,
    ]);
    let kind = match kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DrawProposal,
        ]),
        operations,
    })
}
