//! Recipient-only payment recommendations and announcement continuation steps.
use prost::Message;
use vizier_magic::{
    PaymentOpportunities, RecipientPaymentPlan, RecipientPaymentReport, SimulationAction,
    SimulationActionKind, SimulationDecision,
};
use vizier_protocol::vizier::{analysis::v8 as analysis, recipient::v1 as wire};

use super::{WireError, WireErrorKind, analysis_action};

const RECIPIENT_PAYMENT_REPORT_VERSION: u32 = 2;

#[must_use]
pub fn encode_recipient_action(action: &SimulationAction) -> Vec<u8> {
    analysis_action::encode(action).encode_to_vec()
}

/// # Errors
/// Rejects malformed or oversized recipient action bytes.
pub fn decode_recipient_action(bytes: &[u8]) -> Result<SimulationAction, WireError> {
    if bytes.len() > 65_536 {
        return Err(error(WireErrorKind::MessageTooLarge));
    }
    let action = analysis::SimulationAction::decode(bytes)
        .map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    analysis_action::decode(action)
}

#[must_use]
pub fn encode_recipient_payment_report(epoch: u64, report: &RecipientPaymentReport) -> Vec<u8> {
    let plan = report.plan.as_ref();
    let cost_boundary = plan.is_some_and(|plan| plan.opportunities.is_none());
    wire::PaymentPlanResponse {
        // Older clients must reject cost-only counts rather than interpreting
        // their zero wire defaults as an evaluated forecast.
        schema_version: if cost_boundary {
            RECIPIENT_PAYMENT_REPORT_VERSION
        } else {
            1
        },
        root_epoch: epoch,
        steps: plan.map_or_else(Vec::new, |plan| {
            plan.decision
                .steps
                .iter()
                .map(analysis_action::encode)
                .collect()
        }),
        life_after: plan.map_or(0, |plan| plan.life_after),
        affordable_opportunities: plan
            .and_then(|plan| plan.opportunities)
            .map_or(0, |value| value.affordable),
        offered_opportunities: plan
            .and_then(|plan| plan.opportunities)
            .map_or(0, |value| value.offered_now),
        assumes_no_responses: plan.is_some_and(|plan| plan.assumes_no_responses),
        candidates: u32::try_from(report.candidates).unwrap_or(u32::MAX),
        nodes: report.nodes,
        truncated: report.truncated,
        changed_from_announcement: plan.is_some_and(|plan| plan.changed_from_announcement),
        outcome_scope: if cost_boundary {
            wire::PaymentOutcomeScope::CostBoundary as i32
        } else {
            wire::PaymentOutcomeScope::TriggerForecast as i32
        },
    }
    .encode_to_vec()
}

/// # Errors
/// Rejects stale-format responses, invalid epochs/bounds and any steps other
/// than one player's explicit sources followed by exactly one payment commit.
pub fn decode_recipient_payment_report(
    bytes: &[u8],
) -> Result<(u64, RecipientPaymentReport), WireError> {
    if bytes.len() > 65_536 {
        return Err(error(WireErrorKind::MessageTooLarge));
    }
    let value = wire::PaymentPlanResponse::decode(bytes)
        .map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    if ![1, RECIPIENT_PAYMENT_REPORT_VERSION].contains(&value.schema_version) {
        return Err(error(WireErrorKind::UnsupportedVersion));
    }
    if value.root_epoch == 0 {
        return Err(error(WireErrorKind::InvalidId));
    }
    let scope = wire::PaymentOutcomeScope::try_from(value.outcome_scope)
        .map_err(|_| error(WireErrorKind::InvalidDomain))?;
    if value.schema_version == 1 && scope != wire::PaymentOutcomeScope::TriggerForecast {
        return Err(error(WireErrorKind::InvalidDomain));
    }
    if scope == wire::PaymentOutcomeScope::CostBoundary
        && (value.affordable_opportunities != 0
            || value.offered_opportunities != 0
            || value.assumes_no_responses)
    {
        return Err(error(WireErrorKind::InvalidDomain));
    }
    if value.steps.len() > 32
        || value.candidates > 128
        || value.nodes > 4096
        || value.affordable_opportunities > 64
        || value.offered_opportunities > 1024
    {
        return Err(error(WireErrorKind::InvalidDomain));
    }
    let steps = value
        .steps
        .into_iter()
        .map(analysis_action::decode)
        .collect::<Result<Vec<_>, _>>()?;
    // A plan is one whole payment.
    let plan = if steps.is_empty() {
        None
    } else {
        if !matches!(steps.as_slice(), [step] if matches!(step.kind, SimulationActionKind::Pay(_)))
        {
            return Err(error(WireErrorKind::InvalidDomain));
        }
        Some(RecipientPaymentPlan {
            decision: SimulationDecision { steps },
            life_after: value.life_after,
            opportunities: (scope == wire::PaymentOutcomeScope::TriggerForecast).then_some(
                PaymentOpportunities {
                    affordable: value.affordable_opportunities,
                    offered_now: value.offered_opportunities,
                },
            ),
            assumes_no_responses: value.assumes_no_responses,
            changed_from_announcement: value.changed_from_announcement,
        })
    };
    Ok((
        value.root_epoch,
        RecipientPaymentReport {
            plan,
            candidates: value.candidates as usize,
            nodes: value.nodes,
            truncated: value.truncated,
        },
    ))
}

fn error(kind: WireErrorKind) -> WireError {
    WireError {
        kind,
        field: "recipient_payment",
    }
}

#[cfg(test)]
#[path = "recipient_payment_tests.rs"]
mod tests;
