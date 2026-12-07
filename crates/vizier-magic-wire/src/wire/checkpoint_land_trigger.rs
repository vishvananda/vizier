//! A land play may commit before its entry trigger requests targets.
//! The enclosing validator still checks the receipt, batch ancestry, current
//! stack ability and the exact target decision reconstructed by the engine.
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
            MagicCommand::PlayLand { .. } | MagicCommand::PlayBackFace { .. }
        )
}

#[cfg(test)]
pub(in crate::wire) mod tests {
    use super::*;
    use crate::state::StackChoices;
    use vizier_core::ObjectId;

    pub(in crate::wire) fn land_receipt_only_admits_triggered_target_continuations() {
        let object = ObjectId::from_parts(3, 1);
        let targets = InFlightStage::Targets {
            groups: Vec::new(),
            choices: StackChoices::default(),
        };
        for command in [
            MagicCommand::PlayLand { object },
            MagicCommand::PlayBackFace { object },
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
        assert!(!pending_targets(
            InFlightSubject::ResolutionAbility(object),
            &targets,
            &MagicCommand::KeepOpeningHand
        ));
    }
}
