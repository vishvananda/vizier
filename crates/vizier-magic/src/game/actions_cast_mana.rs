//! Plan a cast's mana inputs before spending its locked cost.

use vizier_core::PlayerId;

use super::super::in_flight::{InFlightAction, InFlightSubject};
use super::super::mana::ManaSpendPermissions;
use super::super::mana_ability_activation::Refusal;
use super::super::payment::{ManaSourcePaymentPlan, assist};
use super::super::{
    CommandRejection, MagicCommandMeta, MagicEngine, ManaAbilityActivation, PaymentSelection,
};
use crate::state::ManaUnit;

pub(super) struct CastManaPreparation {
    pub before: Vec<ManaUnit>,
    pub kept: Vec<ManaUnit>,
    pub payable: Vec<ManaUnit>,
    pub sources: ManaSourcePaymentPlan,
    pub permissions: ManaSpendPermissions,
    pub assignments: Vec<(usize, usize)>,
    pub ordered_assist: Option<assist::PreparedAssist>,
}

impl MagicEngine {
    #[inline(never)]
    pub(super) fn prepare_cast_mana(
        &self,
        meta: MagicCommandMeta,
        caster: PlayerId,
        subject: InFlightSubject,
        in_flight: Option<&InFlightAction>,
        sources: &[ManaAbilityActivation],
        selection: Option<&PaymentSelection>,
    ) -> Result<CastManaPreparation, Refusal> {
        let before = self.player(caster).expect("player").mana.clone();
        // Only the payer's chosen floating mana and the output of selected
        // abilities belong to the cast. Other mana stays in the pool.
        let floating = self
            .chosen_floating(in_flight, caster)
            .ok_or(Refusal::Rejected(CommandRejection::CannotPay))?;
        let (mut payable, held) = if let Some(selection) = selection {
            let reserved = in_flight
                .and_then(|cursor| {
                    super::super::mana_floating::reserve(
                        &before,
                        &cursor.spent_floating,
                        &selection.floating,
                        &selection.floating_assignments,
                    )
                })
                .ok_or(Refusal::Rejected(CommandRejection::CannotPay))?;
            (reserved.available, reserved.held)
        } else {
            (floating.chosen, Vec::new())
        };
        let special = in_flight.map_or(&[][..], |cursor| cursor.activated_special_mana.as_slice());
        let rewards = in_flight.map(|cursor| &cursor.source_mana_rewards);
        let mut ordered_assist =
            assist::prepare_ordered(self, in_flight, special).map_err(Refusal::Rejected)?;
        let (sources, permissions) = if let Some(assist) = &mut ordered_assist {
            assist
                .stage_caster(
                    caster,
                    subject,
                    sources,
                    rewards.expect("ordered Assist cursor"),
                    &mut payable,
                )
                .map_err(Refusal::Rejected)?
        } else {
            let sources = self
                .source_activation_plan_for_subject(
                    caster,
                    subject,
                    sources,
                    special,
                    rewards,
                    &mut payable,
                )
                .map_err(Refusal::Rejected)?;
            let permissions = self
                .cast_mana_spend_permissions(meta, caster, subject, &sources)
                .map_err(Refusal::Faulted)?;
            (sources, permissions)
        };
        let assignments = held
            .into_iter()
            .map(|(requirement, mana)| {
                let index = payable.len();
                payable.push(mana);
                (requirement, index)
            })
            .collect();
        Ok(CastManaPreparation {
            before,
            kept: floating.kept,
            payable,
            sources,
            permissions,
            assignments,
            ordered_assist,
        })
    }
}
