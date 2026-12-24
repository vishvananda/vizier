use super::*;
use std::collections::BTreeMap;
use vizier_core::PlayerId;

fn report(opportunities: Option<PaymentOpportunities>) -> RecipientPaymentReport {
    RecipientPaymentReport {
        plan: Some(RecipientPaymentPlan {
            decision: SimulationDecision {
                steps: vec![SimulationAction {
                    player: PlayerId(1),
                    kind: SimulationActionKind::Pay(vizier_magic::SimulationPaymentSelection {
                        floating_assignments: Vec::new(),
                        triggered_mana: BTreeMap::default(),
                        assist_player: None,
                        assist_amount: None,
                        phyrexian_life: 0,
                        sources: Vec::new(),
                        special_sources: Vec::new(),
                        floating: Vec::new(),
                        sacrifices: Vec::new(),
                        counters: Vec::new(),
                    }),
                }],
            },
            life_after: 20,
            opportunities,
            assumes_no_responses: false,
            changed_from_announcement: false,
        }),
        candidates: 1,
        nodes: 1,
        truncated: false,
    }
}

#[test]
fn payment_scope_roundtrip_preserves_unevaluated_opportunities() {
    super::super::phyrexian_payment_tests::life_payment_round_trips_view_action_and_stored_command(
    );
    for opportunities in [
        None,
        Some(PaymentOpportunities {
            affordable: 2,
            offered_now: 1,
        }),
    ] {
        let bytes = encode_recipient_payment_report(9, &report(opportunities));
        let (epoch, decoded) = decode_recipient_payment_report(&bytes).expect("decode");
        assert_eq!(epoch, 9);
        assert_eq!(decoded.plan.expect("plan").opportunities, opportunities);
    }
}

#[test]
fn absent_scope_preserves_legacy_forecast_meaning() {
    let bytes = encode_recipient_payment_report(9, &report(Some(PaymentOpportunities::default())));
    // A zero-valued enum is omitted, exactly as in the legacy schema.
    let value = wire::PaymentPlanResponse::decode(bytes.as_slice()).expect("proto");
    assert_eq!(value.outcome_scope, 0);
    let (_, decoded) = decode_recipient_payment_report(&bytes).expect("legacy");
    assert_eq!(
        decoded.plan.expect("plan").opportunities,
        Some(PaymentOpportunities::default())
    );
}

#[test]
fn cost_boundary_rejects_forecast_claims_and_unknown_scopes() {
    let bytes = encode_recipient_payment_report(9, &report(None));
    let original = wire::PaymentPlanResponse::decode(bytes.as_slice()).expect("proto");
    for bad in [
        wire::PaymentPlanResponse {
            schema_version: 1,
            ..original.clone()
        },
        wire::PaymentPlanResponse {
            affordable_opportunities: 1,
            ..original.clone()
        },
        wire::PaymentPlanResponse {
            offered_opportunities: 1,
            ..original.clone()
        },
        wire::PaymentPlanResponse {
            assumes_no_responses: true,
            ..original.clone()
        },
        wire::PaymentPlanResponse {
            outcome_scope: 2,
            ..original
        },
    ] {
        assert!(decode_recipient_payment_report(&bad.encode_to_vec()).is_err());
    }
}
