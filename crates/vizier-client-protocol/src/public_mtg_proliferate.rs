use crate::frame::FrameError;
use crate::vizier::mtg::v2 as mtg;

use super::helpers::{bounded, player, unique_handles};

pub(super) fn validate_request(value: &mtg::ProliferateSelectionRequest) -> Result<(), FrameError> {
    bounded(value.permanents.len(), "proliferate.permanents")?;
    bounded(value.players.len(), "proliferate.players")?;
    unique_handles(&value.permanents, "proliferate.permanents")?;
    for choice in &value.players {
        player(Some(choice), "proliferate.player")?;
    }
    Ok(())
}

pub(crate) fn validate_answer(value: &mtg::ProliferateSelectionDecision) -> Result<(), FrameError> {
    use super::helpers::{invalid, positive_u64, required};
    use crate::frame::FrameErrorKind;
    positive_u64(
        required(value.decision.as_ref(), "proliferate.decision")?.value,
        "proliferate.decision",
    )?;
    positive_u64(value.decision_revision, "proliferate.revision")?;
    bounded(value.objects.len(), "proliferate.objects")?;
    bounded(value.players.len(), "proliferate.players")?;
    unique_handles(&value.objects, "proliferate.objects")?;
    let mut seen = std::collections::BTreeSet::new();
    for choice in &value.players {
        if !seen.insert(player(Some(choice), "proliferate.player")?) {
            return invalid(FrameErrorKind::DuplicateKey, "proliferate.players");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vizier::core::v1 as core;

    #[test]
    fn proliferate_answers_require_bounded_unique_candidates_and_a_positive_fence() {
        let mut answer = mtg::ProliferateSelectionDecision {
            decision: Some(core::DecisionId { value: 7 }),
            decision_revision: 4,
            objects: vec![],
            players: vec![],
        };
        validate_answer(&answer).expect("empty selection is a legal answer");
        answer.objects = vec![core::ViewHandle { value: 11 }];
        answer.players = vec![core::PlayerId { value: 2 }];
        validate_answer(&answer).expect("mixed subset has separate identity namespaces");
        let mut duplicate = answer.clone();
        duplicate.objects.push(duplicate.objects[0]);
        assert!(validate_answer(&duplicate).is_err());
        duplicate = answer.clone();
        duplicate.players.push(duplicate.players[0]);
        assert!(validate_answer(&duplicate).is_err());
        let mut invalid = answer.clone();
        invalid.decision = None;
        assert!(validate_answer(&invalid).is_err());
        invalid = answer.clone();
        invalid.decision_revision = 0;
        assert!(validate_answer(&invalid).is_err());
        invalid = answer.clone();
        invalid.objects[0].value = 0;
        assert!(validate_answer(&invalid).is_err());
        invalid = answer.clone();
        invalid.players[0].value = 0;
        assert!(validate_answer(&invalid).is_err());
        invalid = answer;
        invalid.objects = (1..=4_097)
            .map(|value| core::ViewHandle { value })
            .collect();
        assert!(validate_answer(&invalid).is_err());
    }
}
