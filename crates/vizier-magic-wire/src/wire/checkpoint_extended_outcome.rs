use super::{InFlightAction, InFlightStage, MagicOutcome, text_word};

pub(super) fn validate_extended_in_flight_outcome(
    in_flight: &InFlightAction,
    outcome: &MagicOutcome,
) -> bool {
    match (&in_flight.stage, outcome) {
        (
            InFlightStage::TextWordChoice { target, domain },
            MagicOutcome::SuspendedTextWord(value),
        ) => {
            text_word::pending_matches(in_flight, value, *target, *domain)
                && value.authority == in_flight.decision_player
        }
        (
            InFlightStage::ReplacementChoice { options, .. },
            MagicOutcome::SuspendedReplacement(value),
        ) => {
            value.id == in_flight.decision
                && value.expected_revision == in_flight.decision_revision
                && value.player == in_flight.decision_player
                && value.authority == in_flight.decision_player
                && value.options == *options
        }
        (
            InFlightStage::ObjectGroupChoice {
                source,
                kind,
                minimum,
                maximum,
                ordered,
                candidates,
            },
            MagicOutcome::SuspendedObjectGroup(value),
        ) => {
            value.id == in_flight.decision
                && value.expected_revision == in_flight.decision_revision
                && value.player == in_flight.decision_player
                && value.authority == in_flight.decision_player
                && value.source == *source
                && value.kind == *kind
                && value.minimum == *minimum
                && value.maximum == *maximum
                && value.ordered == *ordered
                && value.candidates == *candidates
        }
        (
            InFlightStage::ComponentChoice {
                source,
                candidates,
                chosen,
            },
            MagicOutcome::SuspendedComponent(value),
        ) => {
            value.id == in_flight.decision
                && value.expected_revision == in_flight.decision_revision
                && value.player == in_flight.decision_player
                && value.authority == in_flight.decision_player
                && value.source == *source
                && value.candidates == *candidates
                && chosen.is_none()
        }
        (
            InFlightStage::DiscardPlacementChoice { source, cards },
            MagicOutcome::SuspendedDiscardPlacement(value),
        ) => {
            value.id == in_flight.decision
                && value.expected_revision == in_flight.decision_revision
                && value.player == in_flight.decision_player
                && value.authority == in_flight.decision_player
                && value.source == *source
                && value.cards == *cards
        }
        _ => false,
    }
}
