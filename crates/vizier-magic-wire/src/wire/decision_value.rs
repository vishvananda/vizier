//! Domain-preserving scalar values shared by public and private decisions.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    WireError, WireErrorKind, decode_basic_land_type_decision, decode_card_type_decision,
    decode_color, decode_object_id, decode_player, encode_basic_land_type_decision,
    encode_card_type_decision, encode_color, encode_object_id, encode_player, required,
};
use crate::PendingValueDecision;
use crate::state::DecisionValue;
use vizier_protocol::vizier::{
    core::v1 as core,
    mtg::{private::v2 as private, v2 as wire},
};
use vizier_protocol::{BOOLEAN_FALSE_CARD_NAME, BOOLEAN_TRUE_CARD_NAME};

// The public schema predates boolean scalar choices. Keep the new domain
// lossless on the existing oneof until a protocol schema revision is made.

pub(super) fn encode(value: DecisionValue) -> wire::DecisionValue {
    use wire::decision_value::Kind;
    wire::DecisionValue {
        kind: Some(match value {
            DecisionValue::VoteOption(index) => Kind::VoteOption(u32::from(index)),
            DecisionValue::CardName(value) => Kind::CardName(wire::CardNameId {
                value: value.index(),
            }),
            DecisionValue::CreatureType(value) => Kind::CreatureType(wire::SubtypeId {
                value: value.index(),
            }),
            DecisionValue::Color(value) => Kind::Color(encode_color(value)),
            DecisionValue::Bool(value) => Kind::CardName(wire::CardNameId {
                value: if value {
                    BOOLEAN_TRUE_CARD_NAME
                } else {
                    BOOLEAN_FALSE_CARD_NAME
                },
            }),
            DecisionValue::BasicLandType(value) => {
                Kind::CardName(encode_basic_land_type_decision(value))
            }
            DecisionValue::LandType(value) => Kind::LandType(i32::from(value.tag())),
            DecisionValue::CardType(value) => Kind::CardName(encode_card_type_decision(value)),
            DecisionValue::CounterKind(value) => {
                Kind::CounterKind(wire::CounterKindId { value: value.0 })
            }
            DecisionValue::Player(value) => Kind::Player(wire::DecisionPlayerId { value: value.0 }),
        }),
    }
}
pub(super) fn decode(value: wire::DecisionValue) -> Result<DecisionValue, WireError> {
    use wire::decision_value::Kind;
    Ok(match required(value.kind, "decision_value.kind")? {
        Kind::CardName(value) => match value.value {
            BOOLEAN_FALSE_CARD_NAME => DecisionValue::Bool(false),
            BOOLEAN_TRUE_CARD_NAME => DecisionValue::Bool(true),
            _ => decode_basic_land_type_decision(value)
                .map(DecisionValue::BasicLandType)
                .or_else(|| decode_card_type_decision(value).map(DecisionValue::CardType))
                .unwrap_or_else(|| {
                    DecisionValue::CardName(vizier_content_magic::CardNameId::from_index(
                        value.value,
                    ))
                }),
        },
        Kind::CreatureType(value) => {
            DecisionValue::CreatureType(vizier_content_magic::SubtypeId::from_index(value.value))
        }
        Kind::Color(value) => DecisionValue::Color(decode_color(value)?),
        Kind::CounterKind(value) => {
            DecisionValue::CounterKind(crate::state::CounterKindId(value.value))
        }
        Kind::Player(value) => DecisionValue::Player(vizier_core::PlayerId(value.value)),
        Kind::LandType(value) => DecisionValue::LandType(
            u8::try_from(value)
                .ok()
                .and_then(vizier_content_magic::LandType::from_tag)
                .ok_or_else(|| WireError::new(WireErrorKind::InvalidEnum, "choice.land_type"))?,
        ),
        Kind::VoteOption(index) => DecisionValue::VoteOption(
            u16::try_from(index)
                .ok()
                .filter(|index| *index < 63)
                .ok_or_else(|| WireError::new(WireErrorKind::InvalidEnum, "vote.option"))?,
        ),
    })
}
pub(super) fn domain(tag: u32) -> Result<vizier_rules::ScalarChoiceKind, WireError> {
    vizier_rules::ScalarChoiceKind::from_wire_tag(tag)
        .ok_or_else(|| WireError::new(WireErrorKind::InvalidEnum, "choice.domain"))
}
pub(super) fn encode_pending(value: &PendingValueDecision) -> private::PendingValueDecision {
    private::PendingValueDecision {
        id: Some(core::DecisionId { value: value.id.0 }),
        player: Some(encode_player(value.player)),
        authority: Some(encode_player(value.authority)),
        source: Some(encode_object_id(value.source)),
        expected_revision: Some(core::StateRevision {
            value: value.expected_revision.0,
        }),
        candidates: value.candidates.iter().copied().map(encode).collect(),
    }
}
pub(super) fn decode_pending(
    value: private::PendingValueDecision,
) -> Result<PendingValueDecision, WireError> {
    Ok(PendingValueDecision {
        id: vizier_core::DecisionId(required(value.id, "choice.id")?.value),
        player: decode_player(required(value.player, "choice.player")?),
        authority: decode_player(required(value.authority, "choice.authority")?),
        source: decode_object_id(required(value.source, "choice.source")?)?,
        expected_revision: vizier_core::StateRevision(
            required(value.expected_revision, "choice.revision")?.value,
        ),
        candidates: value
            .candidates
            .into_iter()
            .map(decode)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn encode_visible(value: &crate::VisibleValueDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision: Some(core::DecisionId { value: value.id.0 }),
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: false,
        prompt: match value.candidates.first() {
            Some(DecisionValue::VoteOption(_))
                if value
                    .labels
                    .iter()
                    .all(|label| label.starts_with("Option ")) =>
            {
                "Choose one"
            }
            Some(DecisionValue::VoteOption(_))
                if !value.labels.is_empty()
                    && value
                        .labels
                        .iter()
                        .all(|label| label.bytes().all(|b| b.is_ascii_digit())) =>
            {
                "Choose a number"
            }
            Some(DecisionValue::VoteOption(_)) => "Cast a vote",
            Some(DecisionValue::CreatureType(_)) => "Choose a creature type",
            // A card name choice as a permanent enters lists no candidate.
            Some(DecisionValue::CardName(_)) | None => "Choose a card name",
            Some(DecisionValue::Bool(_)) if value.labels == ["Yes", "No"] => "Choose yes or no",
            Some(DecisionValue::Bool(_)) => "Choose one",
            Some(DecisionValue::BasicLandType(_)) => "Choose a basic land type",
            Some(DecisionValue::LandType(_)) => "Choose a land type",
            Some(DecisionValue::CardType(_)) => "Choose a card type",
            Some(DecisionValue::CounterKind(_)) => "Choose a counter kind",
            Some(DecisionValue::Player(_)) => "Choose a player",
            Some(DecisionValue::Color(_)) => "Choose a color",
        }
        .to_owned(),
        request: Some(wire::typed_decision::Request::ValueChoice(
            wire::ValueSelectionRequest {
                candidates: value.candidates.iter().copied().map(encode).collect(),
                labels: value.labels.clone(),
            },
        )),
    }
}
pub(super) fn decode_visible(
    value: wire::TypedDecision,
) -> Result<crate::VisibleValueDecision, WireError> {
    let Some(wire::typed_decision::Request::ValueChoice(request)) = value.request else {
        return Err(WireError::new(WireErrorKind::InvalidEnum, "choice.request"));
    };
    Ok(crate::VisibleValueDecision {
        id: vizier_core::DecisionId(required(value.decision, "choice.id")?.value),
        revision: vizier_core::StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "choice.subject")?),
        authority: decode_player(required(value.authority, "choice.authority")?),
        labels: request.labels,
        candidates: request
            .candidates
            .into_iter()
            .map(decode)
            .collect::<Result<_, _>>()?,
    })
}
/// Decode a scalar choice response.
///
/// # Errors
/// Returns an error for missing fields or an invalid scalar value.
pub fn decode_value_selection(
    value: wire::ValueSelectionDecision,
) -> Result<crate::MagicCommand, WireError> {
    Ok(crate::MagicCommand::ChooseValue {
        decision_id: vizier_core::DecisionId(required(value.decision, "choice.id")?.value),
        decision_revision: vizier_core::StateRevision(value.decision_revision),
        value: decode(required(value.value, "choice.value")?)?,
    })
}
/// Encode a scalar choice response.
///
/// # Errors
/// Returns an error when the command is not a scalar choice response.
pub fn encode_value_selection(
    value: &crate::MagicCommand,
) -> Result<wire::ValueSelectionDecision, WireError> {
    let crate::MagicCommand::ChooseValue {
        decision_id,
        decision_revision,
        value,
    } = value
    else {
        return Err(WireError::new(WireErrorKind::InvalidEnum, "choice.command"));
    };
    Ok(wire::ValueSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        value: Some(encode(*value)),
    })
}

#[cfg(test)]
#[path = "decision_creature_type_tests.rs"]
pub(crate) mod tests;
