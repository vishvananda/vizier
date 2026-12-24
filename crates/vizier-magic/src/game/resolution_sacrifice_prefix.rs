//! Order a source tap before an opponent's choice of sacrifice.

use vizier_content_magic::{
    AbilityDefinition, ResolutionPaymentCost, ResolutionPaymentOutcome, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome,
};
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation, ProgramKind};

use crate::state::{ObjectReference, ObjectRole, PriorityState, RulesSource, ZoneChangeRequest};

use super::command::{ResolutionAnswers, ResolutionDecision, faulted};
use super::in_flight::{InFlightStage, InFlightSubject, PlayerChoicePurpose};
use super::query::RulesQuery;
use super::triggers::{self, ResolutionPaymentContext};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};

/// The verified source tap is the unpaid prefix of an opponent-selected sacrifice.
pub(super) fn precedes_choice(query: RulesQuery<'_>, definition: &AbilityDefinition) -> bool {
    if !definition
        .resolution_sacrifice
        .as_ref()
        .is_some_and(|sacrifice| {
            sacrifice.chooser == ResolutionSacrificeChooser::OpponentChosenByAbilityController
                && sacrifice.effect_on == ResolutionSacrificeOutcome::Always
        })
        || !definition
            .resolution_payment
            .as_ref()
            .is_some_and(|payment| {
                matches!(payment.cost, ResolutionPaymentCost::Fixed(_))
                    && payment.effect_on == ResolutionPaymentOutcome::Declined
                    && payment.preparation_program.is_none()
                    && payment.alternate_program.is_none()
            })
    {
        return false;
    }
    let Some((program, _)) = definition
        .programs
        .resolution
        .and_then(|id| query.pack.verified_program(id))
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ValidateTarget {
                    target,
                    target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
                },
                Operation::ConstBool { out, value: true },
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ] if program.parameters.as_slice() == [*target] && inputs.as_slice() == [*target, *out]
        )
}

pub(super) fn choice_ready(
    query: RulesQuery<'_>,
    object: ObjectId,
    definition: &AbilityDefinition,
) -> bool {
    if !precedes_choice(query, definition) {
        return true;
    }
    let Some(ability) = query.resolution_ability(object) else {
        return false;
    };
    query.is_resolving_object(object)
        && query.player_is_playing(ability.controller)
        && !matches!(
            ability.source,
            ObjectReference::Live(id) if matches!(
                query.object(id).map(|source| &source.role),
                Some(ObjectRole::Permanent(permanent)) if !permanent.tapped && !permanent.phased_out
            )
        )
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    definition: &AbilityDefinition,
    context: ResolutionPaymentContext,
) -> MagicOutcome {
    match stage(engine, meta, object, definition, context) {
        Ok(outcome) => outcome,
        Err(error) => faulted(error),
    }
}

fn stage(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    definition: &AbilityDefinition,
    context: ResolutionPaymentContext,
) -> Result<MagicOutcome, EngineFault> {
    let query = engine.rules_query();
    let reference = query
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let source = RulesSource::Object(reference.clone());
    let mut plan = triggers::payment_prefix(engine, object, context)?;
    let priority = &engine.active_flow().priority;
    if *priority != PriorityState::Unavailable {
        plan.before
            .push(crate::state::MagicEventKind::PriorityChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before: priority.clone(),
                after: PriorityState::Unavailable,
            });
    }
    let staged = engine.preview_boundary_prefix(meta, source.clone(), plan.clone())?;
    let tap = engine.query_staged_state(staged, |query| -> Result<_, EngineFault> {
        let ability = query
            .rules_query()
            .resolution_ability(object)
            .ok_or(EngineFault::StackObject)?;
        let ObjectReference::Live(id) = ability.source else {
            return Ok(None);
        };
        let mut taps = Vec::new();
        super::trigger_tapped::push_mutation(
            query.rules_query(),
            None,
            &crate::state::TargetRef::Object(id),
            true,
            Some(ability.controller),
            &mut taps,
        )?;
        Ok(taps.pop())
    })?;
    plan.post_middle.extend(tap);
    let staged = engine.preview_boundary_prefix(meta, source.clone(), plan.clone())?;
    let has_prefix_events = staged.next_event != engine.state.next_event;
    let sacrifice = definition
        .resolution_sacrifice
        .as_ref()
        .ok_or(EngineFault::AbilityDefinition)?;
    let decision = engine.query_staged_state(staged, |engine| {
        let query = engine.rules_query();
        let ability = query
            .resolution_ability(object)
            .ok_or(EngineFault::StackObject)?;
        let candidates = query
            .resolution_sacrifice_candidates(&ability, sacrifice)
            .ok_or(EngineFault::TriggerPlayer)?;
        let opponents = query.resolution_opponents(ability.controller);
        if candidates.is_empty() {
            return Ok(None);
        }
        let (player, stage) = match opponents.as_slice() {
            [] => return Ok(None),
            [player] => (
                *player,
                InFlightStage::ObjectChoice {
                    candidates,
                    chosen: Vec::new(),
                },
            ),
            _ => (
                ability.controller,
                InFlightStage::PlayerChoice {
                    candidates: opponents,
                    purpose: PlayerChoicePurpose::ResolutionOpponent,
                },
            ),
        };
        Ok(Some(ResolutionDecision {
            subject: InFlightSubject::ResolutionAbility(object),
            player,
            stage,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        }))
    })?;
    if let Some(decision) = decision {
        if !has_prefix_events {
            // A resumed payment may already have a resolving stack object
            // and a tapped or departed source. Only the cursor needs to move.
            let ability = engine
                .rules_query()
                .resolution_ability(object)
                .ok_or(EngineFault::StackObject)?
                .into_owned();
            return Ok(engine.begin_resolution_sacrifice(meta, object, &ability, sacrifice));
        }
        let continuation_meta = engine.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
        return Ok(engine.commit_resolution_pause(continuation_meta, source, plan, decision));
    }
    if matches!(reference, ObjectReference::Live(_)) {
        plan.zone_change_batches
            .push(vec![ZoneChangeRequest::retire(object)]);
    }
    plan.after
        .push(super::resolve::stop_resolving(engine, object));
    let saved = engine.in_flight.take();
    let outcome =
        engine.commit_with_state_based_plan(meta, source, plan, engine.priority_starter());
    if outcome.refused() {
        engine.in_flight = saved;
    }
    Ok(outcome)
}
