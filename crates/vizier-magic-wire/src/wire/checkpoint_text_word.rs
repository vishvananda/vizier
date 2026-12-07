use vizier_core::{DecisionId, ObjectId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::private::v2 as private};

use super::{
    InFlightAction, InFlightStage, MagicCommand, PendingTextWordDecision, WireError,
    decode_object_id, decode_text_word_domain, decode_text_word_substitution, encode_object_id,
    encode_text_word_domain, encode_text_word_substitution, required,
};

pub(super) fn encode_selection(
    decision_id: DecisionId,
    decision_revision: StateRevision,
    substitution: crate::state::TextWordSubstitution,
) -> private::StoredTextWordSubstitutionDecision {
    private::StoredTextWordSubstitutionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: Some(core::StateRevision {
            value: decision_revision.0,
        }),
        substitution: Some(encode_text_word_substitution(substitution)),
    }
}

pub(super) fn decode_selection(
    value: private::StoredTextWordSubstitutionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseTextWordSubstitution {
        decision_id: DecisionId(required(value.decision, "stored.text_word.decision")?.value),
        decision_revision: StateRevision(
            required(
                value.decision_revision,
                "stored.text_word.decision_revision",
            )?
            .value,
        ),
        substitution: decode_text_word_substitution(required(
            value.substitution,
            "stored.text_word.substitution",
        )?)?,
    })
}

pub(super) fn encode_stage(
    target: ObjectId,
    domain: vizier_content_magic::TextWordDomain,
) -> private::InFlightTextWordStage {
    private::InFlightTextWordStage {
        target: Some(encode_object_id(target)),
        domain: encode_text_word_domain(domain),
    }
}

pub(super) fn decode_stage(
    value: private::InFlightTextWordStage,
) -> Result<InFlightStage, WireError> {
    Ok(InFlightStage::TextWordChoice {
        target: decode_object_id(required(value.target, "in_flight.text_word.target")?)?,
        domain: decode_text_word_domain(value.domain, "in_flight.text_word.domain")?,
    })
}

pub(super) fn pending_matches(
    in_flight: &InFlightAction,
    value: &PendingTextWordDecision,
    target: ObjectId,
    domain: vizier_content_magic::TextWordDomain,
) -> bool {
    value.id == in_flight.decision
        && value.expected_revision == in_flight.decision_revision
        && value.source == in_flight.subject.object()
        && value.player == in_flight.decision_player
        && value.target == target
        && value.domain == domain
}
