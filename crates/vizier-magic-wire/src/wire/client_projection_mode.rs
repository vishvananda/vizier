#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, decode_player, encode_player, required};
use crate::{VisibleModeDecision, state::ModeId};
use vizier_core::{DecisionId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

pub(super) fn encode_mode_decision(value: &VisibleModeDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::Modes(
            wire::ModeSelectionRequest {
                allow_repetition: value.allow_repetition,
                budget: value.budget.as_ref().map(|budget| budget.total),
                weights: value
                    .budget
                    .as_ref()
                    .map_or_else(Vec::new, |budget| budget.weights.clone()),
                minimum: value.minimum,
                maximum: value.maximum,
                modes: value.modes.iter().map(|mode| mode.0).collect(),
                labels: value
                    .labels
                    .iter()
                    .map(|(mode, label)| wire::ModeOptionLabel {
                        mode: *mode,
                        label: label.clone(),
                    })
                    .collect(),
            },
        )),
    }
}

pub(super) fn decode_mode_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleModeDecision, WireError> {
    let wire::typed_decision::Request::Modes(modes) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    super::bounded(modes.modes.len(), "mode_selection.modes")?;
    super::bounded(modes.labels.len(), "mode_selection.labels")?;
    let labels = modes
        .labels
        .iter()
        .map(|value| (value.mode, value.label.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let budget = super::decode_mode_budget(modes.budget, modes.weights, modes.modes.len())?;
    if modes.minimum > modes.maximum
        || modes.maximum == 0
        || !modes.allow_repetition
            && usize::try_from(modes.maximum)
                .ok()
                .is_none_or(|maximum| maximum > modes.modes.len())
        || modes.modes.is_empty()
        || modes.modes.contains(&0)
        || modes
            .modes
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != modes.modes.len()
        || labels.len() != modes.labels.len()
        || (!labels.is_empty()
            && (labels.len() != modes.modes.len()
                || modes.modes.iter().any(|mode| !labels.contains_key(mode))))
        || labels
            .values()
            .any(|label| label.is_empty() || label.len() > 4096)
    {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "mode_selection",
        ));
    }
    Ok(VisibleModeDecision {
        allow_repetition: modes.allow_repetition,
        budget,
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        minimum: modes.minimum,
        maximum: modes.maximum,
        modes: modes.modes.into_iter().map(ModeId).collect(),
        labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn modes() -> VisibleModeDecision {
        VisibleModeDecision {
            allow_repetition: false,
            budget: None,
            id: DecisionId(7),
            revision: StateRevision(9),
            subject: vizier_core::PlayerId(1),
            authority: vizier_core::PlayerId(1),
            cancelable: true,
            prompt: "Choose one or both".into(),
            minimum: 1,
            maximum: 2,
            modes: vec![crate::state::ModeId(1), crate::state::ModeId(2)],
            labels: BTreeMap::from([(1, "First".into()), (2, "Second".into())]),
        }
    }

    fn repeated_modes_round_trip_without_deduplication() {
        let mut original = modes();
        original.minimum = 3;
        original.maximum = 3;
        original.allow_repetition = true;
        assert_eq!(
            decode_mode_decision(encode_mode_decision(&original)),
            Ok(original.clone())
        );
        let selections = original.bounded_selections(4).unwrap();
        assert!(selections.complete);
        assert_eq!(selections.choices.len(), 4);
        assert_eq!(selections.choices[0], vec![ModeId(1); 3]);
        assert_eq!(selections.choices[3], vec![ModeId(2); 3]);
        original.allow_repetition = false;
        assert!(decode_mode_decision(encode_mode_decision(&original)).is_err());
    }

    #[test]
    fn mode_decoder_preserves_cardinality_and_rejects_impossible_ranges() {
        repeated_modes_round_trip_without_deduplication();
        let original = modes();
        assert_eq!(
            decode_mode_decision(encode_mode_decision(&original)),
            Ok(original.clone())
        );
        for (minimum, maximum) in [(3, 2), (1, 0), (1, 3)] {
            let invalid = VisibleModeDecision {
                allow_repetition: false,
                minimum,
                maximum,
                ..original.clone()
            };
            assert!(decode_mode_decision(encode_mode_decision(&invalid)).is_err());
        }
        let mut duplicate = original;
        duplicate.modes[1] = duplicate.modes[0];
        assert!(decode_mode_decision(encode_mode_decision(&duplicate)).is_err());
    }
}
