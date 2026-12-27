//! Stage the actual exile arrivals and play them within the parent resolution.
use super::{Prefix, Step, draw_cast, resolution_prefix, run};
use crate::game::command::{InitialMutation, InitialPlan};
use crate::game::entry_operations::LandPlay;
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::land_play_permission::can_play_during_resolution as can_play_land;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DesignationState, DrawCastInstruction, EvaluationRequest, ExilePlayStage,
    MagicEventKind, ObjectReference, ObjectRole, PriorityState, ProgramEvaluation, StackChoices,
    ZoneKind,
};
use vizier_content_magic::FaceDefId;
use vizier_core::{ObjectId, PlayerId};

#[path = "resolution_evaluation_exile_faces.rs"]
pub(in crate::game) mod faces;

/// The public exile receipt can include cards whose cast legality depends on
/// resources the waiting player cannot observe. The cards of an offer can be
/// hidden, so an offer asks also when none of them can be cast. It does not ask
/// when every player sees that each card is a land and it takes no land.
pub(in crate::game) fn private_offer(engine: &MagicEngine, request: &DrawCastInstruction) -> bool {
    let offered = request.offer.as_ref().is_some_and(|offer| {
        request
            .drawn
            .iter()
            .any(|&object| offer.terms.lands || !public_land(engine, object))
    });
    offered
        || (request.exile_play.is_some()
            && request.drawn.iter().any(|&object| {
                engine
                    .card_definition(object)
                    .is_none_or(|card| !faces::only_land_forms(&engine.pack, card))
            }))
}

/// A face-up land card in exile or in a graveyard.
fn public_land(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(row) = engine.state.active_object(object) else {
        return false;
    };
    (row.location == engine.location(ZoneKind::Exile, None)
        || engine
            .rules_query()
            .owner(object)
            .is_some_and(|owner| row.location == engine.location(ZoneKind::Graveyard, Some(owner))))
        && row
            .representation
            .card_like()
            .is_some_and(|card| card.face.face_down.is_none())
        && engine
            .card_definition(object)
            .is_some_and(|card| faces::only_land_forms(&engine.pack, card))
}

pub(in crate::game) fn cancel_cast(engine: &mut MagicEngine) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let (InFlightSubject::Cast(card) | InFlightSubject::CastBack(card)) = cursor.subject else {
        return None;
    };
    let player = cursor.decision_player;
    let parent = draw_cast::cast_context(engine, card, player)
        .filter(|_| draw_cast::chooses_face(engine))?;
    let meta = cursor.meta;
    let mut evaluation = cursor.evaluation.clone()?;
    let Some(EvaluationRequest::DrawCast(request)) = evaluation.requests.front_mut() else {
        return None;
    };
    request.selected = None;
    // Discard the abandoned cast's uncommitted choices and retain the
    // resolving transaction. The refreshed offer advances its decision fence.
    let mut offer = match InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        parent,
        player,
        Vec::new(),
    ) {
        Ok(offer) => offer,
        Err(error) => return Some(crate::game::command::faulted(error)),
    };
    offer.decision_revision = cursor.decision_revision;
    offer.evaluation = Some(evaluation.clone());
    offer.refresh_hash();
    let before = engine.in_flight.replace(offer);
    let outcome = run(engine, meta, parent, evaluation, None);
    if outcome.refused() {
        engine.in_flight = before;
    }
    Some(outcome)
}

pub(super) fn stage_exile(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &DrawCastInstruction,
) -> Result<Step, EngineFault> {
    let moves =
        crate::game::library_top_exile::top_exile_moves(view, request.player, request.count)?;
    stage_moves(view, object, evaluation, cause, request, moves)
}

