//! A combat declaration may commit, then issue a triggered ability's targets.
//! The surrounding checkpoint validation still proves the command receipt,
//! batch actor/revision chain, current stack ability and full target request.
use crate::{InFlightStage, InFlightSubject, MagicCommand};

pub(super) fn pending_targets(
    subject: InFlightSubject,
    stage: &InFlightStage,
    command: &MagicCommand,
) -> bool {
    matches!(subject, InFlightSubject::ResolutionAbility(_))
        && matches!(stage, InFlightStage::Targets { .. })
        && matches!(
            command,
            MagicCommand::DeclareAttackers { .. } | MagicCommand::DeclareBlockers { .. }
        )
}

#[cfg(test)]
pub(in crate::wire) mod tests {
    use super::*;
    use crate::state::StackChoices;
    use vizier_core::{ObjectId, PlayerId};

    pub(in crate::wire) fn attack_receipt_only_admits_a_triggered_target_continuation() {
        let object = ObjectId::from_parts(3, 1);
        let targets = InFlightStage::Targets {
            groups: Vec::new(),
            choices: StackChoices::default(),
        };
        for command in [
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: vec![object],
                defender: PlayerId(2),
                bands: Vec::new(),
            },
            MagicCommand::DeclareBlockers { blocks: Vec::new() },
        ] {
            assert!(pending_targets(
                InFlightSubject::ResolutionAbility(object),
                &targets,
                &command
            ));
            for subject in [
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
        assert!(!pending_targets(
            InFlightSubject::ResolutionAbility(object),
            &targets,
            &MagicCommand::KeepOpeningHand
        ));
    }
}
