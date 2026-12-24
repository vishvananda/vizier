//! Continue an unavailable upkeep payment through its non-targeted choices.

use vizier_content_magic::upkeep_opponent_control_program as shape;
use vizier_core::{ObjectId, PlayerId};

use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, PriorityState, RulesSource, StackAbilityState,
    TargetRef, VariableId, ZoneKind,
};

use super::super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use super::super::evaluator::RuntimeValue;
use super::super::in_flight::{InFlightStage, InFlightSubject, PlayerChoicePurpose};
use super::super::query::RulesQuery;
use super::super::triggers::{self, ResolutionPaymentContext};
use super::super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};

/// The scalar names a position in the frozen player ring. Before selection it
/// records only that the unpaid prefix was committed, even if the tap changed
/// no state. The program has no announced variables or targets.
const OPPONENT_SEAT: VariableId = VariableId(u32::MAX - 16384);
const CHOOSING_OPPONENT: i64 = -1;

pub(in crate::game) fn supports(query: RulesQuery<'_>, ability: &StackAbilityState) -> bool {
    query
        .pack
        .verified_program(ability.program)
        .is_some_and(|(program, _)| shape::matches(program))
        && query
            .pack
            .catalog()
            .ability(ability.definition)
            .is_some_and(|definition| {
                shape::sacrifice_cost(query.pack.catalog(), definition).is_some()
            })
}

pub(in crate::game) fn opponent_choice(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Option<(PlayerId, Vec<PlayerId>)> {
    let ability = pending(query, object)?;
    let seat = ability.choices.variables.get(&OPPONENT_SEAT)?.get();
    if seat != CHOOSING_OPPONENT || creature_candidates(query, &ability).ok()?.is_empty() {
        return None;
    }
    let opponents = query.resolution_opponents(ability.controller);
    (opponents.len() > 1).then_some((ability.controller, opponents))
}

pub(in crate::game) fn creature_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let query = engine.rules_query();
    let ability = pending(query, object)?;
    let seat = usize::try_from(ability.choices.variables.get(&OPPONENT_SEAT)?.get()).ok()?;
    let opponent = *query.active_game().player_ring.get(seat)?;
    if !query
        .resolution_opponents(ability.controller)
        .contains(&opponent)
    {
        return None;
    }
    let creatures = creature_candidates(query, &ability).ok()?;
    (!creatures.is_empty()).then_some((opponent, creatures))
}

fn pending(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Option<std::borrow::Cow<'_, StackAbilityState>> {
    let ability = query.resolution_ability(object)?;
    (query.is_resolving_object(object) && supports(query, &ability)).then_some(ability)
}

fn creature_candidates(
    query: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Result<Vec<ObjectId>, EngineFault> {
    if live_source(query, ability).is_none() || !query.player_is_playing(ability.controller) {
        return Ok(Vec::new());
    }
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(vizier_content_magic::PermanentType::Creature.oracle_name())
        .ok_or(EngineFault::AbilityDefinition)?;
    let mut candidates = Vec::new();
    for object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if !matches!(query.object(*object).map(|state| &state.role),
            Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
            || query.controller(*object) != Some(ability.controller)
        {
            continue;
        }
        if query
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?
            .type_line
            .card_types
            .contains(&creature)
        {
            candidates.push(*object);
        }
    }
    candidates.sort_unstable();
    Ok(candidates)
}

fn live_source(query: RulesQuery<'_>, ability: &StackAbilityState) -> Option<ObjectId> {
    let ObjectReference::Live(source) = ability.source else {
        return None;
    };
    matches!(query.object(source).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
    .then_some(source)
}

pub(in crate::game) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    context: ResolutionPaymentContext,
) -> MagicOutcome {
    start(engine, meta, object, context).unwrap_or_else(faulted)
}

fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    context: ResolutionPaymentContext,
) -> Result<MagicOutcome, EngineFault> {
    let (source, plan, decision) = unpaid_plan(engine, meta, object, context)?;
    if let Some(decision) = decision {
        let continuation = engine.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
        return Ok(engine.commit_resolution_pause(continuation, source, plan, decision));
    }
    Ok(engine.commit_with_state_based_plan(meta, source, plan, engine.priority_starter()))
}

