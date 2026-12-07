//! Object selections preserve optional empty choices and recipient handles.
use super::{WireError, decode_player, encode_player, required};
use crate::VisibleObjectChoiceDecision;
use vizier_core::{DecisionId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

pub(super) fn encode_object_choice_decision(
    value: &VisibleObjectChoiceDecision,
) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::ObjectChoice(
            wire::ObjectSelectionRequest {
                chosen: value
                    .chosen
                    .iter()
                    .map(|handle| core::ViewHandle { value: *handle })
                    .collect(),
                candidates: value
                    .candidates
                    .iter()
                    .map(|handle| core::ViewHandle { value: *handle })
                    .collect(),
            },
        )),
    }
}

pub(super) fn decode_object_choice_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleObjectChoiceDecision, WireError> {
    let wire::typed_decision::Request::ObjectChoice(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    super::bounded(choice.candidates.len(), "object_choice.candidates")?;
    super::bounded(choice.chosen.len(), "object_choice.chosen")?;
    if choice
        .chosen
        .iter()
        .any(|handle| handle.value == 0 || choice.candidates.contains(handle))
        || choice
            .chosen
            .iter()
            .map(|handle| handle.value)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != choice.chosen.len()
    {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "object_choice.chosen",
        ));
    }
    if (choice.candidates.is_empty() && !value.cancelable)
        || choice.candidates.iter().any(|handle| handle.value == 0)
        || choice
            .candidates
            .iter()
            .map(|handle| handle.value)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != choice.candidates.len()
    {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "object_choice",
        ));
    }
    Ok(VisibleObjectChoiceDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        chosen: choice
            .chosen
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
        candidates: choice
            .candidates
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_decoder_keeps_optional_empty_choices_and_rejects_bad_handles() {
        let mut choice = VisibleObjectChoiceDecision {
            id: DecisionId(7),
            revision: StateRevision(9),
            subject: vizier_core::PlayerId(1),
            authority: vizier_core::PlayerId(1),
            cancelable: true,
            prompt: "Finish this partition?".to_owned(),
            candidates: Vec::new(),
            chosen: vec![4],
        };
        assert_eq!(
            decode_object_choice_decision(encode_object_choice_decision(&choice)),
            Ok(choice.clone())
        );
        choice.cancelable = false;
        assert!(decode_object_choice_decision(encode_object_choice_decision(&choice)).is_err());
        choice.candidates = vec![3, 2];
        assert_eq!(
            decode_object_choice_decision(encode_object_choice_decision(&choice)),
            Ok(choice.clone())
        );
        for candidates in [vec![0], vec![2, 2]] {
            choice.candidates = candidates;
            assert!(decode_object_choice_decision(encode_object_choice_decision(&choice)).is_err());
        }
    }
}
