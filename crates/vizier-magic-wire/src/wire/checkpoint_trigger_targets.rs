//! A command may commit and then ask for the targets of a triggered ability
//! that it caused. The caller separately verifies the original receipt, the
//! actor and revision chain, the live stack ability and the complete target
//! request before it accepts a checkpoint.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{InFlightStage, InFlightSubject, MagicCommand};

pub(super) fn pending_targets(
    subject: InFlightSubject,
    stage: &InFlightStage,
    command: &MagicCommand,
) -> bool {
    matches!(subject, InFlightSubject::ResolutionAbility(_))
        && matches!(stage, InFlightStage::Targets { .. })
        && commits_first(command)
}

/// Whether the command is an action of a player that commits by itself, so
/// that a trigger is put on the stack after it (rule 603.3). A decision
/// belongs to the receipt of the action that asked for it.
const fn commits_first(command: &MagicCommand) -> bool {
    match command {
        MagicCommand::PlayLand { .. }
        | MagicCommand::PlayBackFace { .. }
        | MagicCommand::ActivateManaAbility { .. }
        | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
        | MagicCommand::ActivateAbility { .. }
        | MagicCommand::TakeSpecialAction { .. }
        | MagicCommand::CastSpell { .. }
        | MagicCommand::DeclareAttackers { .. }
        | MagicCommand::DeclareBlockers { .. }
        | MagicCommand::AssignCombatDamage { .. } => true,
        // The caller has its own rules for the other actions.
        MagicCommand::ChooseStartingPlayer { .. }
        | MagicCommand::KeepOpeningHand
        | MagicCommand::Mulligan
        | MagicCommand::Concede
        | MagicCommand::PassPriority
        | MagicCommand::ChooseValue { .. }
        | MagicCommand::ChooseTriggerOrder { .. }
        | MagicCommand::ChooseModes { .. }
        | MagicCommand::ChooseVariables { .. }
        | MagicCommand::ChooseTargets { .. }
        | MagicCommand::ChooseObject { .. }
        | MagicCommand::ChooseTappedState { .. }
        | MagicCommand::ChooseBasicLandType { .. }
        | MagicCommand::ChooseTextWordSubstitution { .. }
        | MagicCommand::ChooseManaAbility { .. }
        | MagicCommand::ChooseDamageInterception { .. }
        | MagicCommand::ChooseReplacement { .. }
        | MagicCommand::ChooseObjectGroup { .. }
        | MagicCommand::ChooseVenture { .. }
        | MagicCommand::ChooseProliferate { .. }
        | MagicCommand::ChooseComponent { .. }
        | MagicCommand::ChooseDiscardPlacement { .. }
        | MagicCommand::DecisionCancellation { .. }
        | MagicCommand::ChoosePayment { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::StackChoices;
    use vizier_core::{ObjectId, PlayerId};

    #[test]
    fn a_committed_action_only_admits_the_targets_of_a_trigger() {
        let object = ObjectId::from_parts(3, 1);
        let targets = InFlightStage::Targets {
            groups: Vec::new(),
            choices: StackChoices::default(),
        };
        for command in [
            MagicCommand::CastSpell { object },
            MagicCommand::PlayBackFace { object },
            MagicCommand::PlayLand { object },
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: object,
                    ability_ordinal: 1,
                },
            },
            MagicCommand::TakeSpecialAction {
                effect: crate::state::EffectId::from_parts(4, 1),
            },
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: vec![object],
                defender: PlayerId(2),
                bands: Vec::new(),
            },
            MagicCommand::DeclareBlockers { blocks: Vec::new() },
            MagicCommand::AssignCombatDamage {
                assignments: Vec::new(),
            },
        ] {
            assert!(pending_targets(
                InFlightSubject::ResolutionAbility(object),
                &targets,
                &command
            ));
            for subject in [
                InFlightSubject::PlayLand(object),
                InFlightSubject::Cast(object),
                InFlightSubject::ResolutionSpell(object),
                InFlightSubject::TurnBoundary,
            ] {
                assert!(!pending_targets(subject, &targets, &command));
            }
            assert!(!pending_targets(
                InFlightSubject::ResolutionAbility(object),
                &InFlightStage::TriggerOrder {
                    candidates: Vec::new()
                },
                &command
            ));
        }
        for command in [MagicCommand::PassPriority, MagicCommand::KeepOpeningHand] {
            assert!(!pending_targets(
                InFlightSubject::ResolutionAbility(object),
                &targets,
                &command
            ));
        }
    }
}
