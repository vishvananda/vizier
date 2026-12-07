//! Private command and pending decision encoding for the mixed proliferate choice.

use super::{
    DecisionId, MagicCommand, StateRevision, WireError, core, decode_object_id, decode_player,
    encode_object_id, encode_player, private, required,
};
use crate::PendingProliferateDecision;

pub(super) fn encode_pending(
    value: &PendingProliferateDecision,
) -> private::PendingProliferateDecision {
    private::PendingProliferateDecision {
        decision: Some(core::DecisionId { value: value.id.0 }),
        player: Some(encode_player(value.player)),
        authority: Some(encode_player(value.authority)),
        expected_revision: Some(core::StateRevision {
            value: value.expected_revision.0,
        }),
        candidates: value
            .candidates
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        players: value.players.iter().copied().map(encode_player).collect(),
    }
}

pub(super) fn pending_decision(
    value: &PendingProliferateDecision,
) -> super::EncodedPendingDecision {
    super::EncodedPendingDecision::Proliferate(encode_pending(value))
}

pub(super) fn decode_pending(
    value: private::PendingProliferateDecision,
) -> Result<PendingProliferateDecision, WireError> {
    Ok(PendingProliferateDecision {
        id: DecisionId(required(value.decision, "proliferate.decision")?.value),
        player: decode_player(required(value.player, "proliferate.player")?),
        authority: decode_player(required(value.authority, "proliferate.authority")?),
        expected_revision: StateRevision(
            required(value.expected_revision, "proliferate.expected_revision")?.value,
        ),
        candidates: value
            .candidates
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        players: value.players.into_iter().map(decode_player).collect(),
    })
}

pub(super) fn encode_command(
    value: &MagicCommand,
) -> Option<private::StoredProliferateSelectionDecision> {
    let MagicCommand::ChooseProliferate {
        decision_id,
        decision_revision,
        objects,
        players,
    } = value
    else {
        return None;
    };
    Some(private::StoredProliferateSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: Some(core::StateRevision {
            value: decision_revision.0,
        }),
        objects: objects.iter().copied().map(encode_object_id).collect(),
        players: players.iter().copied().map(encode_player).collect(),
    })
}

pub(super) fn decode_command(
    value: private::StoredProliferateSelectionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseProliferate {
        decision_id: DecisionId(required(value.decision, "stored.proliferate.decision")?.value),
        decision_revision: StateRevision(
            required(value.decision_revision, "stored.proliferate.revision")?.value,
        ),
        objects: value
            .objects
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        players: value.players.into_iter().map(decode_player).collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_core::{ObjectId, PlayerId};

    pub(crate) fn proliferate_private_choice_round_trips_mixed_selection() {
        let decision = PendingProliferateDecision {
            id: DecisionId(19),
            player: PlayerId(1),
            authority: PlayerId(1),
            expected_revision: StateRevision(24),
            candidates: vec![ObjectId::from_parts(1, 1)],
            players: vec![PlayerId(1), PlayerId(2)],
        };
        assert_eq!(decode_pending(encode_pending(&decision)).unwrap(), decision);
        let command = decision
            .choose(decision.candidates.clone(), vec![PlayerId(2)])
            .unwrap();
        assert_eq!(
            decode_command(encode_command(&command).unwrap()).unwrap(),
            command
        );
    }
}
