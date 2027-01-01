//! Choosing floating mana for the payment in flight, one mana at a time;
//! see [`super::mana_floating`].

use crate::state::{ManaRequirement, ManaUnit};

use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{CommandRejection, MagicEngine};

#[path = "payment_auto_floating.rs"]
mod auto;

impl MagicEngine {
    /// What the chosen floating mana may have to pay: each alternative the
    /// cost offers -- "pay {B} or {3}" is two -- with the costs of the
    /// sources chosen for it.
    fn floating_owes(&self, in_flight: &InFlightAction) -> Option<Vec<Vec<ManaRequirement>>> {
        let InFlightStage::Payment(choices) = &in_flight.stage else {
            return None;
        };
        // A payment of any amount can take each floating mana.
        if let Some(any) = in_flight.evaluation.as_ref().and_then(|evaluation| {
            super::resolution_evaluation::mana_payment::any_amount(self, evaluation)
        }) {
            let total = self
                .player(in_flight.decision_player)?
                .mana
                .iter()
                .fold(0_i64, |total, unit| total.saturating_add(unit.amount.get()));
            let mut cost = super::resolution_evaluation::mana_payment::current(self)
                .map(|request| request.cost.clone())
                .unwrap_or_default();
            if any.repeated {
                // The least number of whole times that can take all of it.
                let number = total
                    .saturating_add(any.fixed - 1)
                    .checked_div(any.fixed)
                    .unwrap_or(1)
                    .max(1)
                    .min(any.repetitions.unwrap_or(i64::MAX));
                return Some(vec![super::resolution_evaluation::mana_payment::times(
                    &cost, number,
                )]);
            }
            let mut amount = total.saturating_sub(any.fixed).max(0);
            // The greatest amount, when the payment has one.
            if any.bounded
                && let Some(ManaRequirement::Generic(maximum)) = cost.pop()
            {
                amount = amount.min(maximum.get());
            }
            cost.push(ManaRequirement::Generic(amount.into()));
            return Some(vec![cost]);
        }
        let mut sources = Vec::new();
        for activation in &in_flight.activated_mana_abilities {
            sources.extend(self.mana_activation_requirements(*activation)?);
        }
        let alternatives =
            super::payment_requirement::alternatives_for_subject(self, in_flight.subject, choices)?;
        Some(
            alternatives
                .into_iter()
                .map(|cost| cost.into_iter().chain(sources.iter().copied()).collect())
                .collect(),
        )
    }

    /// Whether floating mana `chosen` all pays part of one alternative of
    /// what the payment in flight owes.
    fn floating_applies(&self, in_flight: &InFlightAction, chosen: &[ManaUnit]) -> bool {
        let Some(alternatives) = self.floating_owes(in_flight) else {
            return false;
        };
        let player = in_flight.decision_player;
        let spend_kind = self.mana_spend_kind_for_subject(in_flight.subject);
        let permissions = self.mana_spend_permissions_for_subject(player, in_flight.subject);
        let unlimited = self.unlimited_mana_for(player);
        alternatives.iter().any(|owes| {
            super::mana_floating::applies_in_full(
                chosen,
                owes,
                &spend_kind,
                &permissions,
                unlimited,
            )
        })
    }

    /// The units of the payer's pool the payment in flight may take one
    /// more mana from: each has mana left unchosen, and that mana would pay
    /// part of what the payment owes.
    #[must_use]
    pub fn choosable_floating(&self) -> Vec<u32> {
        let Some(in_flight) = self.in_flight.as_ref() else {
            return Vec::new();
        };
        if !matches!(in_flight.stage, InFlightStage::Payment(_))
            || matches!(
                super::payment::assist::current_stage(self),
                Some(crate::AssistManaStage::AssistantMana | crate::AssistManaStage::CasterMana)
            )
        {
            return Vec::new();
        }
        let Some(pool) = self
            .player(in_flight.decision_player)
            .map(|state| &state.mana)
        else {
            return Vec::new();
        };
        (0..pool.len())
            .filter_map(|index| u32::try_from(index).ok())
            .filter(|unit| {
                let mut spent = in_flight.spent_floating.clone();
                spent.push(*unit);
                super::mana_floating::split(pool, &spent)
                    .is_some_and(|floating| self.floating_applies(in_flight, &floating.chosen))
            })
            .collect()
    }

