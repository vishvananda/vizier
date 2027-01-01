//! A resolving ability can pay by moving a chosen set of permanents or cards.

use vizier_content_magic::{AbilityZone, ResolutionPaymentCost, ResolutionPaymentOutcome};
use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupSelection};
use super::query::RulesQuery;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::ObjectGroupChoiceSpec;
use crate::state::{
    ObjectReference, ObjectRole, StackChoices, VariableId, ZoneKind, ZoneMoveReason,
};

pub(super) fn current_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let engine = engine.into();
    if let Some(choice) = super::collect_evidence::current_choice(engine, object)
        .or_else(|| super::resolution_card_payment::current_choice(engine, object))
    {
        return Some(choice);
    }
    let ObjectRole::StackAbility(ability) = &engine.object(object)?.role else {
        return None;
    };
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let payment = definition.resolution_payment.as_ref()?;
    let ResolutionPaymentCost::MoveSelectedPermanents {
        selection,
        minimum,
        maximum: maximum_definition,
        exact_source_counter,
        ..
    } = &payment.cost
    else {
        return None;
    };
    let player = super::triggers::resolution_trigger_player(engine, ability, payment.payer)?;
    engine.player(player)?;
    let candidates =
        super::resolution_permanent_selection::candidates(engine, ability, selection).ok()?;
    let (minimum, maximum_definition) = exact_source_counter.map_or_else(
        || Some((u32::from(*minimum), u32::from(*maximum_definition))),
        |counter| exact_source_counter_count(engine, ability, counter).map(|count| (count, count)),
    )?;
    let maximum = u32::try_from(candidates.len())
        .ok()?
        .min(maximum_definition);
    Some((
        player,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::CostPayment,
            minimum,
            maximum,
            ordered: false,
            candidates,
        },
    ))
}

pub(in crate::game) fn mandatory(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.resolution_ability(object).is_some_and(|ability| {
        query
            .pack
            .catalog()
            .ability(ability.definition)
            .is_some_and(|definition| {
                definition
                    .resolution_payment
                    .as_ref()
                    .is_some_and(|payment| {
                        matches!(
                            payment.cost,
                            ResolutionPaymentCost::MoveSelectedPermanents {
                                mandatory: true,
                                ..
                            }
                        )
                    })
            })
    })
}

pub(super) fn is_pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(cursor.subject, InFlightSubject::ResolutionAbility(_))
            && matches!(
                cursor.stage,
                InFlightStage::ObjectGroupChoice {
                    kind: ObjectGroupChoiceKind::CostPayment,
                    ..
                }
            )
    })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let Some((player, choice)) = current_choice(engine.rules_query(), object) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if choice.minimum > choice.maximum {
        return finish(engine, meta, object, None);
    }
    // Even an empty choice has a paid-zero outcome distinct from declining.
    let cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::ResolutionAbility(object),
        choice,
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_object_group_decision().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedObjectGroup,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (decision, revision, selected) = match &command {
        MagicCommand::ChooseObjectGroup {
            decision_id,
            decision_revision,
            objects,
        } => (*decision_id, *decision_revision, Some(objects)),
        MagicCommand::DecisionCancellation {
            decision_id,
            decision_revision,
        } => (*decision_id, *decision_revision, None),
        _ => return faulted(EngineFault::DecisionRouting),
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(error) = engine.validate_meta(meta) {
        return rejected(error);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !is_pending(engine)
        || !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision
        || cursor.decision_revision != revision
        || cursor.validate_fence_in(engine).is_err()
        || engine.validate_in_flight_object_group(cursor).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if selected.is_none() && mandatory(engine.rules_query(), object) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut validated = cursor.clone();
    if let Some(selected) = selected
        && validated.select_object_group(selected.clone()).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let suspended = engine.in_flight.take();
    let outcome = finish(engine, meta, object, selected.map(Vec::as_slice));
    // The payment's effect can ask its own question, as whom a token
    // attacks (rule 508.4) or which of two rules applies first (616.1).
    let asks_order = matches!(outcome, MagicOutcome::SuspendedReplacement(_));
    if asks_order {
        keep(engine, validated.object_group_selections);
    } else if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    if asks_order || outcome.accepted_payment_boundary() {
        return engine.record_resumed_outcome(key, meta, command, outcome);
    }
    outcome
}

/// The order question waits for a plan that is not committed. It keeps the
/// permanents of the payment, so that the same plan is made again.
pub(super) fn keep(engine: &mut MagicEngine, selections: Vec<ObjectGroupSelection>) {
    if let Some(cursor) = engine.in_flight.as_mut() {
        cursor.object_group_selections = selections;
        cursor.refresh_hash();
    }
}

/// The payment that the resolving `object` asks for.
pub(super) fn answered_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    current_choice(engine, object)
        .or_else(|| super::resolution_discard::whole_choice(engine.rules_query(), object))
}