pub(in crate::game) fn unpaid_plan(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    context: ResolutionPaymentContext,
) -> Result<(RulesSource, BoundaryPlan, Option<ResolutionDecision>), EngineFault> {
    let query = engine.rules_query();
    let reference = query
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let source = RulesSource::Object(reference.clone());
    let mut plan = triggers::payment_prefix(engine, object, context)?;
    let priority = &engine.active_flow().priority;
    if *priority != PriorityState::Unavailable {
        plan.before.push(MagicEventKind::PriorityChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: priority.clone(),
            after: PriorityState::Unavailable,
        });
    }
    let staged = engine.preview_boundary_prefix(meta, source.clone(), plan.clone())?;
    let query = RulesQuery::new(&staged, &engine.pack, &engine.characteristic_rules);
    let ability = query
        .resolution_ability(object)
        .ok_or(EngineFault::StackObject)?;
    if let Some(source) = live_source(query, &ability) {
        super::super::trigger_tapped::push_mutation(
            query,
            None,
            &TargetRef::Object(source),
            true,
            Some(ability.controller),
            &mut plan.post_middle,
        )?;
    }
    let staged = engine.preview_boundary_prefix(meta, source.clone(), plan.clone())?;
    let query = RulesQuery::new(&staged, &engine.pack, &engine.characteristic_rules);
    let (receipt, decision) = next_choice(query, object, None)?;
    plan.post_middle.extend(receipt);
    if decision.is_none() {
        if matches!(reference, ObjectReference::Live(_)) {
            plan.zone_change_batches
                .push(vec![crate::state::ZoneChangeRequest::retire(object)]);
        }
        plan.after
            .push(super::super::resolve::stop_resolving(engine, object));
    }
    Ok((source, plan, decision))
}

pub(in crate::game) fn select_opponent(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    opponent: PlayerId,
) -> MagicOutcome {
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    match next_choice(engine.rules_query(), object, Some(opponent)) {
        Ok((receipt, Some(decision))) => {
            let plan = BoundaryPlan {
                before: receipt.into_iter().collect(),
                ..BoundaryPlan::default()
            };
            let continuation = engine.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
            engine.commit_resolution_pause(
                continuation,
                RulesSource::Object(reference),
                plan,
                decision,
            )
        }
        Ok((_, None)) => finish(engine, meta, object, opponent, None),
        Err(error) => faulted(error),
    }
}

pub(in crate::game) fn next_choice(
    query: RulesQuery<'_>,
    object: ObjectId,
    opponent: Option<PlayerId>,
) -> Result<(Option<MagicEventKind>, Option<ResolutionDecision>), EngineFault> {
    let ability = pending(query, object).ok_or(EngineFault::AbilityDefinition)?;
    let creatures = creature_candidates(query, &ability)?;
    let opponents = query.resolution_opponents(ability.controller);
    if creatures.is_empty() || opponents.is_empty() {
        return Ok((None, None));
    }
    let selected = opponent.filter(|player| opponents.contains(player)).or({
        if let [player] = opponents.as_slice() {
            Some(*player)
        } else {
            None
        }
    });
    let (player, stage, seat) = if let Some(player) = selected {
        let seat = query
            .active_game()
            .player_ring
            .iter()
            .position(|seat| *seat == player)
            .and_then(|seat| i64::try_from(seat).ok())
            .ok_or(EngineFault::TriggerPlayer)?;
        (
            player,
            InFlightStage::ObjectChoice {
                candidates: creatures,
                chosen: Vec::new(),
            },
            seat,
        )
    } else {
        (
            ability.controller,
            InFlightStage::PlayerChoice {
                candidates: opponents,
                purpose: PlayerChoicePurpose::ResolutionOpponent,
            },
            CHOOSING_OPPONENT,
        )
    };
    let mut choices = ability.choices.clone();
    choices.variables.insert(OPPONENT_SEAT, seat.into());
    let receipt = (choices != ability.choices).then(|| MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(ability.choices.clone()),
        after: Box::new(choices),
    });
    Ok((
        receipt,
        Some(ResolutionDecision {
            subject: InFlightSubject::ResolutionAbility(object),
            player,
            stage,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        }),
    ))
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    opponent: PlayerId,
    creature: Option<ObjectId>,
) -> MagicOutcome {
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    let plan = match finish_plan(
        engine,
        object,
        creature.map(|creature| (opponent, creature)),
    ) {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    engine.in_flight = None;
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(reference),
        plan,
        engine.priority_starter(),
    )
}

pub(in crate::game) fn finish_plan(
    engine: &MagicEngine,
    object: ObjectId,
    choice: Option<(PlayerId, ObjectId)>,
) -> Result<BoundaryPlan, EngineFault> {
    let query = engine.rules_query();
    let reference = query
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let ability = pending(query, object).ok_or(EngineFault::AbilityDefinition)?;
    let effects = if let Some((opponent, creature)) = choice {
        if !creature_choice(engine, object).is_some_and(|(chooser, candidates)| {
            chooser == opponent && candidates.contains(&creature)
        }) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let definition = query
            .pack
            .catalog()
            .ability(ability.definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        let (program, verification) = query
            .pack
            .verified_program(ability.program)
            .ok_or(EngineFault::AbilityProgram)?;
        triggers::evaluate_stack_program(
            query,
            &ability,
            definition,
            program,
            verification,
            vec![
                RuntimeValue::Object(ability.source.clone()),
                RuntimeValue::Ability(ability.definition),
                RuntimeValue::Bool(true),
                RuntimeValue::Target(TargetRef::Object(creature)),
                RuntimeValue::Target(TargetRef::Player(opponent)),
            ],
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?
    } else {
        Vec::new()
    };
    triggers::plan_evaluated_chunk(engine, &reference, &ability, effects, true)
}
