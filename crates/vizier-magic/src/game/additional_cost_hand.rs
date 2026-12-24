//! An entire hand is a no-choice cost, paid in one simultaneous batch.
use super::super::in_flight::InFlightSubject;
use super::super::payment::ManaSourcePaymentPlan;
use super::super::{EngineFault, MagicEngine};
use crate::state::{
    DiscardCause, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};
use vizier_content_magic::AdditionalCostDefinition;
use vizier_core::PlayerId;

pub(in crate::game) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    sources: &mut ManaSourcePaymentPlan,
) -> Result<(), EngineFault> {
    if !matches!(subject, InFlightSubject::ActivatedAbility(_))
        || !engine.ability_for_subject(subject).is_some_and(|ability| {
            ability.additional_costs == [AdditionalCostDefinition::DiscardHand]
        })
    {
        return Ok(());
    }
    let hand = engine.post_mana_hand(player, sources)?;
    let query = engine.query_environment().query(&hand.state);
    let mut batch = Vec::with_capacity(hand.cards.len());
    for object in hand.cards {
        let owner = query.owner(object).ok_or(EngineFault::AbilityDefinition)?;
        batch.push(
            ZoneChangeRequest::move_to(
                object,
                query.address().game,
                query.location(ZoneKind::Graveyard, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost)),
        );
    }
    if !batch.is_empty() {
        sources.zone_change_batches.push(batch);
    }
    Ok(())
}
