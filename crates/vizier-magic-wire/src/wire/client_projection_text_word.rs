use vizier_core::{DecisionId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, decode_basic_land_type, decode_color, decode_player, decode_text_word_domain,
    encode_basic_land_type, encode_color, encode_player, encode_text_word_domain, required,
};
use crate::{VisibleTextWordDecision, WireErrorKind};

pub(super) fn encode_text_word_decision(value: &VisibleTextWordDecision) -> wire::TypedDecision {
    let (basic_land_type_options, color_options) = match value.domain {
        vizier_content_magic::TextWordDomain::BasicLandType => (
            vizier_content_magic::BasicLandType::ALL
                .into_iter()
                .map(encode_basic_land_type)
                .collect(),
            Vec::new(),
        ),
        vizier_content_magic::TextWordDomain::Color => (
            Vec::new(),
            crate::state::Color::ALL
                .into_iter()
                .map(encode_color)
                .collect(),
        ),
        vizier_content_magic::TextWordDomain::ColorOrBasicLandType => (
            vizier_content_magic::BasicLandType::ALL
                .into_iter()
                .map(encode_basic_land_type)
                .collect(),
            crate::state::Color::ALL
                .into_iter()
                .map(encode_color)
                .collect(),
        ),
    };
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::TextWordSubstitution(
            wire::TextWordSubstitutionRequest {
                target: Some(core::ViewHandle {
                    value: value.target,
                }),
                domain: encode_text_word_domain(value.domain),
                basic_land_type_options,
                color_options,
            },
        )),
    }
}

pub(super) fn decode_text_word_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleTextWordDecision, WireError> {
    let wire::typed_decision::Request::TextWordSubstitution(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    let domain = decode_text_word_domain(choice.domain, "text_word.domain")?;
    let basic_land_type_options = choice
        .basic_land_type_options
        .into_iter()
        .map(|option| decode_basic_land_type(option, "text_word.basic_land_type_options"))
        .collect::<Result<Vec<_>, _>>()?;
    let color_options = choice
        .color_options
        .into_iter()
        .map(decode_color)
        .collect::<Result<Vec<_>, _>>()?;
    let options_are_exact = match domain {
        vizier_content_magic::TextWordDomain::BasicLandType => {
            basic_land_type_options == vizier_content_magic::BasicLandType::ALL
                && color_options.is_empty()
        }
        vizier_content_magic::TextWordDomain::Color => {
            basic_land_type_options.is_empty() && color_options == crate::state::Color::ALL
        }
        vizier_content_magic::TextWordDomain::ColorOrBasicLandType => {
            basic_land_type_options == vizier_content_magic::BasicLandType::ALL
                && color_options == crate::state::Color::ALL
        }
    };
    if value.cancelable || !options_are_exact {
        return Err(WireError::new(WireErrorKind::OutOfRange, "text_word"));
    }
    Ok(VisibleTextWordDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: false,
        prompt: value.prompt,
        target: required(choice.target, "text_word.target")?.value,
        domain,
    })
}