fn stage_moves(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &DrawCastInstruction,
    moves: Vec<crate::state::ZoneChangeRequest>,
) -> Result<Step, EngineFault> {
    let exile = view.location(ZoneKind::Exile, None);
    let origins = moves
        .iter()
        .map(|movement| movement.object)
        .collect::<Vec<_>>();
    let mut prefix = resolution_prefix(view, object);
    if view.active_flow().priority != PriorityState::Unavailable {
        prefix.before.push(MagicEventKind::PriorityChanged {
            game: view.state.active_game_id(),
            flow: view.active_flow_id(),
            before: view.active_flow().priority.clone(),
            after: PriorityState::Unavailable,
        });
    }
    if !moves.is_empty() {
        prefix.zone_change_batches.push(moves);
    }
    let (state, mut initial, mut events) = super::stage(view, object, cause, prefix)?;
    let mut request = request.clone();
    request.exile_play = Some(ExilePlayStage::PlayArrivals);
    request.drawn = crate::game::zone_move::committed_arrivals(&events, &origins, exile)
        .map(|(_, arrival)| arrival.object.id)
        .collect();
    *evaluation
        .requests
        .front_mut()
        .ok_or(EngineFault::InvalidInFlightCursor)? = EvaluationRequest::DrawCast(request.clone());
    let mut staged = view.clone();
    staged.state = state;
    if !request.drawn.is_empty() {
        let before = stack_choices(&staged, object)?.clone();
        if !before.ordered_objects.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut after = before.clone();
        after.ordered_objects = request
            .drawn
            .iter()
            .copied()
            .map(ObjectReference::Live)
            .collect();
        let (state, receipt, recorded) = super::stage_prepared(
            &staged,
            object,
            events
                .last()
                .map_or(cause, |event| CauseRef::Event(event.sequence)),
            crate::game::command::BoundaryPlan {
                before: vec![MagicEventKind::StackChoicesChanged {
                    object,
                    before: Box::new(before),
                    after: Box::new(after),
                }],
                ..Default::default()
            },
        )?;
        staged.state = state;
        initial.mutations.extend(receipt.mutations);
        events.extend(recorded);
    }
    let mut result = draw_cast::step(&staged, object, evaluation, cause, &request)?;
    initial.mutations.extend(result.initial.mutations);
    initial
        .mana_activations
        .extend(result.initial.mana_activations);
    events.extend(result.events);
    result.initial = initial;
    result.events = events;
    Ok(result)
}

fn stack_choices(engine: &MagicEngine, object: ObjectId) -> Result<&StackChoices, EngineFault> {
    match &engine
        .state
        .active_object(object)
        .ok_or(EngineFault::StackObject)?
        .role
    {
        ObjectRole::Spell(spell) => Ok(&spell.choices),
        ObjectRole::StackAbility(ability) => Ok(&ability.choices),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::Emblem { .. }
        | ObjectRole::InherentAbility(_) => Err(EngineFault::StackObject),
    }
}

#[cfg(test)]
pub(in crate::game) fn assert_redirected_arrival(view: &MagicEngine, unrelated: ObjectId) {
    use crate::game::in_flight::InFlightStage;
    let parent = *view.stack_objects().last().expect("room ability");
    let query = view.rules_query();
    let context = super::context::Context::load(query, parent).unwrap();
    let mut evaluation = context.new_evaluation(query).unwrap();
    let chunk = context
        .resume(query, parent, &mut evaluation, 16384)
        .unwrap();
    evaluation.requests = draw_cast::evaluated_requests(&chunk.effects).unwrap();
    let Some(EvaluationRequest::DrawCast(request)) = evaluation.requests.front().cloned() else {
        panic!("expected the room's evaluated exile request");
    };
    let exile = view.location(ZoneKind::Exile, None);
    let mut moves =
        crate::game::library_top_exile::top_exile_moves(view, request.player, request.count)
            .unwrap();
    assert_eq!(moves.len(), 2);
    // The move planner sees the replacement's destination. Use real staged
    // zone events to verify the receipt rather than supplying an exile ID.
    let graveyard = view.location(ZoneKind::Graveyard, Some(request.player));
    let crate::state::ZoneDestination::Move { location, .. } = &mut moves[0].destination else {
        panic!("expected a movement request");
    };
    *location = graveyard;
    let step = stage_moves(
        view,
        parent,
        &mut evaluation,
        CauseRef::Command(vizier_core::ClientCommandId(104)),
        &request,
        moves,
    )
    .unwrap();
    let Some((player, InFlightStage::ObjectChoice { candidates, chosen })) = step.decision else {
        panic!("expected one remaining exile play");
    };
    let [card] = candidates.as_slice() else {
        panic!("expected only the actual exile arrival");
    };
    assert_eq!(player, request.player);
    assert!(chosen.is_empty());
    assert_ne!(*card, unrelated);
    assert_eq!(step.state.active_object(*card).unwrap().location, exile);
    let mut staged = view.clone();
    staged.state = step.state;
    assert_eq!(
        stack_choices(&staged, parent).unwrap().ordered_objects,
        [ObjectReference::Live(*card)]
    );
    assert_eq!(
        staged.objects_in(graveyard).len(),
        view.objects_in(graveyard).len() + 1
    );
}

