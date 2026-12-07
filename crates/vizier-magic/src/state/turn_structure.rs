//! Magic's turn: five phases, eleven steps, in the order of CR 500.1, declared
//! on the kernel's turn structure.

use vizier_engine::turn::{TurnPart, TurnStructure};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PhaseKind {
    Beginning,
    PrecombatMain,
    Combat,
    PostcombatMain,
    Ending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StepKind {
    Untap,
    Upkeep,
    Draw,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    FirstStrikeCombatDamage,
    CombatDamage,
    EndOfCombat,
    End,
    Cleanup,
}

/// One part of a Magic turn.
pub type MagicTurnPart = TurnPart<PhaseKind, StepKind>;

const fn part(phase: PhaseKind, step: Option<StepKind>) -> MagicTurnPart {
    TurnPart::new(phase, step)
}

/// The parts of an ordinary Magic turn in order (CR 500.1). The first-strike
/// combat damage step exists only when a creature with first or double strike
/// is in combat; the turn machine enters it conditionally.
pub const MAGIC_TURN_PARTS: &[MagicTurnPart] = &[
    part(PhaseKind::Beginning, Some(StepKind::Untap)),
    part(PhaseKind::Beginning, Some(StepKind::Upkeep)),
    part(PhaseKind::Beginning, Some(StepKind::Draw)),
    part(PhaseKind::PrecombatMain, None),
    part(PhaseKind::Combat, Some(StepKind::BeginningOfCombat)),
    part(PhaseKind::Combat, Some(StepKind::DeclareAttackers)),
    part(PhaseKind::Combat, Some(StepKind::DeclareBlockers)),
    part(PhaseKind::Combat, Some(StepKind::FirstStrikeCombatDamage)),
    part(PhaseKind::Combat, Some(StepKind::CombatDamage)),
    part(PhaseKind::Combat, Some(StepKind::EndOfCombat)),
    part(PhaseKind::PostcombatMain, None),
    part(PhaseKind::Ending, Some(StepKind::End)),
    part(PhaseKind::Ending, Some(StepKind::Cleanup)),
];

/// Magic's turn structure.
pub const MAGIC_TURN: TurnStructure<PhaseKind, StepKind> = TurnStructure::new(MAGIC_TURN_PARTS);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_turn_meets_the_kernel_turn_contract() {
        vizier_engine_testkit::turn::check_turn_structure(&MAGIC_TURN);
    }

    #[test]
    fn magic_turn_lists_each_part_once_in_rules_order() {
        assert!(MAGIC_TURN.parts_are_distinct());
        assert_eq!(MAGIC_TURN.parts().len(), 13);
        assert_eq!(
            MAGIC_TURN.first(),
            Some(part(PhaseKind::Beginning, Some(StepKind::Untap)))
        );
        assert_eq!(
            MAGIC_TURN.last(),
            Some(part(PhaseKind::Ending, Some(StepKind::Cleanup)))
        );
        assert_eq!(
            MAGIC_TURN.successor(part(PhaseKind::PrecombatMain, None)),
            Some(part(PhaseKind::Combat, Some(StepKind::BeginningOfCombat)))
        );
        assert_eq!(
            MAGIC_TURN.successor(part(PhaseKind::Ending, Some(StepKind::Cleanup))),
            None
        );
        assert_eq!(
            MAGIC_TURN.position(part(PhaseKind::Ending, Some(StepKind::End))),
            Some(11)
        );
    }
}
