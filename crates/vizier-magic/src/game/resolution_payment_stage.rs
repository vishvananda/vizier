//! Post-boundary continuation for triggered payments whose preparation effects
//! must commit before the payment amount is locked.

use vizier_content_magic::ResolutionPaymentCost;
use vizier_core::PlayerId;

use super::query::RulesQuery;
use super::{MagicCommandMeta, MagicEngine};
use crate::state::{
    GameInt, ObjectReference, ObjectRole, StackAbilityState, StackChoices, VariableId,
};

/// Reconstruct the permitted payer for a fixed mana offer.
pub(super) fn mana_payer_matches<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
) -> Option<bool> {
    let engine = engine.into();
    let ObjectRole::StackAbility(ability) = &engine.resolution_object(object)?.role else {
        return None;
    };
    let payment = engine
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    if !matches!(
        payment.cost,
        ResolutionPaymentCost::Fixed(_)
            | ResolutionPaymentCost::CostList { .. }
            | ResolutionPaymentCost::FixedReflexive { .. }
            | ResolutionPaymentCost::DynamicGeneric(_)
    ) {
        return None;
    }
    Some(match payment.payer {
        vizier_content_magic::TriggerPlayer::AnyPlayer => engine.player_is_playing(player),
        vizier_content_magic::TriggerPlayer::FirstWillingOpponent => {
            opponent_payers(engine, ability.controller).any(|payer| payer == player)
        }
        vizier_content_magic::TriggerPlayer::AbilityController
        | vizier_content_magic::TriggerPlayer::OpponentOfAbilityController
        | vizier_content_magic::TriggerPlayer::SubjectController
        | vizier_content_magic::TriggerPlayer::ActivePlayer
        | vizier_content_magic::TriggerPlayer::TargetOwner { .. }
        | vizier_content_magic::TriggerPlayer::TargetPlayer { .. }
        | vizier_content_magic::TriggerPlayer::DefendingPlayer
        | vizier_content_magic::TriggerPlayer::EventActor => {
            super::triggers::resolution_trigger_player(engine, ability, payment.payer)
                == Some(player)
        }
    })
}

pub(super) fn opponent_payers(
    engine: RulesQuery<'_>,
    controller: PlayerId,
) -> impl Iterator<Item = PlayerId> + '_ {
    engine
        .players_in_apnap_order_iter()
        .filter(move |player| engine.players_are_opponents(controller, *player))
}

pub(super) fn next_opponent_payer(
    engine: RulesQuery<'_>,
    controller: PlayerId,
    current: PlayerId,
) -> Option<PlayerId> {
    opponent_payers(engine, controller)
        .skip_while(|player| *player != current)
        .nth(1)
}

/// A variable price may be locked by an earlier resolution stage. The
/// current decision must already have its price and payer before it can be
/// quoted independently of what the ability does afterward.
pub(super) fn mana_only_payer_matches(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    choices: &StackChoices,
) -> bool {
    let query = engine.rules_query();
    if let Some(matches) = mana_payer_matches(query, object, player) {
        return matches;
    }
    let Some(ObjectRole::StackAbility(ability)) =
        query.resolution_object(object).map(|row| &row.role)
    else {
        return false;
    };
    let Some(payment) = query
        .pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.resolution_payment.as_ref())
    else {
        return false;
    };
    matches!(
        payment.cost,
        ResolutionPaymentCost::PerSourceCounter { .. }
            | ResolutionPaymentCost::DynamicGeneric(_)
            // The payer announced the amount, so only its mana remains. What
            // follows can read a zone that the payer cannot see.
            | ResolutionPaymentCost::AnyAmount
    ) && super::triggers::resolution_trigger_player(query, ability, payment.payer) == Some(player)
        && valid_variables(query, object, choices)
}

/// Whether the resolution offers a payment whose amount the payer chooses.
pub(super) fn offers_any_amount(query: RulesQuery<'_>, object: vizier_core::ObjectId) -> bool {
    query.resolution_ability(object).is_some_and(|ability| {
        query
            .pack
            .catalog()
            .ability(ability.definition)
            .and_then(|definition| definition.resolution_payment.as_ref())
            .is_some_and(|payment| payment.cost == ResolutionPaymentCost::AnyAmount)
    })
}

/// An opened payment owns locked operands, separate from the ability's
/// already-announced targets and modes.
pub(super) fn validate_locked_payment(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    choices: &StackChoices,
) -> Option<bool> {
    let query = engine.rules_query();
    let ability = query.resolution_ability(object)?;
    let payment = engine
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let expected = match &payment.cost {
        ResolutionPaymentCost::DynamicGeneric(_) => engine
            .dynamic_resolution_payment_requirements(object, choices)
            .map(|_| StackChoices::default()),
        cost @ (ResolutionPaymentCost::PerSourceCounter { .. }
        | ResolutionPaymentCost::PerSourceCounterAndLife { .. }) => {
            prepared_choices(query, &ability, cost)
        }
        _ => return None,
    };
    Some(
        expected.as_ref() == Some(choices)
            && super::triggers::resolution_trigger_player(query, &ability, payment.payer)
                == Some(player),
    )
}

