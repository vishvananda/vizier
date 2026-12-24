use vizier_core::{ObjectId, PlayerId};

use crate::state::{MagicEventKind, StackChoices};

use super::payment::ManaSourcePaymentPlan;
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};

impl MagicEngine {
    pub(in crate::game) fn finish_paid_each_player_damage_payment(
        &mut self,
        meta: MagicCommandMeta,
        decision_player: PlayerId,
        object: ObjectId,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        let in_flight = self.in_flight.take();
        if in_flight.as_ref().is_none_or(|value| {
            !value.matches_resume_meta(meta)
                || value.decision_player != decision_player
                || value.subject != super::in_flight::InFlightSubject::ResolutionAbility(object)
        }) {
            self.in_flight = in_flight;
            return super::command::rejected(CommandRejection::IllegalPaymentDecision);
        }
        let subject = super::in_flight::InFlightSubject::ResolutionAbility(object);
        let Some(alternatives) =
            super::payment_requirement::alternatives_for_subject(self, subject, choices)
        else {
            self.in_flight = in_flight;
            return super::command::faulted(EngineFault::AbilityDefinition);
        };
        let Some(player) = self.player(decision_player) else {
            self.in_flight = in_flight;
            return super::command::rejected(CommandRejection::UnknownPlayer);
        };
        let before_mana = player.mana.clone();
        // Only the floating mana the payer chose is spent, with what the
        // chosen sources make; the rest stays in the pool.
        let crate::game::mana_floating::Floating {
            chosen: floating_chosen,
            kept: floating_kept,
        } = self.floating_for(in_flight.as_ref(), decision_player);
        let mut payable_mana = floating_chosen;
        let special_sources = in_flight
            .as_ref()
            .map_or(&[][..], |value| value.activated_special_mana.as_slice());
        let source_plan = match self.source_activation_plan_for_subject(
            decision_player,
            subject,
            sources,
            special_sources,
            in_flight.as_ref().map(|cursor| &cursor.source_mana_rewards),
            &mut payable_mana,
        ) {
            Ok(plan) => plan,
            Err(code) => {
                self.in_flight = in_flight;
                return super::command::rejected(code);
            }
        };
        let Some(payment) = self.spend_payment_alternatives(
            in_flight.as_ref().expect("checked payment cursor"),
            sources,
            &payable_mana,
            &alternatives,
        ) else {
            self.in_flight = in_flight;
            return super::command::rejected(CommandRejection::CannotPay);
        };
        let mana_change = MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: decision_player,
            before: before_mana,
            after: floating_kept.into_iter().chain(payment.remaining).collect(),
        };
        self.in_flight = in_flight.clone();
        let outcome = super::triggers::each_player_damage_payment::finish_step(
            self,
            meta,
            object,
            choices.clone(),
            source_plan,
            Some(mana_change),
            true,
        );
        if !is_accepted_payment_outcome(&outcome) {
            self.in_flight = in_flight;
        }
        outcome
    }

    pub(in crate::game) fn finish_declined_each_player_damage_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        let in_flight = self.in_flight.take();
        let Some(value) = in_flight.as_ref() else {
            return super::command::rejected(CommandRejection::IllegalPaymentDecision);
        };
        if !value.matches_resume_meta(meta)
            || value.subject != super::in_flight::InFlightSubject::ResolutionAbility(object)
        {
            self.in_flight = in_flight;
            return super::command::rejected(CommandRejection::IllegalPaymentDecision);
        }
        let super::in_flight::InFlightStage::Payment(choices) = &value.stage else {
            self.in_flight = in_flight;
            return super::command::rejected(CommandRejection::IllegalPaymentDecision);
        };
        let choices = choices.clone();
        self.in_flight = in_flight.clone();
        let outcome = super::triggers::each_player_damage_payment::finish_step(
            self,
            meta,
            object,
            choices,
            ManaSourcePaymentPlan::default(),
            None,
            false,
        );
        if !is_accepted_payment_outcome(&outcome) {
            self.in_flight = in_flight;
        }
        outcome
    }
}

fn is_accepted_payment_outcome(outcome: &MagicOutcome) -> bool {
    matches!(
        outcome,
        MagicOutcome::Committed(_)
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedModes(_)
    )
}
