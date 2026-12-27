//! Buyback shares the ordinary casting cost and zone-change owners.
#[cfg(test)]
#[path = "buyback_tests.rs"]
pub(crate) mod tests;

use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use super::{CommandRejection, EngineFault, MagicEngine, MagicOutcome};
use crate::state::{ObjectRole, StackChoices, ZoneChangeRequest, ZoneDestination, ZoneKind};
use std::borrow::Cow;
use vizier_content_magic::{AbilityDefinition, BuybackDefinition};
use vizier_core::{ObjectId, PlayerId};

impl MagicEngine {
    pub(super) fn buyback_cost(&self, subject: InFlightSubject) -> Option<&BuybackDefinition> {
        let face = match subject {
            InFlightSubject::Cast(object) => self.selected_spell_face(object)?,
            InFlightSubject::CastBack(object) => {
                self.pack.cast_back_face(self.card_definition(object)?)?
            }
            _ => return None,
        };
        self.pack.catalog().face(face)?.buyback.as_ref()
    }

    pub(super) fn cost_ability_for_subject(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Cow<'_, AbilityDefinition>> {
        let ability = self.ability_for_subject(subject)?;
        // The parts of a keyword cost that an offer of {0} replaces.
        if super::keyword_offer::replaces(subject, choices) {
            let mut ability = ability.clone();
            ability.additional_costs.clear();
            return Some(Cow::Owned(ability));
        }
        let Some(buyback) = choices
            .buyback_paid
            .then(|| self.buyback_cost(subject))
            .flatten()
        else {
            return Some(Cow::Borrowed(ability));
        };
        if buyback.additional_costs.is_empty() {
            return Some(Cow::Borrowed(ability));
        }
        let mut ability = ability.clone();
        ability
            .additional_costs
            .extend_from_slice(&buyback.additional_costs);
        Some(Cow::Owned(ability))
    }

    pub(super) fn elect_buyback(
        &mut self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> MagicOutcome {
        if choices.buyback_paid || self.buyback_cost(subject).is_none() {
            return super::command::rejected(CommandRejection::IllegalPaymentDecision);
        }
        let Some(pending) = self.in_flight.as_mut() else {
            return super::command::rejected(CommandRejection::IllegalPaymentDecision);
        };
        if let Err(error) = pending.record_buyback() {
            return super::command::faulted(error);
        }
        self.pending_payment().map_or_else(
            || super::command::faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    }
}

pub(super) fn resolved_move(
    query: RulesQuery<'_>,
    object: ObjectId,
    owner: PlayerId,
    ordinary: ZoneChangeRequest,
) -> ZoneChangeRequest {
    // Flashback's exile replacement and virtual spell retirement take precedence.
    if query.object(object).is_some_and(|value| {
        matches!(&value.role,
        ObjectRole::Spell(spell) if spell.choices.buyback_paid)
    }) && matches!(ordinary.destination, ZoneDestination::Move { .. })
    {
        let graveyard = query.location(ZoneKind::Graveyard, Some(owner));
        // Rule 616.1 lets the controller choose between the hand and the exile
        // of another effect. The engine does not ask and takes the hand.
        if matches!(&ordinary.destination, ZoneDestination::Move { location, .. } if *location == graveyard)
            || super::zone_move::exiled_instead_of_graveyard(query, object)
        {
            return ZoneChangeRequest::move_to(
                object,
                query.address().game,
                query.location(ZoneKind::Hand, Some(owner)),
                crate::state::RegionPlacement::Top,
                ObjectRole::ZoneCard,
            );
        }
    }
    ordinary
}
