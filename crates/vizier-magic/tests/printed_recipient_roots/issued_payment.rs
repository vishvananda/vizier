use super::{A, B};
use vizier_core::{ActorId, ClientCommandId, Hash256};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, SemanticLocation, SemanticRegionHandle,
    ViewerProjection,
};

/// Plan one payment from the recipient's serialized view. The host only
/// binds the action after the planner has returned a complete payment.
pub(crate) fn issued_payment(
    engine: &mut MagicEngine,
    pending: &vizier_magic_wire::PendingManaPaymentDecision,
    id: ClientCommandId,
) -> MagicOutcome {
    use vizier_magic_wire::{
        ManaPaymentChoice, PaymentOutcomeScope, PaymentPlanningLimits, RecipientPaymentFactsSource,
    };
    let viewer = pending.player;
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let restored = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(restored, view);
    let authority = restored
        .view()
        .payment
        .as_ref()
        .expect("payment offer")
        .authority;
    assert_eq!(authority, viewer);
    let facts = RecipientPaymentFactsSource;
    let recipient = restored.recipient();
    let request = recipient.search_request(&facts, &[], 1, [0; 32]);
    let report = vizier_magic_wire::plan_recipient_payment_with_picks(
        engine.card_pack(),
        &request,
        restored.view(),
        &[],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("recipient payment plan");
    let plan = report.plan.expect("payable cast");
    let [step] = plan.decision.steps.as_slice() else {
        panic!("expected a single complete payment")
    };
    let wire = vizier_magic_wire::encode_recipient_action(step);
    let action = vizier_magic_wire::decode_recipient_action(&wire).unwrap();
    assert_eq!(&action, step);
    let fence = engine.player_view_fence();
    let other = if viewer == A { B } else { A };
    let actor = ActorId(100 + u64::from(viewer.0));
    let before = engine.state().clone();
    assert!(
        engine
            .player_view_dispatch_at(
                &fence,
                &mut ViewerProjection::for_player_view(other, 7),
                &action,
                ActorId(100 + u64::from(other.0)),
                id
            )
            .is_err()
    );
    assert_eq!(engine.state(), &before);
    let (meta, bound) = engine
        .player_view_dispatch_at(&fence, &mut projection, &action, actor, id)
        .unwrap();
    assert!(
        matches!(&bound, MagicCommand::ChoosePayment { decision_id, decision_revision, choice: ManaPaymentChoice::Pay(_) }
        if *decision_id == pending.id && *decision_revision == pending.expected_revision)
    );
    let outcome = engine.submit(meta, bound);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "payment: {outcome:?}"
    );
    let after = engine.state().clone();
    assert!(
        engine
            .player_view_dispatch_at(&fence, &mut projection, &action, actor, id)
            .is_err()
    );
    assert_eq!(engine.state(), &after);
    outcome
}
