//! CR 702.132: one other player may pay the locked spell's generic cost.
use super::super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::super::{
    CommandRejection, EngineFault, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
};
use crate::state::{MagicEventKind, ManaRequirement, StackChoices};
use vizier_core::{CanonicalHasher, CheckedI64, PlayerId};
use vizier_engine::payment_contribution::{ContributionRules, contribution_cost, remaining_cost};

#[path = "payment_assist_order.rs"]
mod order;
pub(in crate::game) use order::{
    PreparedAssist, caster_after_assistant, prepare as prepare_ordered,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistProgress {
    pub caster: PlayerId,
    pub assistant: PlayerId,
    /// None while the assistant chooses; Some retains their exact payment.
    pub contribution: Option<AssistContribution>,
    pub mana_windows: Option<AssistManaWindows>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistManaWindows {
    pub assistant: Option<Vec<super::super::ManaAbilityActivation>>,
    pub caster: Option<Vec<super::super::ManaAbilityActivation>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistManaStage {
    AssistantMana,
    CasterMana,
    Contribution,
}

impl AssistManaWindows {
    pub(crate) const fn stage(&self) -> AssistManaStage {
        if self.assistant.is_none() {
            AssistManaStage::AssistantMana
        } else if self.caster.is_none() {
            AssistManaStage::CasterMana
        } else {
            AssistManaStage::Contribution
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistContribution {
    pub amount: i64,
    pub payment: PaymentSelection,
}
struct Rules;
impl ContributionRules<ManaRequirement> for Rules {
    fn eligible(&self, requirement: &ManaRequirement) -> bool {
        matches!(requirement, ManaRequirement::Generic(_))
    }
}

pub(in crate::game) fn residual(
    requirements: &[ManaRequirement],
    progress: Option<&AssistProgress>,
) -> Option<Vec<ManaRequirement>> {
    let amount = progress
        .and_then(|p| p.contribution.as_ref())
        .map_or(0, |c| c.amount);
    remaining_cost(requirements, CheckedI64::new(amount), &Rules)
}

pub(in crate::game) fn awaiting(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|c| c.assist.as_ref())
        .is_some_and(|p| {
            p.contribution.is_none()
                && p.mana_windows.as_ref().map(AssistManaWindows::stage)
                    != Some(AssistManaStage::CasterMana)
        })
}

pub(in crate::game) fn current_stage(engine: &MagicEngine) -> Option<AssistManaStage> {
    Some(
        engine
            .in_flight
            .as_ref()?
            .assist
            .as_ref()?
            .mana_windows
            .as_ref()?
            .stage(),
    )
}

fn maximum(engine: &MagicEngine, subject: InFlightSubject, choices: &StackChoices) -> Option<i64> {
    engine
        .spell_payment_options_with_static_modifiers(subject, choices)?
        .into_iter()
        .filter_map(|(cost, _, _)| {
            cost.into_iter().try_fold(0_i64, |sum, q| {
                if let ManaRequirement::Generic(n) = q {
                    sum.checked_add(n.get())
                } else {
                    Some(sum)
                }
            })
        })
        .max()
}

pub(in crate::game) fn available(engine: &MagicEngine) -> Vec<PlayerId> {
    let Some(cursor) = &engine.in_flight else {
        return Vec::new();
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return Vec::new();
    };
    if cursor.assist.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || !matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        )
        || !engine
            .card_definition(cursor.subject.object())
            .is_some_and(|d| engine.pack.has_keyword(d, "Assist"))
        || maximum(engine, cursor.subject, choices).is_none_or(|n| n == 0)
    {
        return Vec::new();
    }
    engine
        .state
        .instances
        .get(engine.state.active_game_id())
        .map_or_else(Vec::new, |game| {
            game.players
                .keys()
                .copied()
                .filter(|p| {
                    *p != cursor.decision_player && engine.rules_query().player_is_playing(*p)
                })
                .collect()
        })
}

pub(in crate::game) fn pending_cost(engine: &MagicEngine) -> Option<Vec<ManaRequirement>> {
    if !awaiting(engine) {
        return None;
    }
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    Some(vec![ManaRequirement::Generic(
        maximum(engine, cursor.subject, choices)?.into(),
    )])
}

pub(in crate::game) fn adjust(
    engine: &MagicEngine,
    subject: InFlightSubject,
    cost: &[ManaRequirement],
) -> Option<Vec<ManaRequirement>> {
    let progress = engine
        .in_flight
        .as_ref()
        .filter(|c| c.subject == subject)
        .and_then(|c| c.assist.as_ref());
    residual(cost, progress)
}

fn suspended(engine: &MagicEngine) -> MagicOutcome {
    engine.pending_payment().map_or(
        MagicOutcome::Faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

pub(in crate::game) fn choose(engine: &mut MagicEngine, player: PlayerId) -> MagicOutcome {
    if !available(engine).contains(&player) {
        return MagicOutcome::Rejected(CommandRejection::IllegalPaymentDecision);
    }
    let cursor = engine.in_flight.as_mut().expect("assist offer has cursor");
    cursor.assist = Some(AssistProgress {
        caster: cursor.decision_player,
        assistant: player,
        contribution: None,
        mana_windows: Some(AssistManaWindows::default()),
    });
    cursor.decision_player = player;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        unreachable!("assist offer is payment");
    };
    if let Err(e) = cursor.begin_payment(choices.clone()) {
        return MagicOutcome::Faulted(e);
    }
    suspended(engine)
}

pub(in crate::game) fn answer(
    engine: &mut MagicEngine,
    choice: &ManaPaymentChoice,
) -> Option<MagicOutcome> {
    if let Some(stage @ (AssistManaStage::AssistantMana | AssistManaStage::CasterMana)) =
        current_stage(engine)
    {
        if let ManaPaymentChoice::Pay(selection) = choice {
            return Some(finish_mana_window(engine, stage, selection));
        }
        if stage == AssistManaStage::CasterMana && !matches!(choice, ManaPaymentChoice::Cancel) {
            return Some(MagicOutcome::Rejected(
                CommandRejection::IllegalPaymentDecision,
            ));
        }
    }
    if !awaiting(engine) {
        return None;
    }
    let mut contribution = match choice {
        ManaPaymentChoice::Contribute { amount, payment } => AssistContribution {
            amount: *amount,
            payment: payment.clone(),
        },
        ManaPaymentChoice::Cancel if current_stage(engine).is_none() => AssistContribution {
            amount: 0,
            payment: PaymentSelection::default(),
        },
        ManaPaymentChoice::Cancel
        | ManaPaymentChoice::Assist { .. }
        | ManaPaymentChoice::Pay(_)
        | ManaPaymentChoice::AutoPay { .. }
        | ManaPaymentChoice::Teamwork
        | ManaPaymentChoice::Replicate { .. }
        | ManaPaymentChoice::Kick
        | ManaPaymentChoice::KickSecond
        | ManaPaymentChoice::Bargain
        | ManaPaymentChoice::Buyback
        | ManaPaymentChoice::Splice { .. }
        | ManaPaymentChoice::PayLife => {
            return Some(MagicOutcome::Rejected(
                CommandRejection::IllegalPaymentDecision,
            ));
        }
    };
    let cursor = engine.in_flight.as_ref().expect("assist cursor");
    if let Some(windows) = cursor
        .assist
        .as_ref()
        .and_then(|assist| assist.mana_windows.as_ref())
        && let Some(sources) = &windows.assistant
    {
        if !contribution.payment.sources.is_empty()
            || !contribution.payment.special_sources.is_empty()
        {
            return Some(MagicOutcome::Rejected(
                CommandRejection::IllegalPaymentDecision,
            ));
        }
        contribution.payment.sources.clone_from(sources);
    }
    if plan(engine, cursor, &contribution, None).is_none() {
        return Some(MagicOutcome::Rejected(CommandRejection::CannotPay));
    }
    let cursor = engine.in_flight.as_mut().expect("assist cursor");
    let progress = cursor.assist.as_mut().expect("assist progress");
    progress.contribution = Some(contribution);
    if let Some(windows) = progress.mana_windows.take() {
        cursor.activated_mana_abilities = windows.caster.unwrap_or_default();
    }
    cursor.decision_player = progress.caster;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        unreachable!("assist payment");
    };
    if let Err(e) = cursor.begin_payment(choices.clone()) {
        return Some(MagicOutcome::Faulted(e));
    }
    Some(suspended(engine))
}

fn finish_mana_window(
    engine: &mut MagicEngine,
    stage: AssistManaStage,
    selection: &PaymentSelection,
) -> MagicOutcome {
    let cursor = engine.in_flight.as_ref().expect("assist mana window");
    if selection.phyrexian_life != 0
        || !selection.floating.is_empty()
        || !selection.special_sources.is_empty()
        || !selection.sacrifices.is_empty()
        || selection.sources.len() > 32
        || !valid_window_sources(engine, cursor, cursor.decision_player, &selection.sources)
    {
        return MagicOutcome::Rejected(CommandRejection::IllegalPaymentDecision);
    }
    let mut cursor = cursor.clone();
    let progress = cursor.assist.as_mut().expect("assist mana window");
    let windows = progress.mana_windows.as_mut().expect("assist mana window");
    let player = match stage {
        AssistManaStage::AssistantMana => {
            windows.assistant = Some(selection.sources.clone());
            progress.caster
        }
        AssistManaStage::CasterMana => {
            windows.caster = Some(selection.sources.clone());
            progress.assistant
        }
        AssistManaStage::Contribution => {
            return MagicOutcome::Rejected(CommandRejection::IllegalPaymentDecision);
        }
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        unreachable!("assist mana window is a payment");
    };
    if let Err(error) = cursor.begin_payment_for_player(player, choices.clone()) {
        return MagicOutcome::Faulted(error);
    }
    engine.in_flight = Some(cursor);
    suspended(engine)
}

fn valid_window_sources(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    player: PlayerId,
    sources: &[super::super::ManaAbilityActivation],
) -> bool {
    if sources.len() > 32 {
        return false;
    }
    if engine.pack.has_counted_mana_conditions() {
        let Some(progress) = &cursor.assist else {
            return false;
        };
        let mut staged = order::draft(engine);
        return (player != progress.caster || order::prior_window(&mut staged, progress).is_ok())
            && order::stage_window(&mut staged, player, sources).is_ok();
    }
    let Some(player_state) = engine.player(player) else {
        return false;
    };
    let available = engine.structurally_available_mana_abilities(player);
    sources.iter().all(|source| available.contains(source))
        && engine
            .source_activation_plan_for_subject(
                player,
                cursor.subject,
                sources,
                &[],
                None,
                &mut player_state.mana.clone(),
            )
            .is_ok()
}

fn valid_windows(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    progress: &AssistProgress,
    windows: &AssistManaWindows,
) -> bool {
    if !engine.pack.has_counted_mana_conditions() {
        return windows.assistant.as_ref().is_none_or(|sources| {
            valid_window_sources(engine, cursor, progress.assistant, sources)
        }) && windows
            .caster
            .as_ref()
            .is_none_or(|sources| valid_window_sources(engine, cursor, progress.caster, sources));
    }
    let mut staged = order::draft(engine);
    windows.assistant.as_deref().is_none_or(|sources| {
        sources.len() <= 32 && order::stage_window(&mut staged, progress.assistant, sources).is_ok()
    }) && windows.caster.as_deref().is_none_or(|sources| {
        sources.len() <= 32 && order::stage_window(&mut staged, progress.caster, sources).is_ok()
    })
}

pub(super) fn projected_caster_sources(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<Option<Vec<super::super::ManaAbilityActivation>>, CommandRejection> {
    let Some(progress) = cursor.assist.as_ref() else {
        return Ok(None);
    };
    if !engine.pack.has_counted_mana_conditions() || cursor.decision_player != progress.caster {
        return Ok(None);
    }
    let mut staged = order::draft(engine);
    order::prior_window(&mut staged, progress)?;
    let ordinary = staged.structurally_available_mana_abilities(progress.caster);
    let mut offers = staged.payable_mana_abilities_for_subject(
        progress.caster,
        cursor.subject,
        &cursor.activated_mana_abilities,
    );
    offers.retain(|source| ordinary.contains(source));
    Ok(Some(offers))
}

fn plan(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    contribution: &AssistContribution,
    locked: Option<&[ManaRequirement]>,
) -> Option<(
    super::ManaSourcePaymentPlan,
    super::super::mana::ManaPayment,
)> {
    let progress = cursor.assist.as_ref()?;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    let selection = &contribution.payment;
    if contribution.amount > maximum(engine, cursor.subject, choices)?
        || selection.phyrexian_life != 0
        || !selection.sacrifices.is_empty()
        || selection.sources.len() > 32
        || selection.special_sources.len() > 32
        || !selection.triggered_mana.keys().all(|source| {
            selection
                .sources
                .iter()
                .any(|activation| activation.source == *source)
        })
    {
        return None;
    }
    let before = &engine.player(progress.assistant)?.mana;
    let floating = super::super::mana_floating::split(before, &selection.floating)?;
    let mut mana = floating.chosen;
    let mut staged = None;
    let mut plan =
        if engine.pack.has_counted_mana_conditions() && selection.special_sources.is_empty() {
            let after = staged.insert(order::draft(engine));
            let plan = super::sources::stage_assist_window(
                after,
                progress.assistant,
                &selection.sources,
                &selection.triggered_mana,
                &mut mana,
            )
            .ok()?;
            if let Some(sources) = progress
                .mana_windows
                .as_ref()
                .and_then(|windows| windows.caster.as_deref())
            {
                order::stage_window(after, progress.caster, sources).ok()?;
            }
            plan
        } else {
            let available = engine.structurally_available_mana_abilities(progress.assistant);
            if selection.sources.iter().any(|s| !available.contains(s)) {
                return None;
            }
            engine
                .source_activation_plan_for_subject(
                    progress.assistant,
                    cursor.subject,
                    &selection.sources,
                    &selection.special_sources,
                    Some(&selection.triggered_mana),
                    &mut mana,
                )
                .ok()?
        };
    let requirements = if let Some(locked) = locked {
        contribution_cost(locked, contribution.amount.into(), &Rules)?
    } else {
        engine
            .spell_payment_options_with_static_modifiers(cursor.subject, choices)?
            .into_iter()
            .find_map(|(cost, _, _)| contribution_cost(&cost, contribution.amount.into(), &Rules))?
    };
    let spend_state = staged.as_ref().unwrap_or(engine);
    let payment = super::super::mana::spend_mana(
        &mana,
        &requirements,
        &spend_state.mana_spend_kind_for_subject(cursor.subject),
        &spend_state.mana_spend_permissions_for_subject(progress.assistant, cursor.subject),
        spend_state.unlimited_mana_for(progress.assistant),
    )?;
    plan.mutations.push(MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: progress.assistant,
        before: before.clone(),
        after: floating
            .kept
            .into_iter()
            .chain(payment.remaining.iter().cloned())
            .collect(),
    });
    Some((plan, payment))
}

pub(in crate::game) fn prepend(
    engine: &MagicEngine,
    cursor: Option<&InFlightAction>,
    sources: &mut super::ManaSourcePaymentPlan,
    settled: &mut super::super::mana::ManaPayment,
    requirements: &[ManaRequirement],
) -> Option<()> {
    let Some(cursor) = cursor else {
        return Some(());
    };
    let Some(progress) = &cursor.assist else {
        return Some(());
    };
    let contribution = progress.contribution.as_ref()?;
    let (mut assistant, payment) = plan(engine, cursor, contribution, Some(requirements))?;
    let preceding = assistant.zone_change_batches.iter().map(Vec::len).sum();
    super::source_offsets::prepend_snapshots(settled, engine.state.last_known.len(), preceding)?;
    assistant.mutations.append(&mut sources.mutations);
    assistant
        .zone_change_batches
        .append(&mut sources.zone_change_batches);
    assistant
        .mana_activations
        .append(&mut sources.mana_activations);
    assistant.delve.append(&mut sources.delve);
    *sources = assistant;
    let mut paid = payment.record.payments;
    paid.append(&mut settled.record.payments);
    settled.record.payments = paid;
    Some(())
}

pub(in crate::game) fn hash(hash: &mut CanonicalHasher, progress: &AssistProgress) {
    hash.bytes(b"assist-payment");
    hash.u32(progress.caster.0);
    hash.u32(progress.assistant.0);
    if let Some(windows) = &progress.mana_windows {
        hash.bytes(b"assist-mana-windows");
        for sources in [&windows.assistant, &windows.caster] {
            hash.bool(sources.is_some());
            if let Some(sources) = sources {
                hash.u64(sources.len() as u64);
                for source in sources {
                    hash.u32(source.source.slot);
                    hash.u32(source.source.generation);
                    hash.u32(source.ability_ordinal);
                    super::super::in_flight::hash_optional_mana_pick(hash, source.mana_kind);
                    source.hash_cost_choices(hash);
                }
            }
        }
    }
    hash.bool(progress.contribution.is_some());
    if let Some(c) = &progress.contribution {
        hash.i64(c.amount);
        hash.u32(c.payment.phyrexian_life);
        hash.u64(c.payment.sources.len() as u64);
        for source in &c.payment.sources {
            hash.u32(source.source.slot);
            hash.u32(source.source.generation);
            hash.u32(source.ability_ordinal);
            super::super::in_flight::hash_optional_mana_pick(hash, source.mana_kind);
            source.hash_cost_choices(hash);
        }
        if !c.payment.triggered_mana.is_empty() {
            hash.bytes(b"source-mana-rewards");
            hash.u64(c.payment.triggered_mana.len() as u64);
            for (source, accepted) in &c.payment.triggered_mana {
                hash.u32(source.slot);
                hash.u32(source.generation);
                hash.u64(accepted.len() as u64);
                for selection in accepted {
                    hash.u32(selection.source.slot);
                    hash.u32(selection.source.generation);
                    hash.u32(selection.ability.index());
                    hash.u32(selection.amount.get());
                }
            }
        }
        hash.u64(c.payment.special_sources.len() as u64);
        for source in &c.payment.special_sources {
            hash.u32(source.slot);
            hash.u32(source.generation);
        }
        hash.u64(c.payment.floating.len() as u64);
        for unit in &c.payment.floating {
            hash.u32(*unit);
        }
        hash.u64(c.payment.sacrifices.len() as u64);
        for object in &c.payment.sacrifices {
            hash.u32(object.slot);
            hash.u32(object.generation);
        }
    }
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let Some(p) = &cursor.assist else {
        return Ok(());
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !matches!(
        cursor.subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) || p.caster
        != super::super::cast_method::controller(
            engine,
            cursor.subject.object(),
            cursor.meta.player,
        )
        || p.caster == p.assistant
        || engine.player(p.assistant).is_none()
        || !engine
            .card_definition(cursor.subject.object())
            .is_some_and(|d| engine.pack.has_keyword(d, "Assist"))
        || maximum(engine, cursor.subject, choices).is_none_or(|n| n == 0)
        || cursor.decision_player
            != if p.contribution.is_some()
                || p.mana_windows.as_ref().map(AssistManaWindows::stage)
                    == Some(AssistManaStage::CasterMana)
            {
                p.caster
            } else {
                p.assistant
            }
        || p.mana_windows.as_ref().is_some_and(|windows| {
            p.contribution.is_some()
                || (windows.assistant.is_none() && windows.caster.is_some())
                || !valid_windows(engine, cursor, p, windows)
        })
        || p.contribution
            .as_ref()
            .is_some_and(|c| plan(engine, cursor, c, None).is_none())
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

#[cfg(test)]
#[path = "payment_assist_tests.rs"]
pub(in crate::game) mod tests;

#[path = "payment_assist_affordability.rs"]
mod affordability;
pub(in crate::game) use affordability::{additional_capacity, could_pay, intrinsic};

/// Settle all contributors into the one casting transaction, then remove the
/// ordinary non-mana assistance units using their canonical owner.
pub(in crate::game) fn finalize(
    engine: &MagicEngine,
    cursor: Option<&InFlightAction>,
    sources: &mut super::ManaSourcePaymentPlan,
    payment: &mut super::super::mana::ManaPayment,
    requirements: &[ManaRequirement],
    (meta, subject): (crate::MagicCommandMeta, InFlightSubject),
    ordered: Option<PreparedAssist>,
) -> bool {
    let player = crate::game::cast_method::controller(engine, subject.object(), meta.player);
    let contribution = match ordered {
        Some(ordered) => ordered.settle(subject, sources, payment, requirements),
        None => prepend(engine, cursor, sources, payment, requirements),
    };
    contribution.is_some()
        && super::delve::settle(
            engine,
            meta,
            player,
            subject,
            sources,
            Some(&mut payment.record),
        )
        .is_ok()
        && super::spell_assistance::finalize(payment, engine.state.next_event)
}

/// Canonical contributions for the bot's bounded payment domain. Every candidate
/// is planned and validated by the same owners as an explicit player payment.
pub(in crate::game) fn contributions(engine: &MagicEngine) -> Vec<AssistContribution> {
    if !awaiting(engine) {
        return Vec::new();
    }
    let cursor = engine.in_flight.as_ref().expect("assist cursor");
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return Vec::new();
    };
    let maximum = maximum(engine, cursor.subject, choices)
        .unwrap_or(0)
        .min(128);
    let mut result = Vec::new();
    for amount in 0..=maximum {
        let cost = vec![ManaRequirement::Generic(amount.into())];
        let Some(sources) = engine.auto_pay_plan_for_subject_with_selected(
            cursor.decision_player,
            cursor.subject,
            &cost,
            &[],
        ) else {
            continue;
        };
        let mut prepared = engine.clone();
        if prepared
            .choose_floating_for_auto_pay_cost(&sources, &cost)
            .is_none()
        {
            continue;
        }
        let contribution = AssistContribution {
            amount,
            payment: PaymentSelection {
                sources,
                floating: prepared
                    .in_flight
                    .as_ref()
                    .expect("payment")
                    .spent_floating
                    .clone(),
                ..Default::default()
            },
        };
        if plan(engine, cursor, &contribution, None).is_some() {
            result.push(contribution);
        }
    }
    result
}