/// Only the verified resolving producer can publish these exile incarnations.
pub(in crate::game) fn public_receipt(
    engine: &MagicEngine,
    parent: ObjectId,
    program: vizier_content_magic::ProgramId,
    choices: &StackChoices,
) -> bool {
    engine.active_flow().stack.live_resolving() == Some(parent)
        && receipt_matches_program(engine, program, choices)
}

fn receipt_matches_program(
    engine: &MagicEngine,
    program: vizier_content_magic::ProgramId,
    choices: &StackChoices,
) -> bool {
    let Some(bound) = receipt_bound(&engine.pack, program) else {
        return false;
    };
    let query = engine.rules_query();
    let exile = engine.location(ZoneKind::Exile, None);
    let mut seen = std::collections::BTreeSet::new();
    choices.ordered_objects.len() <= usize::from(bound)
        && choices.ordered_objects.iter().all(|reference| {
            seen.insert(reference)
                && query
                    .reference_object(reference)
                    .is_some_and(|row| row.location == exile)
        })
}

pub(in crate::game) fn receipt_bound(
    pack: &crate::CardPack,
    program: vizier_content_magic::ProgramId,
) -> Option<u16> {
    let (program, _) = pack.verified_program(program)?;
    match vizier_rules::top_exile_play(program)? {
        vizier_rules::TopExilePlay::DuringResolution { count } => Some(count),
        vizier_rules::TopExilePlay::Timed { .. }
        | vizier_rules::TopExilePlay::FreerunningTimed { .. } => None,
    }
}

/// A recipient root can account for the spells that an offer cast, which
/// are on the stack above the resolving object.
pub(in crate::game) fn proves_offered_casts(
    engine: &MagicEngine,
    parent: ObjectId,
    player: PlayerId,
    above: &[ObjectId],
) -> bool {
    let query = engine.rules_query();
    let Some(program) = query
        .stack_spell(parent)
        .map(|spell| spell.program)
        .or_else(|| engine.stack_ability(parent).map(|ability| ability.program))
    else {
        return false;
    };
    // An offer keeps no receipt. The resolution can put only the spells that
    // its chooser casts above its object (rule 603.3). Offers in a loop over
    // players have a chooser for each pass, and each cast stays on the stack.
    engine
        .pack
        .verified_program(program)
        .is_some_and(|(program, _)| {
            let offers = |operations: &[vizier_rules::Operation]| {
                crate::game::program_action::contains(
                    operations,
                    vizier_rules::ActionKind::OfferPlays,
                )
            };
            let in_passes = program.operations.iter().any(|operation| {
                vizier_rules::choice_prefix::loop_body(operation).is_some_and(offers)
            });
            offers(&program.operations)
                && above.iter().all(|&spell| {
                    query.stack_spell(spell).is_some_and(|spell| {
                        (in_passes || spell.controller == player)
                            && spell.cast_via != crate::state::CastMethod::Copy
                    })
                })
        })
}

/// A recipient root can account for each overlying spell with a different
/// departed exile receipt. Retained observations provide ownership and
/// definition, while each incarnation has its own local physical witness.
pub(in crate::game) fn proves_suspended_casts(
    engine: &MagicEngine,
    parent: ObjectId,
    player: PlayerId,
    above: &[ObjectId],
) -> bool {
    let query = engine.rules_query();
    let Some((program, choices)) = query
        .stack_spell(parent)
        .map(|spell| (spell.program, &spell.choices))
        .or_else(|| {
            engine
                .stack_ability(parent)
                .map(|ability| (ability.program, &ability.choices))
        })
    else {
        return false;
    };
    if !receipt_matches_program(engine, program, choices) {
        return false;
    }
    let mut departed = choices
        .ordered_objects
        .iter()
        .filter(|reference| matches!(reference, ObjectReference::LastKnown(_)))
        .filter_map(|reference| {
            Some((
                query.reference_owner(reference)?,
                query
                    .reference_object(reference)?
                    .representation
                    .card_like()?
                    .card_definition()?,
            ))
        })
        .collect::<Vec<_>>();
    above.iter().all(|&spell| {
        let card = query.owner(spell).zip(query.card_definition(spell));
        if !query.stack_spell(spell).is_some_and(|spell| {
            spell.controller == player && spell.cast_via != crate::state::CastMethod::Copy
        }) {
            return false;
        }
        let Some(index) = departed.iter().position(|&receipt| Some(receipt) == card) else {
            return false;
        };
        departed.swap_remove(index);
        true
    })
}

