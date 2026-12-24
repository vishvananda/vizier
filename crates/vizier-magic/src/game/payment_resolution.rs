use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{MagicEventKind, StackChoices};

impl MagicEngine {
    pub(super) fn finish_paid_resolution_payment(
        &mut self,
        meta: MagicCommandMeta,
        decision_player: PlayerId,
        object: ObjectId,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        if super::triggers::each_player_damage_payment::is_active(self, object) {
            return self.finish_paid_each_player_damage_payment(
                meta,
                decision_player,
                object,
                choices,
                sources,
            );
        }
        let in_flight = self.in_flight.take();
        if in_flight.as_ref().is_none_or(|value| {
            !value.matches_resume_meta(meta)
                || value.decision_player != decision_player
                || value.subject != super::in_flight::InFlightSubject::ResolutionAbility(object)
        }) {
            self.in_flight = in_flight;
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        let subject = super::in_flight::InFlightSubject::ResolutionAbility(object);
        let Some(requirements) = self.requirements_for_subject(subject, choices) else {
            self.in_flight = in_flight;
            return faulted(EngineFault::AbilityDefinition);
        };
        let Some(player) = self.player(decision_player) else {
            self.in_flight = in_flight;
            return rejected(CommandRejection::UnknownPlayer);
        };
        let before_mana = player.mana.clone();
        let unlimited = self.unlimited_mana_for(decision_player);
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
                return rejected(code);
            }
        };
        let mut source_plan = source_plan;
        if let Err(error) = super::life_paid_mana::append_cumulative_payment(
            self,
            object,
            choices,
            decision_player,
            &mut source_plan.mutations,
        ) {
            self.in_flight = in_flight;
            return match error {
                super::life_paid_mana::CumulativeLifePaymentError::Definition => {
                    faulted(EngineFault::AbilityDefinition)
                }
                super::life_paid_mana::CumulativeLifePaymentError::CannotPay => {
                    rejected(CommandRejection::CannotPay)
                }
            };
        }
        let permissions = self.mana_spend_permissions_for_subject(decision_player, subject);
        let Some(payment) = super::mana::spend_mana(
            &payable_mana,
            &requirements,
            &self.mana_spend_kind_for_subject(subject),
            &permissions,
            unlimited,
        ) else {
            self.in_flight = in_flight;
            return rejected(CommandRejection::CannotPay);
        };
        if super::additional_cost::composite::resolution_parts(self, subject).is_some() {
            let Some(parts) = self.additional_cost_plan(
                decision_player,
                subject,
                choices,
                source_plan.preceding_zone_changes_and_captures(),
                &source_plan.mutations,
            ) else {
                self.in_flight = in_flight;
                return rejected(CommandRejection::CannotPay);
            };
            source_plan.mutations.extend(parts.mutations);
            source_plan
                .zone_change_batches
                .extend(parts.zone_change_batches);
            source_plan.random_discards.extend(parts.random_discards);
        }
        let mana_change = MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: decision_player,
            before: before_mana,
            after: floating_kept.into_iter().chain(payment.remaining).collect(),
        };
        self.in_flight = in_flight.clone();
        super::mana_damage::retain_cursor(self, &source_plan.mana_activations, in_flight.as_ref());
        let outcome = self.resolve_stack_ability_payment_outcome(
            meta,
            object,
            vizier_content_magic::ResolutionPaymentOutcome::Paid,
            choices.clone(),
            source_plan,
            Some(mana_change),
        );
        if !outcome.accepted_payment_boundary() {
            self.in_flight = in_flight;
        }
        outcome
    }
}
