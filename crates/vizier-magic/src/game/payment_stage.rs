//! Adding one part to the payment in flight without committing it.
//!
//! A payer pays a cost whole: one commit names every source, floating mana
//! and sacrifice, or asks auto-pay to choose. The engine validates such a
//! commit by adding its parts one at a time, as the rules check each
//! activation and each payment (601.2g-h), and the search walks the ways to
//! pay the same way before it commits one. Nothing staged is a decision a
//! player answers, and a refused commit leaves none of it behind.

use std::borrow::Cow;
use vizier_core::ObjectId;

use super::mana_ability_activation::Refusal;
use super::{
    CommandRejection, EngineFault, MagicEngine, ManaAbilityActivation, TriggeredManaSelection,
};
use crate::state::EffectId;

/// One part of a payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentPart {
    /// A mana ability to activate for the payment.
    Source(ManaAbilityActivation),
    SourceWithRewards(ManaAbilityActivation, Vec<TriggeredManaSelection>),
    /// A special mana source, such as mana paid for with life.
    Special(EffectId),
    /// An object sacrificed for an additional cost.
    Sacrifice(ObjectId),
    /// One counter named for a cost that takes counters of any kind.
    Counter(crate::state::CounterPick),
    /// One mana of the payer's pool unit at this index.
    Floating(u32),
}

impl MagicEngine {
    pub(crate) fn stage_payment_source_with_rewards(
        &mut self,
        activation: ManaAbilityActivation,
        accepted: Cow<'_, [TriggeredManaSelection]>,
    ) -> Result<(), Refusal> {
        let _fences = (self.execution_mode == crate::ExecutionMode::Search)
            .then(super::in_flight::UnhashedFences::enter);
        let Some(cursor) = self.in_flight.as_ref() else {
            return Err(Refusal::Rejected(CommandRejection::IllegalPaymentDecision));
        };
        if !self
            .mana_trigger_elections_valid(cursor.decision_player, activation, &accepted)
            .map_err(Refusal::Faulted)?
        {
            return Err(Refusal::Rejected(CommandRejection::ManaSourceUnavailable));
        }
        self.stage_payment(PaymentPart::Source(activation))?;
        let cursor = self
            .in_flight
            .as_mut()
            .ok_or(Refusal::Faulted(EngineFault::InvalidInFlightSource))?;
        cursor
            .source_mana_rewards
            .insert(activation.source, accepted.into_owned());
        cursor.refresh_hash();
        Ok(())
    }

