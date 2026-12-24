//! Ordinary revelation and miracle's linked observation share one disclosure path.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction, InitialMutation,
};
pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    mutation: &InitialMutation,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    match mutation {
        InitialMutation::MiracleReveal(card) => super::super::super::miracle::draw::stage_reveal(
            transaction,
            context,
            cause,
            parent,
            *card,
        ),
        InitialMutation::Reveal(card) => {
            super::super::draw::stage_reveal_to_all(transaction, context, cause, parent, *card)
        }
        InitialMutation::RevealKnowledge(_)
        | InitialMutation::Events(_)
        | InitialMutation::Library(_)
        | InitialMutation::Draw(_)
        | InitialMutation::RandomDiscard(_)
        | InitialMutation::ZoneChanges(_)
        | InitialMutation::ConditionalZoneMove(_)
        | InitialMutation::ReturnTransformed { .. }
        | InitialMutation::EnterAttacking { .. }
        | InitialMutation::ReleaseLinkedExiles { .. }
        | InitialMutation::ApplyMovedObjectEffects { .. }
        | InitialMutation::CaptureTurnStart(_)
        | InitialMutation::CompleteOpeningRound => Err(EngineFault::InvalidResolutionEffect),
    }
}
