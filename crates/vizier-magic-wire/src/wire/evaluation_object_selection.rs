//! Private codec for a finite object-selection request.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, required,
};
use crate::state::{EvaluationRequest, ObjectSelectionInstruction};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(request: &ObjectSelectionInstruction) -> private::evaluation_request::Kind {
    private::evaluation_request::Kind::ObjectSelection(private::EvaluationObjectSelection {
        player: Some(encode_player(request.player)),
        candidates: request
            .candidates
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        count: u32::from(request.count),
        library_search: request.library_owner.is_some(),
        require_count: request.policy.require_count,
        ordered: request.policy.ordered,
        library_owner: request
            .library_owner
            .filter(|owner| *owner != request.player)
            .map(encode_player),
    })
}

pub(super) fn decode(
    request: private::EvaluationObjectSelection,
) -> Result<EvaluationRequest, WireError> {
    let player = decode_player(required(request.player, "object_selection.player")?);
    let library_owner = match (request.library_search, request.library_owner) {
        (true, Some(owner)) => Some(decode_player(owner)),
        (true, None) => Some(player),
        (false, None) => None,
        (false, Some(_)) => return Err(super::super::invalid()),
    };
    Ok(EvaluationRequest::ObjectSelection(
        ObjectSelectionInstruction {
            player,
            candidates: request
                .candidates
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
            count: u16::try_from(request.count).map_err(|_| super::super::invalid())?,
            library_owner,
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count: request.require_count,
                ordered: request.ordered,
            },
        },
    ))
}
