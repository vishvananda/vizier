//! Identify the standalone resolution that stages hand movements before draws.

use crate::{ActionKind, Operation, Program, ProgramKind, SelectorKind, ValueType};

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HandLibraryTransfer {
        HandAndGraveyard = 1,
        HandWithRestock = 2,
    }
}

impl HandLibraryTransfer {
    #[must_use]
    pub fn from_operand(value: i64) -> Option<Self> {
        u8::try_from(value).ok().and_then(Self::from_tag)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandShufflePlayers {
    All,
    AbilityController,
}

#[must_use]
pub fn hand_shuffle_players(program: &Program) -> Option<HandShufflePlayers> {
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
    {
        return None;
    }
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: selector_inputs,
            ..
        },
        Operation::ConstInt { out: mode, value },
        Operation::ApplyAction {
            kind: ActionKind::MoveHandsToLibraries,
            inputs,
            continuation_slot: None,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if !selector_inputs.is_empty()
        || HandLibraryTransfer::from_operand(*value) != Some(HandLibraryTransfer::HandWithRestock)
    {
        return None;
    }
    match program.parameters.as_slice() {
        [] if inputs.as_slice() == [*players, *mode] => Some(HandShufflePlayers::All),
        [controller]
            if controller.value_type == ValueType::Player
                && inputs.as_slice() == [*players, *mode, *controller] =>
        {
            Some(HandShufflePlayers::AbilityController)
        }
        _ => None,
    }
}