    /// Adds `part` to the payment in flight, refused when the payment cannot
    /// take it.
    pub(crate) fn stage_payment(&mut self, part: PaymentPart) -> Result<(), Refusal> {
        let _fences = (self.execution_mode == crate::ExecutionMode::Search)
            .then(super::in_flight::UnhashedFences::enter);
        if let PaymentPart::SourceWithRewards(activation, accepted) = part {
            return self.stage_payment_source_with_rewards(activation, accepted.into());
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return Err(Refusal::Rejected(CommandRejection::IllegalPaymentDecision));
        };
        let super::in_flight::InFlightStage::Payment(choices) = &in_flight.stage else {
            return Err(Refusal::Rejected(CommandRejection::IllegalPaymentDecision));
        };
        let allowed = match part {
            PaymentPart::Source(activation) => {
                if !self.mana_source_repeats(activation)
                    && in_flight.activated_mana_abilities.iter().any(|selected| {
                        super::payment::delve::source_key(*selected)
                            == super::payment::delve::source_key(activation)
                    })
                    || !self
                        .payable_mana_abilities_for_subject(
                            in_flight.decision_player,
                            in_flight.subject,
                            &in_flight.activated_mana_abilities,
                        )
                        .into_iter()
                        .any(|offer| self.mana_source_selection_matches(offer, activation))
                {
                    return Err(Refusal::Rejected(CommandRejection::UnknownPaymentSource));
                }
                true
            }
            PaymentPart::Special(effect) => {
                if super::controlled_play::is_instructed_cast(self, in_flight.subject)
                    || !super::life_paid_mana::payment_sources(
                        self.rules_query(),
                        in_flight.decision_player,
                        &in_flight.activated_special_mana,
                    )
                    .contains(&effect)
                {
                    return Err(Refusal::Rejected(CommandRejection::UnknownPaymentSource));
                }
                true
            }
            PaymentPart::Sacrifice(object) => self
                .pending_additional_cost_objects(
                    in_flight.decision_player,
                    in_flight.subject,
                    choices,
                )
                .contains(&object),
            PaymentPart::Floating(unit) => self.choosable_floating().contains(&unit),
            PaymentPart::Counter(pick) => self
                .pending_counter_picks(in_flight.decision_player, in_flight.subject, choices)
                .contains(&pick),
            PaymentPart::SourceWithRewards(_, _) => unreachable!("handled before ordinary sources"),
        };
        if !allowed {
            return Err(Refusal::Rejected(CommandRejection::CannotPay));
        }
        let repeats = matches!(
            part,
            PaymentPart::Source(activation) if self.mana_source_repeats(activation)
        );
        let in_flight = self
            .in_flight
            .as_mut()
            .ok_or(Refusal::Faulted(EngineFault::InvalidInFlightSource))?;
        let sacrificed = matches!(part, PaymentPart::Sacrifice(_));
        match part {
            PaymentPart::Source(activation) => in_flight.record_source(activation, repeats),
            PaymentPart::Special(effect) => in_flight.record_special_source(effect),
            PaymentPart::Sacrifice(object) => in_flight.record_sacrifice(object),
            PaymentPart::Counter(pick) => in_flight.record_counter_pick(pick),
            PaymentPart::Floating(unit) => in_flight.record_floating(unit),
            PaymentPart::SourceWithRewards(_, _) => unreachable!("handled before ordinary sources"),
        }
        .map_err(Refusal::Faulted)?;
        if sacrificed {
            self.order_staged_cost_objects()?;
        }
        Ok(())
    }

    /// A cost with several parts keeps its chosen objects in the order of the
    /// slots that they fill, so that the order of the choices does not matter.
    fn order_staged_cost_objects(&mut self) -> Result<(), Refusal> {
        let Some(in_flight) = self.in_flight.as_ref() else {
            return Ok(());
        };
        let super::in_flight::InFlightStage::Payment(choices) = &in_flight.stage else {
            return Ok(());
        };
        let Some(ordered) =
            self.slot_ordered_cost_objects(in_flight.decision_player, in_flight.subject, choices)
        else {
            return Ok(());
        };
        self.in_flight
            .as_mut()
            .ok_or(Refusal::Faulted(EngineFault::InvalidInFlightSource))?
            .order_sacrifices(ordered)
            .map_err(Refusal::Faulted)
    }

    /// Stages `part` for a fixture that builds a payment part by part, as a
    /// search walks one, and returns the prompt as it then stands. No player
    /// can do this: a player pays whole.
    #[doc(hidden)]
    pub fn stage_payment_for_fixture(&mut self, part: PaymentPart) -> super::MagicOutcome {
        match self.stage_payment(part) {
            Ok(()) => self.pending_payment().map_or_else(
                || super::command::faulted(EngineFault::PaymentProjection),
                super::MagicOutcome::SuspendedPayment,
            ),
            Err(refusal) => refusal.outcome(),
        }
    }

    /// Selects an ordered object-cost payment for a fixture from the current offers.
    #[doc(hidden)]
    #[must_use]
    pub fn plan_object_payment_for_fixture(
        &self,
        pending: &super::PendingManaPaymentDecision,
    ) -> Option<Vec<ObjectId>> {
        let mut preview = self.clone();
        let mut chosen = Vec::new();
        while !preview.payment_additional_costs_satisfied(pending.authority)? {
            let next = preview
                .pending_payment()?
                .sacrifices
                .into_iter()
                .find(|object| pending.sacrifices.contains(object) && !chosen.contains(object))?;
            preview.stage_payment(PaymentPart::Sacrifice(next)).ok()?;
            chosen.push(next);
        }
        Some(chosen)
    }
}
