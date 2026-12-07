use vizier_core::{DecisionId, ObjectId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    MagicCommand, WireError, WireErrorKind, decode_player, encode_player, required, resolve_handle,
};

/// Resolves the visible permanent handles and player IDs in a proliferate answer.
///
/// # Errors
/// Returns an error for a missing decision or an unissued permanent handle.
pub fn decode_proliferate_selection(
    value: wire::ProliferateSelectionDecision,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseProliferate {
        decision_id: DecisionId(required(value.decision, "proliferate.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        objects: value
            .objects
            .into_iter()
            .map(|handle| resolve_handle(handle.value, &resolve, "proliferate.object"))
            .collect::<Result<_, _>>()?,
        players: value.players.into_iter().map(decode_player).collect(),
    })
}

/// Projects a proliferate answer to visible handles.
///
/// # Errors
/// Returns an error for a wrong command or an unissued permanent handle.
pub fn encode_proliferate_selection(
    value: &MagicCommand,
    project: impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ProliferateSelectionDecision, WireError> {
    let MagicCommand::ChooseProliferate {
        decision_id,
        decision_revision,
        objects,
        players,
    } = value
    else {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "proliferate.kind",
        ));
    };
    Ok(wire::ProliferateSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        objects: objects
            .iter()
            .map(|object| {
                project(*object)
                    .map(|value| core::ViewHandle { value })
                    .ok_or_else(|| {
                        WireError::new(WireErrorKind::UnissuedHandle, "proliferate.object")
                    })
            })
            .collect::<Result<_, _>>()?,
        players: players.iter().copied().map(encode_player).collect(),
    })
}
