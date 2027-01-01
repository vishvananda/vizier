//! Wire form of a complete recipient-visible queued trigger batch.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Wired, invalid, references, semantic_references};
use vizier_core::PlayerId;
use vizier_magic::{SemanticObjectReferences, SemanticPendingTriggerOrder, SemanticQueuedTrigger};
use vizier_protocol::vizier::recipient::v1 as proto;

pub(super) fn encode_pending_trigger_order(
    value: &SemanticPendingTriggerOrder,
) -> Wired<proto::PendingTriggerOrder> {
    Ok(proto::PendingTriggerOrder {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        queued: encode_queue(&value.queued)?,
    })
}

pub(super) fn encode_queue(value: &[SemanticQueuedTrigger]) -> Wired<Vec<proto::References>> {
    value.iter()
            .map(|row| {
                let (source, triggered, inherent) = match row {
                    SemanticQueuedTrigger::Card {
                        source,
                        announcement,
                    } => (Some(*source), Some(announcement.clone()), None),
                    SemanticQueuedTrigger::Inherent(announcement) => {
                        (None, None, Some(announcement.clone()))
                    }
                };
                references(&SemanticObjectReferences {
                    source_control_epoch: None,
                    spell_is_copy: false,
                    sneak_defender: None,
                    source,
                    triggered,
                    inherent,
                    choices: None,
                    paid_cost: None,
                    activated: None,
                    target_groups: Vec::new(),
                    ordered: Vec::new(),
                })
            })
            .collect()
}

pub(super) fn semantic_pending_trigger_order(
    value: proto::PendingTriggerOrder,
) -> Wired<SemanticPendingTriggerOrder> {
    Ok(SemanticPendingTriggerOrder {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        queued: semantic_queue(value.queued)?,
    })
}

pub(super) fn semantic_queue(value: Vec<proto::References>) -> Wired<Vec<SemanticQueuedTrigger>> {
    value.into_iter()
            .map(|entry| {
                let references = semantic_references(entry)?;
                if references.source_control_epoch.is_some()
                    || references.spell_is_copy
                    || references.sneak_defender.is_some()
                    || references.choices.is_some()
                    || references.paid_cost.is_some()
                    || references.activated.is_some()
                    || !references.target_groups.is_empty()
                    || !references.ordered.is_empty()
                {
                    return Err(invalid("graph.pending_trigger_order.queued"));
                }
                match (references.source, references.triggered, references.inherent) {
                    (Some(source), Some(announcement), None) => Ok(SemanticQueuedTrigger::Card {
                        source,
                        announcement,
                    }),
                    (None, None, Some(announcement)) => {
                        Ok(SemanticQueuedTrigger::Inherent(announcement))
                    }
                    (None, None | Some(_), None)
                    | (None | Some(_), Some(_), Some(_))
                    | (Some(_), None, None | Some(_)) => {
                        Err(invalid("graph.pending_trigger_order.origin"))
                    }
                }
            })
            .collect()
}
