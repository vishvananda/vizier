//! Commit the offered mana and named additional-cost creature through the wire.
use super::A;
use crate::common::issued;
use vizier_core::ObjectId;
use vizier_magic_wire::state::ManaKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
    PendingManaPaymentDecision, ViewerProjection,
};

pub(super) fn pay_blight(
    game: &mut MagicEngine,
    id: &mut u64,
    pending: &PendingManaPaymentDecision,
    payer: ObjectId,
) {
    assert_eq!(pending.player, A);
    assert_eq!(pending.authority, A);
    assert!(pending.sacrifices.contains(&payer), "payer must be offered");
    let mana_before = game.state().root_instance().players[&A]
        .mana
        .iter()
        .map(|unit| unit.amount.get())
        .sum::<i64>();
    assert_eq!(mana_before, 5);
    let view = game.project_with(&mut ViewerProjection::for_player_view(A, 7));
    let offer = view.payment.as_ref().expect("recipient payment offer");
    assert_eq!(offer.authority, A);
    assert_eq!(offer.id, pending.id);
    assert_eq!(offer.revision, pending.expected_revision);
    assert_eq!(offer.floating.len(), 5);
    assert!(offer.floating.iter().all(|mana| mana.kind == ManaKind::Red));
    let command = MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            floating: offer.floating.iter().map(|mana| mana.unit).collect(),
            sacrifices: vec![payer],
            ..PaymentSelection::default()
        }),
    };
    let outcome = issued(game, id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "payment: {outcome:?}"
    );
    assert_eq!(
        game.state().root_instance().players[&A]
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        0,
        "all five mana paid"
    );
}