    /// Whether floating mana alone pays the payment in flight in full, for a
    /// spell, ability, special action or combat declaration whose cost asks
    /// no other choice:
    /// where the engine once committed without asking, and where a client's
    /// auto-tapper can still pay without asking the player.
    #[must_use]
    pub fn floating_pays_in_full(&self) -> bool {
        let Some(in_flight) = self.in_flight.as_ref() else {
            return false;
        };
        // A cost paid during resolution always asked.
        matches!(
            in_flight.subject,
            InFlightSubject::Cast(_)
                | InFlightSubject::ActivatedAbility(_)
                | InFlightSubject::SpecialAction(_)
                | InFlightSubject::CombatDeclaration
        ) && !self.subject_requires_cost_choice(in_flight.subject)
            && self.auto_floating(in_flight).is_some_and(|(paid, _)| paid)
    }

    /// Chooses `floating` for the payment in flight at once, as a commit
    /// that names its floating mana with the sources `additional` does: the
    /// chosen mana must all pay part of the cost and the sources' costs.
    /// Returns what was chosen before, to restore if the commit is refused,
    /// or `None` when nothing was named.
    ///
    /// # Errors
    /// Why it is refused: a unit is not in the pool, has too little mana, or
    /// the mana named has nothing to pay.
    pub(super) fn choose_floating_with(
        &mut self,
        floating: &[u32],
        additional: &[super::ManaAbilityActivation],
    ) -> Result<Option<Vec<u32>>, CommandRejection> {
        if floating.is_empty() {
            return Ok(None);
        }
        let in_flight = self
            .in_flight
            .as_ref()
            .ok_or(CommandRejection::IllegalPaymentDecision)?;
        let player = in_flight.decision_player;
        let before = in_flight.spent_floating.clone();
        let spent = before.iter().chain(floating).copied().collect::<Vec<_>>();
        let pool = &self
            .player(player)
            .ok_or(CommandRejection::UnknownPlayer)?
            .mana;
        let chosen = super::mana_floating::split(pool, &spent)
            .ok_or(CommandRejection::CannotPay)?
            .chosen;
        let mut extra = Vec::new();
        for activation in additional {
            extra.extend(
                self.mana_activation_requirements(*activation)
                    .ok_or(CommandRejection::ManaSourceUnavailable)?,
            );
        }
        let spend_kind = self.mana_spend_kind_for_subject(in_flight.subject);
        let permissions = self.mana_spend_permissions_for_subject(player, in_flight.subject);
        let unlimited = self.unlimited_mana_for(player);
        let applies = self.floating_owes(in_flight).is_some_and(|alternatives| {
            alternatives.iter().any(|owes| {
                let owes = owes.iter().chain(&extra).copied().collect::<Vec<_>>();
                super::mana_floating::applies_in_full(
                    &chosen,
                    &owes,
                    &spend_kind,
                    &permissions,
                    unlimited,
                )
            })
        });
        if !applies {
            return Err(CommandRejection::CannotPay);
        }
        let in_flight = self
            .in_flight
            .as_mut()
            .ok_or(CommandRejection::IllegalPaymentDecision)?;
        in_flight.spent_floating = spent;
        in_flight.refresh_hash();
        Ok(Some(before))
    }

    /// Try only alternatives consistent with the payer's selected floating mana.
    /// Mana sources may produce a surplus, and activating them can itself
    /// consume some of the selected mana before the resolution cost is paid.
    pub(super) fn spend_payment_alternatives(
        &self,
        in_flight: &InFlightAction,
        sources: &[super::ManaAbilityActivation],
        available: &[ManaUnit],
        alternatives: &[Vec<ManaRequirement>],
    ) -> Option<super::mana::ManaPayment> {
        let player = in_flight.decision_player;
        let spend_kind = self.mana_spend_kind_for_subject(in_flight.subject);
        let permissions = self.mana_spend_permissions_for_subject(player, in_flight.subject);
        let unlimited = self.unlimited_mana_for(player);
        let spend =
            |cost| super::mana::spend_mana(available, cost, &spend_kind, &permissions, unlimited);
        if let [cost] = alternatives {
            return spend(cost);
        }
        let selected = self.chosen_floating(Some(in_flight), player)?.chosen;
        let mut source_cost = Vec::new();
        for source in sources {
            source_cost.extend(self.mana_activation_requirements(*source)?);
        }
        alternatives.iter().find_map(|cost| {
            let total = cost.iter().chain(&source_cost).copied().collect::<Vec<_>>();
            super::mana_floating::applies_in_full(
                &selected,
                &total,
                &spend_kind,
                &permissions,
                unlimited,
            )
            .then(|| spend(cost))
            .flatten()
        })
    }

