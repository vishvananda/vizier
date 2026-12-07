//! Ordered source preparation for Assist's two mana windows.

use vizier_core::PlayerId;
use vizier_engine::payment_contribution::contribution_cost;

use super::{AssistContribution, AssistProgress, InFlightAction, InFlightSubject, Rules};
use crate::game::mana::{ManaPayment, ManaSpendPermissions, spend_mana};
use crate::game::payment::{ManaSourcePaymentPlan, sources::stage_assist_window};
use crate::game::{CommandRejection, MagicEngine, ManaAbilityActivation, PaymentTriggeredMana};
use crate::state::{MagicEventKind, ManaRequirement, ManaUnit};

pub(in crate::game) struct PreparedAssist {
    staged: MagicEngine,
    assistant: PlayerId,
    amount: i64,
    sources: ManaSourcePaymentPlan,
    before: Vec<ManaUnit>,
    payable: Vec<ManaUnit>,
    kept: Vec<ManaUnit>,
}

pub(in crate::game) fn prepare(
    engine: &MagicEngine,
    cursor: Option<&InFlightAction>,
    caster_special_mana: &[crate::state::EffectId],
) -> Result<Option<PreparedAssist>, CommandRejection> {
    let Some(AssistProgress {
        assistant,
        contribution: Some(contribution),
        ..
    }) = cursor.and_then(|cursor| cursor.assist.as_ref())
    else {
        return Ok(None);
    };
    if !engine.card_pack().has_counted_mana_conditions()
        || !caster_special_mana.is_empty()
        || !contribution.payment.special_sources.is_empty()
    {
        return Ok(None);
    }
    let before = engine
        .player(*assistant)
        .ok_or(CommandRejection::UnknownPlayer)?
        .mana
        .clone();
    let floating = crate::game::mana_floating::split(&before, &contribution.payment.floating)
        .ok_or(CommandRejection::CannotPay)?;
    let mut payable = floating.chosen;
    let mut staged = draft(engine);
    let sources = stage_assist_window(
        &mut staged,
        *assistant,
        &contribution.payment.sources,
        &contribution.payment.triggered_mana,
        &mut payable,
    )?;
    Ok(Some(PreparedAssist {
        staged,
        assistant: *assistant,
        amount: contribution.amount,
        sources,
        before,
        payable,
        kept: floating.kept,
    }))
}

impl PreparedAssist {
    pub(in crate::game) fn stage_caster(
        &mut self,
        caster: PlayerId,
        subject: InFlightSubject,
        sources: &[ManaAbilityActivation],
        rewards: &PaymentTriggeredMana,
        pool: &mut Vec<ManaUnit>,
    ) -> Result<(ManaSourcePaymentPlan, ManaSpendPermissions), CommandRejection> {
        let plan = stage_assist_window(&mut self.staged, caster, sources, rewards, pool)?;
        Ok((
            plan,
            self.staged
                .mana_spend_permissions_for_subject(caster, subject),
        ))
    }

    pub(super) fn settle(
        self,
        subject: InFlightSubject,
        caster_sources: &mut ManaSourcePaymentPlan,
        caster_payment: &mut ManaPayment,
        requirements: &[ManaRequirement],
    ) -> Option<()> {
        let contribution = contribution_cost(requirements, self.amount.into(), &Rules)?;
        let assistant_payment = spend_mana(
            &self.payable,
            &contribution,
            &self.staged.mana_spend_kind_for_subject(subject),
            &self
                .staged
                .mana_spend_permissions_for_subject(self.assistant, subject),
            self.staged.unlimited_mana_for(self.assistant),
        )?;
        let mut sources = self.sources;
        sources.append_ordered_sources(std::mem::take(caster_sources));
        sources.mutations.push(MagicEventKind::ManaChanged {
            game: self.staged.state.active_game_id(),
            player: self.assistant,
            before: self.before,
            after: self
                .kept
                .into_iter()
                .chain(assistant_payment.remaining)
                .collect(),
        });
        *caster_sources = sources;
        let mut payments = assistant_payment.record.payments;
        payments.append(&mut caster_payment.record.payments);
        caster_payment.record.payments = payments;
        Some(())
    }
}

pub(super) fn draft(engine: &MagicEngine) -> MagicEngine {
    // Borrow the same rules and clone only current state. Journal replay is
    // neither needed nor allowed to affect a staged mana quote.
    let mut staged = crate::game::recipient_committed_replay::capture_engine(engine);
    staged
        .cost_query_regions
        .clone_from(&engine.cost_query_regions);
    staged.assumed_unbounded_mana = engine.assumed_unbounded_mana.clone();
    staged
}

pub(super) fn stage_window(
    engine: &mut MagicEngine,
    player: PlayerId,
    sources: &[ManaAbilityActivation],
) -> Result<(), CommandRejection> {
    let mut mana = engine
        .player(player)
        .ok_or(CommandRejection::UnknownPlayer)?
        .mana
        .clone();
    stage_assist_window(
        engine,
        player,
        sources,
        &PaymentTriggeredMana::new(),
        &mut mana,
    )?;
    Ok(())
}

pub(super) fn prior_window(
    staged: &mut MagicEngine,
    progress: &AssistProgress,
) -> Result<(), CommandRejection> {
    if let Some(AssistContribution { payment, .. }) = &progress.contribution {
        let mut mana = staged
            .player(progress.assistant)
            .ok_or(CommandRejection::UnknownPlayer)?
            .mana
            .clone();
        stage_assist_window(
            staged,
            progress.assistant,
            &payment.sources,
            &payment.triggered_mana,
            &mut mana,
        )?;
    } else if let Some(assistant) = progress
        .mana_windows
        .as_ref()
        .and_then(|windows| windows.assistant.as_deref())
    {
        stage_window(staged, progress.assistant, assistant)?;
    }
    Ok(())
}

/// Validate the caster's retained selections after the assistant's uncommitted
/// source costs. The original cursor still owns the command fence and choices.
pub(in crate::game) fn caster_after_assistant(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<Option<MagicEngine>, CommandRejection> {
    let Some(progress) = &cursor.assist else {
        return Ok(None);
    };
    let Some(contribution) = &progress.contribution else {
        return Ok(None);
    };
    if !engine.pack.has_counted_mana_conditions()
        || cursor.decision_player != progress.caster
        || contribution.payment.sources.is_empty()
        || !contribution.payment.special_sources.is_empty()
        || !cursor.activated_special_mana.is_empty()
    {
        return Ok(None);
    }
    let mut staged = draft(engine);
    prior_window(&mut staged, progress)?;
    staged.in_flight = Some(cursor.clone());
    Ok(Some(staged))
}