/// Make the plan of an answered payment again (rule 608.2c).
pub(super) fn pay_again(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    paid: ObjectGroupSelection,
) -> MagicOutcome {
    let outcome = match super::resolution_discard::whole_choice(engine.rules_query(), object) {
        Some((player, _)) => {
            super::resolution_discard::pay(engine, meta, object, player, paid.objects.clone())
        }
        None => finish(engine, meta, object, Some(&paid.objects)),
    };
    if matches!(outcome, MagicOutcome::SuspendedReplacement(_)) {
        keep(engine, vec![paid]);
    }
    outcome
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: Option<&[ObjectId]>,
) -> MagicOutcome {
    if let Some(payment) = super::collect_evidence::payment(engine.rules_query(), object)
        && let Some(selected) = selected
        && !payment.accepts(engine.rules_query(), selected)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let result = prepare(engine, object, selected);
    let (choices, requests) = match result {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.resolve_stack_ability_object_payment_outcome(
        meta,
        object,
        if selected.is_some() {
            ResolutionPaymentOutcome::Paid
        } else {
            ResolutionPaymentOutcome::Declined
        },
        choices,
        requests,
    )
}

/// The moves a payment makes and the count it records; `None` declines.
fn prepare(
    engine: &MagicEngine,
    object: ObjectId,
    selected: Option<&[ObjectId]>,
) -> Result<(StackChoices, Vec<crate::state::ZoneChangeRequest>), EngineFault> {
    if let Some(payment) = super::collect_evidence::payment(engine.rules_query(), object) {
        return payment.plan(engine, selected);
    }
    if super::resolution_card_payment::offers(engine.rules_query(), object) {
        return super::resolution_card_payment::prepare(engine, object, selected);
    }
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .active_object(object)
        .ok_or(EngineFault::StackObject)?
        .role
    else {
        return Err(EngineFault::StackObject);
    };
    let payment = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.resolution_payment.as_ref())
        .ok_or(EngineFault::AbilityDefinition)?;
    let ResolutionPaymentCost::MoveSelectedPermanents {
        destination,
        quantity_variable,
        minimum,
        maximum,
        exact_source_counter,
        ..
    } = &payment.cost
    else {
        return Err(EngineFault::AbilityDefinition);
    };
    let kind = match destination {
        AbilityZone::Exile => ZoneKind::Exile,
        AbilityZone::Hand => ZoneKind::Hand,
        AbilityZone::Graveyard => ZoneKind::Graveyard,
        _ => return Err(EngineFault::AbilityDefinition),
    };
    // Declining pays nothing, so a payment's bounds do not apply to it. A
    // cost nobody can pay -- sacrifice another creature, with none to
    // sacrifice -- is declined without asking, and checking the empty
    // decline against the minimum a payment needs faulted every one.
    let paying = selected.is_some();
    let mut selected = selected.unwrap_or_default().to_vec();
    selected.sort_unstable();
    if paying && (selected.len() < usize::from(*minimum) || selected.len() > usize::from(*maximum))
    {
        return Err(EngineFault::DecisionRouting);
    }
    if paying && let Some(counter) = exact_source_counter {
        let required = exact_source_counter_count(engine.rules_query(), ability, *counter)
            .ok_or(EngineFault::AbilityDefinition)?;
        if u32::try_from(selected.len()).ok() != Some(required) {
            return Err(EngineFault::DecisionRouting);
        }
    }
    let mut requests = Vec::new();
    for object in &selected {
        let owner = engine.owner(*object).ok_or(EngineFault::ZoneChange)?;
        let location = engine.location(kind, (kind != ZoneKind::Exile).then_some(owner));
        let request = super::zone_move::plan(
            engine,
            &crate::state::TargetRef::Object(*object),
            location,
            owner,
        )?;
        requests.extend(request.map(|request| {
            if kind == ZoneKind::Graveyard {
                request.with_reason(ZoneMoveReason::Sacrifice)
            } else {
                request
            }
        }));
    }
    let mut choices = StackChoices {
        ordered_objects: selected.into_iter().map(ObjectReference::Live).collect(),
        ..StackChoices::default()
    };
    choices
        .variables
        .insert(VariableId(u32::from(*quantity_variable)), 0.into());
    Ok((choices, requests))
}

pub(in crate::game) fn record_performed_count(
    definition: &vizier_content_magic::AbilityDefinition,
    requests: &[crate::state::ZoneChangeRequest],
    events: &[crate::state::CommittedEvent],
    choices: &mut StackChoices,
) -> Result<(), EngineFault> {
    use crate::state::{MagicEventKind, ZoneDestination};
    if super::collect_evidence::with_arrival(definition) && !requests.is_empty() {
        return super::collect_evidence::receipt(requests, events, choices);
    }
    let Some(ResolutionPaymentCost::MoveSelectedPermanents {
        quantity_variable, ..
    }) = definition
        .resolution_payment
        .as_ref()
        .map(|payment| &payment.cost)
    else {
        return Ok(());
    };
    let destinations: std::collections::BTreeMap<_, _> = requests
        .iter()
        .filter_map(|request| match request.destination {
            ZoneDestination::Move { location, .. } => Some((request.object, location)),
            ZoneDestination::Retire => None,
        })
        .collect();
    let count = events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(|transition| {
            destinations
                .get(&transition.old_object)
                .is_some_and(|location| {
                    transition
                        .successors
                        .iter()
                        .any(|successor| &successor.object.location == location)
                })
        })
        .count();
    let count = i64::try_from(count).map_err(|_| EngineFault::ProgramEvaluation)?;
    choices
        .variables
        .insert(VariableId(u32::from(*quantity_variable)), count.into());
    Ok(())
}

fn exact_source_counter_count(
    engine: RulesQuery<'_>,
    ability: &crate::state::StackAbilityState,
    counter: vizier_content_magic::CounterKind,
) -> Option<u32> {
    let ObjectReference::Live(source) = ability.source else {
        return None;
    };
    let count = engine
        .object(source)?
        .counters
        .get(&super::source_counter::kind_id(counter))
        .copied()
        .unwrap_or(crate::state::GameInt::ZERO)
        .get();
    u32::try_from(count).ok()
}
