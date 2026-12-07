//! A cast may commit and then issue targets for its newly observed trigger.
//! The caller separately verifies the original receipt, actor/revision chain,
//! live stack ability and complete target request before accepting a checkpoint.
#![forbid(clippy::wildcard_enum_match_arm)]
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
            MagicCommand::CastSpell { .. } | MagicCommand::PlayBackFace { .. }
        )
}

#[cfg(test)]
pub(in crate::wire) mod tests {
    use super::*;
    use crate::state::StackChoices;
    use vizier_core::ObjectId;

    pub(in crate::wire) fn cast_receipt_requires_trigger_targets() {
        let object = ObjectId::from_parts(3, 1);
        let targets = InFlightStage::Targets {
            groups: Vec::new(),
            choices: StackChoices::default(),
        };
        for command in [
            MagicCommand::CastSpell { object },
            MagicCommand::PlayBackFace { object },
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
            &MagicCommand::PassPriority
        ));
    }
}