pub(super) fn remaining(
    engine: &MagicEngine,
    parent: ObjectId,
    count: u16,
) -> Result<Vec<ObjectId>, EngineFault> {
    let exile = engine.location(ZoneKind::Exile, None);
    let choices = &stack_choices(engine, parent)?.ordered_objects;
    if choices.len() > usize::from(count) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(choices
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        })
        .filter(|&card| {
            engine
                .state
                .active_object(card)
                .is_some_and(|row| row.location == exile)
        })
        .collect())
}
pub(in crate::game) fn land_entry_parent(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    card: ObjectId,
) -> Option<ObjectId> {
    let parent = engine.active_flow().stack.live_resolving()?;
    let evaluation = cursor.evaluation.as_ref()?;
    let EvaluationRequest::DrawCast(request) = evaluation.requests.front()? else {
        return None;
    };
    if !draw_cast::plays_lands(request)
        || request.selected != Some(card)
        || request.player != cursor.decision_player
        || !can_play_land(engine, request.player, card, cursor.cast_face)
        || cursor.cast_face.is_some_and(|face| {
            engine
                .card_definition(card)
                .and_then(|id| engine.pack.modal_back_face(id))
                != Some(face)
        })
    {
        return None;
    }
    let rebuilt = draw_cast::rebuild(
        engine,
        parent,
        request.drawn.clone(),
        Some(card),
        request.count,
    )
    .ok()?;
    super::same_read(engine, &rebuilt, evaluation).then_some(parent)
}

fn play_land(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    parent: ObjectId,
    card: ObjectId,
    face: Option<FaceDefId>,
) -> MagicOutcome {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::DrawCast(request)) = evaluation.requests.front_mut() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(choices) =
        crate::game::land_entry_values::choices(engine, card, face, request.player, &[])
    else {
        return crate::game::command::faulted(EngineFault::AbilityDefinition);
    };
    if choices.is_empty() {
        return finish_land(engine, meta, parent, card, face, Vec::new(), None);
    }
    request.selected = Some(card);
    let mut entry = match InFlightAction::for_land_entry_values(
        &engine.state,
        cursor.meta,
        request.player,
        card,
        face,
    ) {
        Ok(entry) => entry,
        Err(error) => return crate::game::command::faulted(error),
    };
    entry.evaluation = Some(evaluation);
    entry.refresh_hash();
    crate::game::entry_values::advance(engine, meta, entry, Vec::new(), &choices)
}

pub(in crate::game) fn finish_land(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    parent: ObjectId,
    card: ObjectId,
    face: Option<FaceDefId>,
    designations: Vec<DesignationState>,
    copy: Option<&crate::state::CopyState>,
) -> MagicOutcome {
    let outcome = (|| {
        let mut evaluation = engine
            .in_flight
            .as_ref()
            .and_then(|cursor| cursor.evaluation.clone())
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let Some(EvaluationRequest::DrawCast(request)) = evaluation.requests.front_mut() else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if !draw_cast::plays_lands(request) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let land = crate::game::entry_operations::land_entry(
            engine,
            CauseRef::Command(meta.command_id),
            parent,
            &LandPlay {
                card,
                player: request.player,
                face,
                designations: &designations,
                copy,
            },
            &[],
        )?;
        let prefix = match land {
            Some(land) => {
                let mut mutations = land.operations;
                mutations.push(InitialMutation::Events(land.entry));
                Prefix::FinishInitial(InitialPlan {
                    lifelink: Vec::new(),
                    mutations,
                    mana_activations: Vec::new(),
                })
            }
            None => Prefix::FinishRequest(crate::game::command::BoundaryPlan {
                after: crate::game::land_play_permission::entry_events(
                    engine,
                    request.player,
                    card,
                    face,
                    designations,
                    copy,
                )?
                .ok_or(EngineFault::ZoneChange)?,
                ..Default::default()
            }),
        };
        if request.offer.is_some() {
            draw_cast::take_play(engine, &mut evaluation, card)?;
        } else {
            request.selected = None;
            request.drawn.retain(|&id| id != card);
        }
        let before = engine.in_flight.clone();
        if let Some(cursor) = engine.in_flight.as_mut() {
            cursor.subject = InFlightSubject::ResolutionAbility(parent);
            cursor.evaluation = Some(evaluation.clone());
            cursor.refresh_hash();
        }
        let outcome = run(engine, meta, parent, evaluation, Some(prefix));
        if outcome.refused() {
            engine.in_flight = before;
        }
        Ok(outcome)
    })();
    outcome.unwrap_or_else(crate::game::command::faulted)
}
