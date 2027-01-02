//! Game, turn and control actions: their contracts and integer operands.

use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

/// What a player skips (CR 500.11, 614.10). The tag is the action operand and
/// the saved state tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TurnSkipPart {
    Turn,
    UntapStep,
    DrawStep,
    CombatPhase,
    /// The next combat phase, only if it is in the current turn.
    CombatPhaseThisTurn,
    AllCombatPhasesNextTurn,
    /// `AllCombatPhasesNextTurn` after that turn starts. No program states it.
    AllCombatPhasesThisTurn,
}

impl TurnSkipPart {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Turn => 1,
            Self::UntapStep => 2,
            Self::DrawStep => 3,
            Self::CombatPhase => 4,
            Self::CombatPhaseThisTurn => 5,
            Self::AllCombatPhasesNextTurn => 6,
            Self::AllCombatPhasesThisTurn => 7,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Turn),
            2 => Some(Self::UntapStep),
            3 => Some(Self::DrawStep),
            4 => Some(Self::CombatPhase),
            5 => Some(Self::CombatPhaseThisTurn),
            6 => Some(Self::AllCombatPhasesNextTurn),
            7 => Some(Self::AllCombatPhasesThisTurn),
            _ => None,
        }
    }
}

/// The phases that one instruction adds after the current phase (CR 500.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddedPhaseSet {
    /// One combat phase after this phase.
    Combat,
    /// After this main phase, one combat phase and then one main phase.
    CombatAndMain,
    /// One combat phase after this phase, if it is a main phase.
    CombatAfterMain,
    /// One end step after this step, if it is an end step (CR 500.9).
    End,
    /// Upkeep steps that "you get": each is a beginning phase after this
    /// phase that holds only the upkeep step (CR 500.10).
    Upkeep,
    /// One beginning phase after this phase: untap, upkeep and draw.
    Beginning,
}

impl AddedPhaseSet {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Combat => 1,
            Self::CombatAndMain => 2,
            Self::CombatAfterMain => 3,
            Self::End => 4,
            Self::Upkeep => 5,
            Self::Beginning => 6,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Combat),
            2 => Some(Self::CombatAndMain),
            3 => Some(Self::CombatAfterMain),
            4 => Some(Self::End),
            5 => Some(Self::Upkeep),
            6 => Some(Self::Beginning),
            _ => None,
        }
    }
}

const fn game_contract(inputs: &'static [ValueType]) -> ActionContract {
    ActionContract {
        inputs,
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

/// The player wins the game (CR 104.2b).
pub(crate) const fn win() -> ActionContract {
    game_contract(&[ValueType::Player])
}

/// Exchange control of the two permanents in the set (CR 701.12b).
pub(crate) const fn exchange_control() -> ActionContract {
    game_contract(&[ValueType::ObjectSet])
}

/// Permanents, and the new controller of each one in the same order.
pub(crate) const fn pass_control() -> ActionContract {
    game_contract(&[ValueType::ObjectSet, ValueType::PlayerSet])
}

/// Player, `TurnSkipPart` tag and number of skips.
pub(crate) const fn skip() -> ActionContract {
    game_contract(&[ValueType::Player, ValueType::Int, ValueType::Int])
}

/// End the turn (CR 724.1). It has no operand.
pub(crate) const fn end_turn() -> ActionContract {
    game_contract(&[])
}

/// The objects of the stack and whether they are countered; else exiled.
pub(crate) const fn sweep_stack() -> ActionContract {
    game_contract(&[ValueType::ObjectSet, ValueType::Bool])
}

/// `AddedPhaseSet` tag and how many times the set is added.
pub(crate) const fn add_phases() -> ActionContract {
    game_contract(&[ValueType::Int, ValueType::Int])
}
