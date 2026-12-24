//! Optional resolution-time selection composes after the canonical mill program.
use crate::{AbilitySpec, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if let [effect] = spec.effects.as_slice() {
        let mut program = lower_effect(effect)?;
        if spec.kind != crate::AbilityKind::Triggered {
            program.kind = ProgramKind::Resolution;
        }
        return Some(program);
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Mill {
            count,
            recipient: EffectRecipient::AbilityController,
        }),
        movement,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let tail = lower_effect(movement)?;
    Some(after_mill(
        super::mill::mill_controller_player_program(count),
        tail,
    ))
}

/// The decision reads the graveyard after the mill has committed, so
/// cards already present and cards just milled are both eligible.
pub(crate) fn after_mill(mut program: Program, tail: Program) -> Program {
    program.operations.pop();
    program.operations.extend(tail.operations);
    program
        .required_capabilities
        .extend(tail.required_capabilities);
    program
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::RegionCardSelection {
        source,
        destination,
        filter: card_types,
    }) = effect
    else {
        return None;
    };
    Some(selection(*source, *destination, card_types))
}

pub(crate) fn selection(
    source: vizier_rules::RegionKind,
    destination: vizier_rules::RegionKind,
    card_types: &[crate::PermanentType],
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source_region = Register::new(7, ValueType::Region);
    let destination_region = Register::new(8, ValueType::Region);
    let types = Register::new(9, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::RegionCardSelection),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: source_region,
                kind: source,
                owner: Some(player),
            },
            Operation::ResolveRegion {
                out: destination_region,
                kind: destination,
                owner: (destination != vizier_rules::RegionKind::Battlefield).then_some(player),
            },
            Operation::ConstInt {
                out: types,
                value: i64::from(
                    card_types
                        .iter()
                        .fold(0_u8, |mask, kind| mask | kind.runtime_bit()),
                ),
            },
            Operation::ApplyAction {
                kind: ActionKind::RegionCardSelection,
                inputs: vec![player, source_region, destination_region, types],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
