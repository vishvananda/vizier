//! Reverse an unpayable announcement without leaving the casting instruction.

use std::collections::BTreeSet;

use vizier_content_magic::ManaSymbol;
use vizier_core::{CheckedI64, PlayerId, StateRevision};

use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{
    CommandRejection, EngineFault, MagicEngine, MagicOutcome, PendingTargetGroup, PendingVariable,
    command,
};
use crate::state::StackChoices;

use super::super::{bargain, payment, payment_requirement, teamwork};
use super::{finish_choice, instruction_context, is_instructed_cast};

pub(in crate::game) fn can_restart(engine: &MagicEngine) -> bool {
    unpayable_announcement(engine).is_some()
}

fn unpayable_announcement(engine: &MagicEngine) -> Option<&InFlightAction> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    if (choices.variables.is_empty()
        && choices.target_groups.is_empty()
        && choices.modes.is_empty())
        || cursor.assist.is_some()
    {
        return None;
    }
    let available = reversible_budget(engine, cursor.decision_player, cursor.subject, choices)?;
    exceeds_budget(engine, cursor.subject, choices, available).then_some(cursor)
}

/// A forced cast can try a chosen X before assigning targets and locking its
/// cost. Keep this speculative domain to printed mana X and payments that can
/// be proved impossible and reversed without committing a mana activation.
pub(in crate::game) fn initial_x_domain(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    payable: &PendingVariable,
) -> Option<PendingVariable> {
    if !matches!(subject, InFlightSubject::Cast(_))
        || !payable.allowed_values.is_empty()
        || engine.ability_for_subject(subject).is_some_and(|ability| {
            super::super::variable::graveyard_defined_x(ability)
                || super::super::target_reassignment::spell_target_defines_x(ability)
                || ability.variable_maximum.is_some()
                || ability.mode_choice.is_some()
                || engine.pack.ability_has_variable_additional_cost(ability)
        })
        || super::super::query_target_offers::chosen_target_maximum(engine, subject).is_some()
    {
        return None;
    }
    let choices = StackChoices::default();
    reversible_budget(engine, player, subject, &choices)?;
    let face = engine.selected_spell_face(subject.object())?;
    let catalog = engine.pack.catalog();
    let cost = catalog.face(face)?.mana_cost;
    let occurrences = catalog
        .cost(cost)?
        .symbols
        .iter()
        .filter(|symbol| **symbol == ManaSymbol::Variable)
        .count();
    let occurrences = i64::try_from(occurrences).ok()?;
    let maximum = (i64::MAX - catalog.cost_mana_value(cost, 0)?).checked_div(occurrences)?;
    (maximum > payable.maximum.get())
        .then(|| PendingVariable::interval(payable.id, payable.minimum, CheckedI64::new(maximum)))
}

pub(in crate::game) fn can_try_unpayable_x(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    groups: &[PendingTargetGroup],
) -> bool {
    // The cost with no targets selected is a lower bound only when selecting
    // a target cannot apply a reduction. A chosen target may add mana to it.
    reversible_budget(engine, player, subject, choices).is_some_and(|available| {
        exceeds_budget(engine, subject, choices, available)
            && !engine.has_legal_targeted_cost_reduction(subject, groups)
            && !super::super::cost_tapped_target::can_offer(engine, player, subject, choices)
    })
}

fn exceeds_budget(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    available: i64,
) -> bool {
    engine
        .spell_payment_options_with_static_modifiers(subject, choices)
        .is_some_and(|options| {
            !options.is_empty()
                && options.into_iter().all(|(requirements, _, _)| {
                    // Compare against the budget without overflowing on large X.
                    requirements
                        .into_iter()
                        .try_fold(available, |remaining, requirement| {
                            let needed = payment_requirement::requirement_amount(requirement).get();
                            (needed <= remaining).then(|| remaining - needed)
                        })
                        .is_none()
                })
        })
}

fn reversible_budget(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<i64> {
    if !is_instructed_cast(engine, subject)
        || payment::assist::intrinsic(engine, subject)
        || payment::delve::applies(engine, player, subject)
        || bargain::available(engine, subject)
        || teamwork::available(engine, subject)
        || !engine
            .additional_costs_for_subject(subject, choices)?
            .is_empty()
    {
        return None;
    }
    mana_upper_bound(engine, player, subject)
}

fn mana_upper_bound(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<i64> {
    let unlimited = engine.unlimited_mana_for(player);
    if unlimited.every_kind
        || !unlimited.kinds.is_empty()
        || crate::game::mana_activation_triggers::has_activation_trigger_sources(
            engine.rules_query(),
        )
    {
        return None;
    }
    let floating = engine
        .player(player)?
        .mana
        .iter()
        .try_fold(0_i64, |sum, unit| sum.checked_add(unit.amount.get()))?;
    let mut sources = BTreeSet::new();
    for source in engine.available_mana_abilities_for_subject(player, subject) {
        // Fixed tap-only production excludes mana choices, object movements,
        // and amount queries whose answers can change during the payment.
        let ability =
            engine.effective_mana_ability_definition(source.source, source.ability_ordinal)?;
        vizier_content_magic::decode_activated_tap_mana(engine.pack.catalog(), ability)?;
        let units = engine.checked_mana_units(source).ok()?;
        if !matches!(units.as_slice(), [unit] if unit.amount.get() == 1) {
            return None;
        }
        sources.insert(source.source);
    }
    floating.checked_add(i64::try_from(sources.len()).ok()?)
}

pub(in crate::game) fn restart(engine: &mut MagicEngine) -> MagicOutcome {
    let refused = || command::rejected(CommandRejection::IllegalPaymentDecision);
    let Some(cursor) = unpayable_announcement(engine) else {
        return refused();
    };
    let chosen = cursor.subject.object();
    let Some(context) = instruction_context(engine, chosen) else {
        return refused();
    };
    let Some(revision) = cursor.decision_revision.0.checked_add(1).map(StateRevision) else {
        return command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut preview = engine.clone();
    preview.in_flight = None;
    let mut outcome = finish_choice(
        &mut preview,
        cursor.meta,
        context.instruction_source,
        Some(chosen),
    );
    let Some(mut next) = preview.in_flight.take() else {
        return refused();
    };
    match &mut outcome {
        MagicOutcome::SuspendedVariables(decision) => {
            let Ok(Some(payable)) =
                preview.payable_variable_range(next.decision_player, next.subject)
            else {
                return command::faulted(EngineFault::InvalidInFlightVariables);
            };
            let InFlightStage::Variables { variables, .. } = &mut next.stage else {
                return command::faulted(EngineFault::InvalidInFlightVariables);
            };
            *variables = crate::game::additional_cost::counted::with_beside_x(
                &preview,
                next.decision_player,
                next.subject,
                payable,
            );
            decision.variables.clone_from(variables);
            decision.expected_revision = revision;
        }
        MagicOutcome::SuspendedModes(decision) => decision.expected_revision = revision,
        MagicOutcome::Suspended(decision) => decision.expected_revision = revision,
        _ => return refused(),
    }
    next.decision_revision = revision;
    next.refresh_hash();
    engine.in_flight = Some(next);
    outcome
}