pub(super) fn begin_cost(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    cost: &ResolutionPaymentCost,
) -> super::MagicOutcome {
    use super::EngineFault;
    use super::command::faulted;
    if !engine.rules_query().player_is_playing(player) {
        // CR 800.4f: preserve the captured payer's identity, but do not offer
        // them input or substitute a surviving player to pay the cost.
        return engine.resolve_stack_ability_payment_outcome(
            meta,
            object,
            vizier_content_magic::ResolutionPaymentOutcome::Declined,
            StackChoices::default(),
            super::payment::ManaSourcePaymentPlan::default(),
            None,
        );
    }
    match cost {
        ResolutionPaymentCost::Fixed(_)
        | ResolutionPaymentCost::CostList { .. }
        | ResolutionPaymentCost::FixedReflexive { .. } => {
            engine.suspend_resolution_for_payment(meta, object, player)
        }
        ResolutionPaymentCost::PlayerCounters { .. } => {
            super::player_counter_payment::begin(engine, meta, object, player)
        }
        ResolutionPaymentCost::AnyAmount => {
            engine.suspend_resolution_for_variables(meta, object, player)
        }
        ResolutionPaymentCost::AnyLife { .. } => {
            let Some(range) = super::chosen_life_payment::choice(engine.rules_query(), object)
            else {
                return faulted(EngineFault::AbilityDefinition);
            };
            engine.suspend_resolution_for_effect_variable(meta, object, player, range)
        }
        ResolutionPaymentCost::MoveSelectedPermanents { .. }
        | ResolutionPaymentCost::MoveSelectedCards { .. }
        | ResolutionPaymentCost::CollectEvidence { .. } => {
            super::resolution_object_payment::begin(engine, meta, object)
        }
        ResolutionPaymentCost::AnteTopCardOfLibrary => {
            let Some((_, candidates)) =
                super::resolution_ante_payment::choice(engine.rules_query(), object)
            else {
                return faulted(EngineFault::AbilityDefinition);
            };
            if candidates.is_empty() {
                super::resolution_ante_payment::finish(engine, meta, object, false)
            } else {
                engine.suspend_resolution_for_object_choice(meta, object, player, candidates)
            }
        }
        ResolutionPaymentCost::FixedPlayerCounters { .. }
        | ResolutionPaymentCost::Life { .. }
        | ResolutionPaymentCost::MillCards { .. }
        | ResolutionPaymentCost::SourcePowerLife
        | ResolutionPaymentCost::PerSourceCounterLife { .. }
        | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
        | ResolutionPaymentCost::SourceCounters { .. } => {
            let Some((_, _, candidates)) =
                super::resolution_resource_payment::choice(engine.rules_query(), object)
            else {
                return faulted(EngineFault::AbilityDefinition);
            };
            if candidates.is_empty() {
                super::resolution_resource_payment::finish(engine, meta, object, false)
            } else {
                engine.suspend_resolution_for_object_choice(meta, object, player, candidates)
            }
        }
        ResolutionPaymentCost::DynamicGeneric(_) => {
            if engine
                .dynamic_resolution_payment_requirements(object, &StackChoices::default())
                .is_none()
            {
                return faulted(EngineFault::AbilityDefinition);
            }
            engine.suspend_resolution_for_payment(meta, object, player)
        }
        ResolutionPaymentCost::PerSelectedPermanent { .. }
        | ResolutionPaymentCost::DiscardCards { .. } => faulted(EngineFault::AbilityDefinition),
        ResolutionPaymentCost::PerSourceCounter { .. }
        | ResolutionPaymentCost::PerSourceCounterAndLife { .. } => {
            let Some(ability) = engine.rules_query().object(object).and_then(|object| {
                let ObjectRole::StackAbility(ability) = &object.role else {
                    return None;
                };
                Some(ability.as_ref().clone())
            }) else {
                return faulted(EngineFault::StackObject);
            };
            let Some(choices) = prepared_choices(engine.rules_query(), &ability, cost) else {
                return faulted(EngineFault::AbilityDefinition);
            };
            engine.suspend_post_boundary_resolution_for_payment(meta, object, player, choices)
        }
    }
}