    /// Auto-pay's floating mana for the payment in flight: what the payer
    /// chose, then the floating mana that pays the most of the rest, the
    /// least flexible first, for the first alternative of the cost that
    /// floating mana pays in full, or the first alternative when none is.
    /// Recorded on the payment, which then commits.
    pub(super) fn choose_floating_for_auto_pay(&mut self) -> Option<()> {
        self.choose_floating_for_auto_pay_with_sources(&[])
    }

    pub(super) fn choose_floating_for_auto_pay_cost(
        &mut self,
        sources: &[super::ManaAbilityActivation],
        requirements: &[ManaRequirement],
    ) -> Option<()> {
        let selected = auto::for_cost(self, self.in_flight.as_ref()?, sources, requirements)?;
        let in_flight = self.in_flight.as_mut()?;
        in_flight.spent_floating = selected;
        in_flight.refresh_hash();
        Some(())
    }

    pub(super) fn choose_floating_for_auto_pay_with_sources(
        &mut self,
        sources: &[super::ManaAbilityActivation],
    ) -> Option<()> {
        let in_flight = self.in_flight.as_ref()?;
        let choice = if sources.is_empty() {
            self.auto_floating(in_flight)?.1
        } else {
            auto::for_plan(self, in_flight, sources)?
        };
        let in_flight = self.in_flight.as_mut()?;
        if in_flight.spent_floating != choice {
            in_flight.spent_floating = choice;
            in_flight.refresh_hash();
        }
        Some(())
    }

    /// Auto-pay's choice of floating mana for `in_flight`, with whether it
    /// pays the cost in full: the first alternative it pays in full, or the
    /// first alternative.
    fn auto_floating(&self, in_flight: &InFlightAction) -> Option<(bool, Vec<u32>)> {
        self.auto_floating_for(in_flight, &self.floating_owes(in_flight)?)
    }

    /// Reuse a quote only when no activation added a cost to the alternatives.
    pub(super) fn choose_quoted_floating(
        &mut self,
        alternatives: &[Vec<ManaRequirement>],
    ) -> Option<()> {
        let cursor = self.in_flight.as_ref()?;
        debug_assert!(cursor.activated_mana_abilities.is_empty());
        let (_, choice) = self.auto_floating_for(cursor, alternatives)?;
        let cursor = self.in_flight.as_mut()?;
        if cursor.spent_floating != choice {
            cursor.spent_floating = choice;
            cursor.refresh_hash();
        }
        Some(())
    }

    fn auto_floating_for(
        &self,
        in_flight: &InFlightAction,
        alternatives: &[Vec<ManaRequirement>],
    ) -> Option<(bool, Vec<u32>)> {
        let player = in_flight.decision_player;
        let pool = &self.player(player)?.mana;
        let spend_kind = self.mana_spend_kind_for_subject(in_flight.subject);
        let permissions = self.mana_spend_permissions_for_subject(player, in_flight.subject);
        let unlimited = self.unlimited_mana_for(player);
        let mut choices = alternatives.iter().filter_map(|owes| {
            let choice = super::mana_floating::auto_choice(
                pool,
                &in_flight.spent_floating,
                owes,
                &spend_kind,
                &permissions,
                unlimited,
            )?;
            let chosen = super::mana_floating::split(pool, &choice)?.chosen;
            let paid = super::mana::remaining_requirements(
                &chosen,
                owes,
                &spend_kind,
                &permissions,
                unlimited,
            )
            .is_empty();
            Some((paid, choice))
        });
        let first = choices.next()?;
        if first.0 {
            return Some(first);
        }
        Some(choices.find(|(paid, _)| *paid).unwrap_or(first))
    }
}
