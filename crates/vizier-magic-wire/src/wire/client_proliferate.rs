use std::collections::BTreeSet;

use vizier_core::{DecisionId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{WireError, WireErrorKind, decode_player, encode_player, required};
use crate::VisibleProliferateDecision;

pub(super) fn encode(value: &VisibleProliferateDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: false,
        prompt: "Choose any number of permanents and/or players to proliferate".into(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::Proliferate(
            wire::ProliferateSelectionRequest {
                permanents: value
                    .objects
                    .iter()
                    .map(|value| core::ViewHandle { value: *value })
                    .collect(),
                players: value.players.iter().copied().map(encode_player).collect(),
            },
        )),
    }
}

pub(super) fn decode(
    mut value: wire::TypedDecision,
) -> Result<VisibleProliferateDecision, WireError> {
    let wire::typed_decision::Request::Proliferate(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    let objects: Vec<u64> = choice
        .permanents
        .into_iter()
        .map(|handle| handle.value)
        .collect();
    let players: Vec<_> = choice.players.into_iter().map(decode_player).collect();
    if objects.iter().copied().collect::<BTreeSet<_>>().len() != objects.len()
        || players.iter().copied().collect::<BTreeSet<_>>().len() != players.len()
    {
        return Err(WireError::new(
            WireErrorKind::DuplicateKey,
            "proliferate.candidates",
        ));
    }
    Ok(VisibleProliferateDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        objects,
        players,
    })
}
