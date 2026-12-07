use super::client_rules_text_projection::{decode_rules_text_block, encode_rules_text_block};
use super::{
    WireError, WireErrorKind, bounded, decode_ability_definition_id, decode_player,
    encode_ability_definition_id, encode_player, required,
};
use crate::{MagicCommand, VisibleTriggerOrderCandidate, VisibleTriggerOrderDecision};
use std::collections::BTreeSet;
use vizier_core::{DecisionId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

/// Decode opaque option IDs; the engine checks the full current permutation.
///
/// # Errors
/// Rejects missing fences, duplicate/zero options, and oversized answers.
pub fn decode_trigger_order_selection(
    value: wire::TriggerOrderDecision,
) -> Result<MagicCommand, WireError> {
    validate_order(&value.order)?;
    Ok(MagicCommand::ChooseTriggerOrder {
        decision_id: DecisionId(required(value.decision, "trigger_order.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        order: value.order,
    })
}

/// Encode a trigger-order answer.
///
/// # Errors
/// Rejects another command kind or an invalid option list.
pub fn encode_trigger_order_selection(
    value: &MagicCommand,
) -> Result<wire::TriggerOrderDecision, WireError> {
    let MagicCommand::ChooseTriggerOrder {
        decision_id,
        decision_revision,
        order,
    } = value
    else {
        return Err(invalid());
    };
    validate_order(order)?;
    Ok(wire::TriggerOrderDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        order: order.clone(),
    })
}

fn invalid() -> WireError {
    WireError::new(WireErrorKind::InvalidDecision, "trigger_order")
}
fn validate_order(order: &[u32]) -> Result<(), WireError> {
    bounded(order.len(), "trigger_order.order")?;
    if order.len() < 2
        || order.contains(&0)
        || order.iter().collect::<BTreeSet<_>>().len() != order.len()
    {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn encode_decision(value: &VisibleTriggerOrderDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision: Some(core::DecisionId { value: value.id.0 }),
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: false,
        prompt: "Order triggers from bottom to top of the stack".to_owned(),
        request: Some(wire::typed_decision::Request::TriggerOrder(
            wire::TriggerOrderRequest {
                candidates: value
                    .candidates
                    .iter()
                    .map(|candidate| wire::TriggerOrderCandidate {
                        option_id: candidate.id,
                        source: candidate.source.map(|value| core::ViewHandle { value }),
                        ability: candidate.ability.map(encode_ability_definition_id),
                        rules_text: candidate
                            .rules_text
                            .iter()
                            .map(encode_rules_text_block)
                            .collect(),
                        rules_text_complete: candidate.rules_text_complete,
                    })
                    .collect(),
            },
        )),
    }
}

pub(super) fn decode_decision(
    value: wire::TypedDecision,
) -> Result<VisibleTriggerOrderDecision, WireError> {
    let wire::typed_decision::Request::TriggerOrder(request) =
        required(value.request, "trigger_order.request")?
    else {
        return Err(invalid());
    };
    bounded(request.candidates.len(), "trigger_order.candidates")?;
    if value.cancelable || request.candidates.len() < 2 {
        return Err(invalid());
    }
    let candidates = request
        .candidates
        .into_iter()
        .enumerate()
        .map(|(index, candidate)| {
            if usize::try_from(candidate.option_id).ok() != Some(index + 1) {
                return Err(invalid());
            }
            Ok(VisibleTriggerOrderCandidate {
                id: candidate.option_id,
                source: candidate.source.map(|source| source.value),
                ability: candidate
                    .ability
                    .map(|value| decode_ability_definition_id(Some(value), "trigger_order.ability"))
                    .transpose()?,
                rules_text: candidate
                    .rules_text
                    .into_iter()
                    .map(decode_rules_text_block)
                    .collect::<Result<_, _>>()?,
                rules_text_complete: candidate.rules_text_complete,
            })
        })
        .collect::<Result<_, WireError>>()?;
    Ok(VisibleTriggerOrderDecision {
        id: DecisionId(required(value.decision, "trigger_order.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "trigger_order.subject")?),
        authority: decode_player(required(value.authority, "trigger_order.authority")?),
        candidates,
    })
}