pub(super) fn begin_pending(engine: &mut MagicEngine, meta: MagicCommandMeta) -> bool {
    if engine.in_flight.is_some() {
        return false;
    }
    let Some(stack_object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let Some(ability) = engine
        .rules_query()
        .object(stack_object)
        .and_then(|object| {
            let ObjectRole::StackAbility(ability) = &object.role else {
                return None;
            };
            Some(ability.as_ref().clone())
        })
    else {
        return false;
    };
    let Some(payment) = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.resolution_payment.as_ref())
        .filter(|payment| payment.preparation_program.is_some())
        .cloned()
    else {
        return false;
    };
    let Some(player) =
        super::triggers::resolution_trigger_player(engine.rules_query(), &ability, payment.payer)
    else {
        return false;
    };
    if matches!(
        payment.cost,
        ResolutionPaymentCost::Life { .. }
            | ResolutionPaymentCost::SourcePowerLife
            | ResolutionPaymentCost::PerSourceCounterLife { .. }
            | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
    ) {
        let Some((_, _, candidates)) =
            super::resolution_resource_payment::choice(engine.rules_query(), stack_object)
        else {
            return false;
        };
        let mut meta = meta;
        meta.base_revision = engine.state.revision;
        let _ = engine.suspend_resolution_for_object_choice(meta, stack_object, player, candidates);
        return engine.in_flight.is_some();
    }
    if matches!(
        &payment.cost,
        ResolutionPaymentCost::MoveSelectedPermanents { .. }
            | ResolutionPaymentCost::CollectEvidence { .. }
    ) {
        let mut meta = meta;
        meta.base_revision = engine.state.revision;
        let _ = super::resolution_object_payment::begin(engine, meta, stack_object);
        return engine.in_flight.is_some();
    }
    if matches!(payment.cost, ResolutionPaymentCost::PlayerCounters { .. }) {
        let mut meta = meta;
        meta.base_revision = engine.state.revision;
        let _ = super::player_counter_payment::begin(engine, meta, stack_object, player);
        return engine.in_flight.is_some();
    }
    let Some(choices) = prepared_choices(engine.rules_query(), &ability, &payment.cost) else {
        return false;
    };
    let _ =
        engine.suspend_post_boundary_resolution_for_payment(meta, stack_object, player, choices);
    engine.in_flight.is_some()
}

pub(super) fn prepared_choices<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    cost: &ResolutionPaymentCost,
) -> Option<StackChoices> {
    let engine = engine.into();
    let source = engine.reference_object(&ability.source)?;
    engine.player(ability.controller)?;
    match cost {
        ResolutionPaymentCost::Fixed(_) | ResolutionPaymentCost::FixedReflexive { .. } => {
            Some(StackChoices::default())
        }
        ResolutionPaymentCost::PerSourceCounter { counter, .. }
        | ResolutionPaymentCost::PerSourceCounterAndLife { counter, .. } => {
            let count = if matches!(ability.source, ObjectReference::Live(_))
                && matches!(&source.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
            {
                GameInt::ZERO
            } else {
                source
                    .counters
                    .get(&super::source_counter::kind_id(*counter))
                    .copied()
                    .unwrap_or(GameInt::ZERO)
            };
            let mut choices = StackChoices::default();
            choices.variables.insert(VariableId(0), count);
            Some(choices)
        }
        ResolutionPaymentCost::PlayerCounters { .. }
        | ResolutionPaymentCost::CostList { .. }
        | ResolutionPaymentCost::AnyAmount
        | ResolutionPaymentCost::AnyLife { .. }
        | ResolutionPaymentCost::DynamicGeneric(_)
        | ResolutionPaymentCost::PerSelectedPermanent { .. }
        | ResolutionPaymentCost::DiscardCards { .. }
        | ResolutionPaymentCost::MillCards { .. }
        | ResolutionPaymentCost::SourceCounters { .. }
        | ResolutionPaymentCost::MoveSelectedPermanents { .. }
        | ResolutionPaymentCost::MoveSelectedCards { .. }
        | ResolutionPaymentCost::CollectEvidence { .. }
        | ResolutionPaymentCost::SourcePowerLife
        | ResolutionPaymentCost::PerSourceCounterLife { .. }
        | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
        | ResolutionPaymentCost::AnteTopCardOfLibrary
        | ResolutionPaymentCost::Life { .. }
        | ResolutionPaymentCost::FixedPlayerCounters { .. } => None,
    }
}

pub(super) fn valid_variables<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: vizier_core::ObjectId,
    choices: &StackChoices,
) -> bool {
    let engine = engine.into();
    let Some(ObjectRole::StackAbility(ability)) =
        engine.resolution_object(object).map(|object| &object.role)
    else {
        return false;
    };
    let Some(payment) = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.resolution_payment.as_ref())
    else {
        return choices.variables.is_empty();
    };
    if matches!(
        payment.cost,
        ResolutionPaymentCost::PerSourceCounter { .. }
            | ResolutionPaymentCost::PerSourceCounterAndLife { .. }
    ) {
        return prepared_choices(engine, ability, &payment.cost)
            .is_some_and(|expected| choices.variables == expected.variables);
    }
    if matches!(payment.cost, ResolutionPaymentCost::PlayerCounters { .. }) {
        return choices.variables.is_empty()
            || super::player_counter_payment::selected(engine, object, choices).is_some();
    }
    if matches!(payment.cost, ResolutionPaymentCost::AnyLife { .. }) {
        return choices.variables.is_empty()
            || super::chosen_life_payment::selected(engine, object, choices).is_some();
    }
    if matches!(payment.cost, ResolutionPaymentCost::AnyAmount) {
        return choices.variables.len() == 1
            && choices
                .variables
                .get(&VariableId(0))
                .is_some_and(|value| *value >= GameInt::ZERO);
    }
    choices.variables.is_empty()
}
