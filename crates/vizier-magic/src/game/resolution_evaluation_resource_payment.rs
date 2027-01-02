//! Discard and sacrifice choices use the normal zone-change boundary.
use super::{Step, stage_prepared};
use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, ObjectGroupChoiceSpec, ObjectGroupSelection,
};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, MagicEventKind, ObjectReference, ProgramEvaluation,
    ResourcePaymentInstruction as Request, TargetRef, ZoneKind,
};
use vizier_core::ObjectId;
use vizier_rules::ResourcePaymentKind as Kind;

#[path = "resolution_evaluation_resource_distinct.rs"]
mod distinct;

pub(super) const fn chooses_distinct_types(request: Request) -> bool {
    matches!(request.resource, Kind::SacrificeArtifactCreatureAndLand)
}

pub(super) fn validate_instruction(
    view: &MagicEngine,
    request: Request,
) -> Result<(), EngineFault> {
    if !request
        .resource
        .allows_terms(request.life_loss, request.optional)
        || !view.active_game().players.contains_key(&request.player)
    {
        Err(EngineFault::InvalidInFlightCursor)
    } else {
        Ok(())
    }
}
pub(super) fn pending(view: &MagicEngine) -> bool {
    pending_kind(view).is_some()
}

pub(in crate::game) fn pending_kind(view: &MagicEngine) -> Option<Kind> {
    view.in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|eval| eval.requests.front())
        .and_then(|request| {
            if let EvaluationRequest::ResourcePayment(request) = request {
                Some(request.resource)
            } else {
                None
            }
        })
}
pub(in crate::game) fn choice(
    view: &MagicEngine,
    object: ObjectId,
    request: Request,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    choice_with_history(view, object, request, current_prior(view, object, request))
}

pub(in crate::game) fn choice_with_history(
    view: &MagicEngine,
    object: ObjectId,
    request: Request,
    prior: &[ObjectGroupSelection],
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    validate_instruction(view, request)?;
    if chooses_distinct_types(request) {
        return distinct::selection(view, object, request.player, prior).map(|choice| choice.offer);
    }
    if !prior.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut candidates = if request.resource == Kind::DiscardCard {
        view.objects_in(view.location(ZoneKind::Hand, Some(request.player)))
            .to_vec()
    } else {
        view.objects_in(view.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|id| {
                let query = view.rules_query();
                let names: &[&str] = match request.resource {
                    Kind::SacrificeArtifact => &["Artifact"],
                    Kind::SacrificeCreature => &["Creature"],
                    Kind::SacrificeLand => &["Land"],
                    Kind::SacrificeArtifactCreatureOrLand => &["Artifact", "Creature", "Land"],
                    Kind::DiscardCard | Kind::SacrificeArtifactCreatureAndLand => &[],
                };
                let types = names
                    .iter()
                    .filter_map(|name| view.pack.catalog().registries.card_types.id_for(name))
                    .collect();
                let predicate = vizier_content_magic::TargetPredicate::PermanentTypes(types);
                query.controller(*id) == Some(request.player)
                    && crate::game::forbidden_change::can_sacrifice(query, *id)
                    && crate::game::query::predicate_matches(
                        query,
                        &predicate,
                        request.player,
                        None,
                        &TargetRef::Object(*id),
                    )
            })
            .collect()
    };
    candidates.sort_unstable();
    let maximum = u32::from(!candidates.is_empty());
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: if request.optional { 0 } else { maximum },
        maximum,
        ordered: false,
        candidates,
    })
}

fn current_prior(
    view: &MagicEngine,
    object: ObjectId,
    request: Request,
) -> &[ObjectGroupSelection] {
    view.in_flight
        .as_ref()
        .filter(|cursor| {
            cursor.subject.object_opt() == Some(object)
                && matches!(
                    cursor.evaluation.as_ref().and_then(|e| e.requests.front()),
                    Some(EvaluationRequest::ResourcePayment(current)) if *current == request
                )
        })
        .map_or(&[], |cursor| &cursor.object_group_selections)
}
pub(super) fn validate(
    view: &MagicEngine,
    cursor: &InFlightAction,
    request: Request,
) -> Result<(), EngineFault> {
    let expected = choice_with_history(
        view,
        cursor.subject.object(),
        request,
        &cursor.object_group_selections,
    )?;
    if cursor.decision_player != request.player
        || !super::object_group::matches_stage(&cursor.stage, &expected)
    {
        Err(EngineFault::InvalidInFlightChoices)
    } else {
        Ok(())
    }
}
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: Request,
) -> Result<Step, EngineFault> {
    let offer = view
        .rules_query()
        .player_is_playing(request.player)
        .then(|| choice(view, object, request))
        .transpose()?;
    let (plan, decision) = if let Some(offer) = offer.filter(|offer| !offer.candidates.is_empty()) {
        (
            super::resolution_prefix(view, object),
            Some((
                request.player,
                InFlightStage::ObjectGroupChoice {
                    source: offer.source,
                    kind: offer.kind,
                    minimum: offer.minimum,
                    maximum: offer.maximum,
                    ordered: offer.ordered,
                    candidates: offer.candidates,
                },
            )),
        )
    } else {
        (apply_answer(view, object, evaluation, &[])?, None)
    };
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}
pub(super) fn apply_answer(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::ResourcePayment(request)) = evaluation.requests.front().cloned()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    validate_instruction(view, request)?;
    if !view.rules_query().player_is_playing(request.player) {
        if !selected.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        evaluation.requests.pop_front();
        return Ok(BoundaryPlan::default());
    }
    let grouped;
    let selected = if chooses_distinct_types(request) {
        let distinct::Selection {
            offer,
            mut chosen,
            total,
        } = distinct::selection(
            view,
            object,
            request.player,
            current_prior(view, object, request),
        )?;
        if selected.len() != offer.minimum as usize
            || selected.iter().any(|id| !offer.candidates.contains(id))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        chosen.extend_from_slice(selected);
        if chosen.len() < total {
            return Ok(super::resolution_prefix(view, object));
        }
        grouped = chosen;
        grouped.as_slice()
    } else {
        selected
    };
    let mut plan = BoundaryPlan::default();
    if selected.is_empty() && request.optional && request.life_loss > 0 {
        let before = view
            .player(request.player)
            .ok_or(EngineFault::InvalidInFlightCursor)?
            .life;
        let after = before
            .checked_sub(crate::state::GameInt::from(request.life_loss))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        plan.after.push(MagicEventKind::LifeChanged {
            game: view.state.active_game_id(),
            player: request.player,
            before,
            after,
        });
    }
    let mut moves = Vec::new();
    for object in selected {
        let movement = if request.resource == Kind::DiscardCard {
            crate::game::discard_replacement::request(
                view.rules_query(),
                &ObjectReference::Live(*object),
            )?
        } else {
            let owner = view
                .rules_query()
                .owner(*object)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            let mut movement = crate::game::zone_move::plan(
                view.rules_query(),
                &TargetRef::Object(*object),
                view.location(ZoneKind::Graveyard, Some(owner)),
                request.player,
            )?;
            if let Some(movement) = &mut movement {
                movement.reason = crate::state::ZoneMoveReason::Sacrifice;
            }
            movement
        };
        moves.push(movement.ok_or(EngineFault::InvalidInFlightChoices)?);
    }
    if !moves.is_empty() {
        plan.zone_change_batches.push(moves);
    }
    evaluation.requests.pop_front();
    Ok(plan)
}

#[path = "resolution_evaluation_resource_replay.rs"]
pub(in crate::game) mod replay;
pub(super) use replay::refresh_departed_players;
pub(in crate::game) use replay::{ordinal, rebuild};

pub(in crate::game) mod draw_cast {
    // Actual drawn incarnations are revealed, then offered to ordinary free casting.
    use crate::game::command::faulted;
    use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
    use crate::game::resolution_evaluation::{Prefix, Step, run, stage_prepared};
    use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
    use crate::state::{
        CauseRef, CommittedEvent, DrawCastInstruction, EvaluationRequest, ExilePlayStage,
        MagicEventKind, ProgramEvaluation, ZoneKind,
    };
    use vizier_core::{ObjectId, PlayerId};

    /// Add the cards that one step of the draw gave. An instruction that draws
    /// one card at a time (rule 121.2) keeps its other draws before the offer.
    pub(in crate::game) fn record_drawn(
        evaluation: &mut ProgramEvaluation,
        events: &[CommittedEvent],
        player: PlayerId,
    ) -> Result<(), EngineFault> {
        let request = offer_of(evaluation)
            .filter(|request| request.player == player)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let drawn = events
            .iter()
            .filter_map(|event| match &event.kind {
                MagicEventKind::CardsDrawn {
                    player: recipient,
                    cards,
                    ..
                } if *recipient == player => Some(cards),
                _ => None,
            })
            .flat_map(|cards| &cards.transitions)
            .flat_map(|transition| &transition.successors)
            .map(|card| card.object.id);
        request.drawn.extend(drawn);
        if request.drawn.len() > usize::from(request.count) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        Ok(())
    }

    /// The offer that waits behind the draw of the same instruction.
    fn offer_of(evaluation: &mut ProgramEvaluation) -> Option<&mut DrawCastInstruction> {
        evaluation.requests.iter_mut().find_map(|request| {
            if let EvaluationRequest::DrawCast(request) = request {
                Some(request)
            } else {
                None
            }
        })
    }

    /// Name again the cards that this instruction drew before it asked about
    /// its next draw. The history of the turn names each drawn card, and the
    /// resolution began after the draws up to its floor.
    pub(in crate::game) fn restore_drawn(
        engine: &MagicEngine,
        evaluation: &mut ProgramEvaluation,
        player: PlayerId,
    ) -> Result<(), EngineFault> {
        let Some(request) = offer_of(evaluation) else {
            return Ok(());
        };
        let floor = engine
            .active_flow()
            .stack
            .resolving_draw_floor
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let mut drawn: Vec<_> =
            crate::game::turn_history::drawn_this_turn(engine.rules_query(), player)
                .filter(|(ordinal, _)| *ordinal > floor)
                .collect();
        drawn.sort_unstable();
        request.drawn = drawn.into_iter().map(|(_, card)| card).collect();
        if request.player != player || request.drawn.len() > usize::from(request.count) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(())
    }

    pub(in crate::game) fn instruction(engine: &MagicEngine) -> Option<&DrawCastInstruction> {
        match engine
            .in_flight
            .as_ref()?
            .evaluation
            .as_ref()?
            .requests
            .front()?
        {
            EvaluationRequest::DrawCast(request) => Some(request),
            _ => None,
        }
    }

    pub(in crate::game) fn validate_instruction(
        engine: &MagicEngine,
        request: &DrawCastInstruction,
    ) -> Result<(), EngineFault> {
        if (request.exile_play.is_some() && request.copy.is_some())
            || (request.offer.is_some() && (request.exile_play.is_some() || request.copy.is_some()))
            || (request.exile_play == Some(ExilePlayStage::ExileTop) && !request.drawn.is_empty())
            || request.count == 0
            || request.count > vizier_rules::MAXIMUM_OFFERED_PLAYS
            || !engine.active_game().players.contains_key(&request.player)
            // An offer can hold more cards than it gives plays.
            || request.drawn.len()
                > usize::from(if request.offer.is_some() {
                    vizier_rules::MAXIMUM_OFFERED_PLAYS
                } else {
                    request.count
                })
            || request
                .drawn
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != request.drawn.len()
            || request
                .selected
                .is_some_and(|id| !request.drawn.contains(&id))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(())
    }

    pub(in crate::game) fn cast_context(
        engine: &MagicEngine,
        card: ObjectId,
        player: PlayerId,
    ) -> Option<ObjectId> {
        let request = instruction(engine)?;
        let object = engine.active_flow().stack.live_resolving()?;
        (request.player == player
            && request.selected == Some(card)
            && offered_at(engine, request, card))
        .then_some(object)
    }

    /// Whether the card is still where the instruction can offer it. An offer
    /// of a set takes a card from any zone that a card can be cast or played
    /// from. A card that moved is another object (rule 400.7).
    pub(in crate::game) fn offered_at(
        engine: &MagicEngine,
        request: &DrawCastInstruction,
        card: ObjectId,
    ) -> bool {
        let Some(row) = engine.state.active_object(card) else {
            return false;
        };
        if request.offer.as_ref().is_some_and(|offer| {
            offer.terms.terms.graveyard == vizier_rules::SpellGraveyard::ExileOwnedInstantOrSorcery
        }) {
            return row.location == engine.location(ZoneKind::Graveyard, Some(request.player))
                && engine.owner(card) == Some(request.player);
        }
        if request.offer.is_some() {
            row.location != engine.location(ZoneKind::Stack, None)
                && row.location != engine.location(ZoneKind::Battlefield, None)
        } else if request.copy.is_some() || request.exile_play.is_some() {
            row.location == engine.location(ZoneKind::Exile, None)
        } else {
            row.location == engine.location(ZoneKind::Hand, Some(request.player))
        }
    }
    fn candidates(engine: &MagicEngine, request: &DrawCastInstruction) -> Vec<ObjectId> {
        request
            .drawn
            .iter()
            .copied()
            .filter(|card| {
                if !offered_at(engine, request, *card) {
                    return false;
                }
                if request.exile_play.is_some() || request.offer.is_some() {
                    return super::super::exile_play::faces::can_play(
                        engine,
                        request.player,
                        *card,
                    );
                }
                let Some(definition) = engine.card_definition(*card) else {
                    return false;
                };
                if engine.pack.is_land(definition)
                    || !engine.card_casting_restrictions_allow(request.player, definition, None)
                    || engine.original_expansion_action_allowed(definition).ok() != Some(true)
                {
                    return false;
                }
                let mut prospective = engine.clone();
                if let Some(cursor) = prospective.in_flight.as_mut()
                    && let Some(EvaluationRequest::DrawCast(next)) = cursor
                        .evaluation
                        .as_mut()
                        .and_then(|evaluation| evaluation.requests.front_mut())
                {
                    next.selected = Some(*card);
                }
                crate::game::delayed_free_cast::cast_has_completion(
                    &prospective,
                    *card,
                    request.player,
                )
            })
            .collect()
    }

    pub(in crate::game) fn current_candidates(
        engine: &MagicEngine,
        object: ObjectId,
    ) -> Option<Vec<ObjectId>> {
        if engine.active_flow().stack.live_resolving() != Some(object) {
            return None;
        }
        let request = instruction(engine)?;
        Some(candidates(engine, request))
    }

    /// Whether the offer cannot be declined now: the player must cast a card
    /// and can cast one (rules 601.3 and 608.2g). One visit of each card.
    pub(in crate::game) fn must_cast(engine: &MagicEngine) -> bool {
        instruction(engine).is_some_and(|request| {
            request
                .offer
                .as_ref()
                .is_some_and(|offer| offer.terms.mandatory)
                && candidates(engine, request).into_iter().any(|card| {
                    super::super::exile_play::faces::can_cast_from_pool(
                        engine,
                        request.player,
                        card,
                    )
                })
        })
    }

    pub(in crate::game) fn validate(
        engine: &MagicEngine,
        cursor: &InFlightAction,
        request: &DrawCastInstruction,
    ) -> Result<(), EngineFault> {
        validate_instruction(engine, request)?;
        let resolving = engine
            .active_flow()
            .stack
            .live_resolving()
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        if let InFlightSubject::PlayLand(card) = cursor.subject {
            return super::super::exile_play::land_entry_parent(engine, cursor, card)
                .map(|_| ())
                .ok_or(EngineFault::InvalidInFlightChoices);
        }
        if request.exile_play.is_some() {
            let rebuilt = rebuild(
                engine,
                resolving,
                request.drawn.clone(),
                request.selected,
                request.count,
            )?;
            if cursor.evaluation.as_ref() != Some(&rebuilt) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        crate::game::resolution_evaluation::copy_card::validate(engine, resolving, request)?;
        if matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        ) {
            if cast_context(engine, cursor.subject.object(), request.player).is_none()
                || request.offer.as_ref().is_some_and(|offer| {
                    offer.face.name_cast_this_turn
                        && !super::super::exile_play::faces::selected_name_was_cast(engine, cursor)
                })
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            return Ok(());
        }
        let InFlightStage::ObjectChoice {
            candidates: offered,
            chosen,
        } = &cursor.stage
        else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if cursor.decision_player != request.player
            || request.selected.is_some()
            || !chosen.is_empty()
            || *offered != candidates(engine, request)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }

    pub(in crate::game::resolution_evaluation) fn step(
        view: &MagicEngine,
        object: ObjectId,
        evaluation: &mut ProgramEvaluation,
        cause: CauseRef,
        request: &DrawCastInstruction,
    ) -> Result<Step, EngineFault> {
        if request.exile_play == Some(ExilePlayStage::ExileTop) {
            return super::super::exile_play::stage_exile(view, object, evaluation, cause, request);
        }
        let remaining;
        let request = if request.exile_play.is_some() {
            let mut updated = request.clone();
            updated.drawn = super::super::exile_play::remaining(view, object, request.count)?;
            *evaluation
                .requests
                .front_mut()
                .ok_or(EngineFault::InvalidInFlightCursor)? =
                EvaluationRequest::DrawCast(updated.clone());
            remaining = updated;
            &remaining
        } else if request.offer.is_some() {
            // The offered cards that a play can still take.
            let mut updated = request.clone();
            updated
                .drawn
                .retain(|&card| offered_at(view, request, card));
            *evaluation
                .requests
                .front_mut()
                .ok_or(EngineFault::InvalidInFlightCursor)? =
                EvaluationRequest::DrawCast(updated.clone());
            remaining = updated;
            &remaining
        } else {
            request
        };
        if let Some(offer) = &request.offer
            && offer.terms.copies > 0
            && !request.drawn.iter().all(|&card| {
                crate::game::resolution_evaluation::copy_card::is_card_copy(view, card)
            })
        {
            return offer_of_copies(view, object, evaluation, cause, request, offer.terms.copies);
        }
        if request.copy.is_some() && request.drawn.is_empty() {
            return crate::game::resolution_evaluation::copy_card::step(
                view, object, evaluation, cause, request,
            );
        }
        validate_instruction(view, request)?;
        let (state, initial, events) = stage_prepared(
            view,
            object,
            cause,
            crate::game::resolution_evaluation::resolution_prefix(view, object),
        )?;
        // The normal casting cost planner needs the retained typed request to see
        // the permission while probing candidates on the speculative draw result.
        // It reads the permission of the resolving object, so an offer that comes
        // first needs the state in which that object resolves.
        let mut prospective = view.clone();
        prospective.state = state.clone();
        let meta = view.in_flight.as_ref().map_or(
            MagicCommandMeta {
                match_id: view.match_id(),
                actor: vizier_core::ActorId(0),
                command_id: vizier_core::ClientCommandId(0),
                player: request.player,
                base_revision: view.state.revision,
                origin: crate::CommandOrigin::Player,
            },
            |cursor| cursor.meta,
        );
        let mut cursor = InFlightAction::for_resolution_object_choice(
            &prospective.state,
            meta,
            object,
            request.player,
            request.drawn.clone(),
        )?;
        cursor.evaluation = Some(evaluation.clone());
        prospective.in_flight = Some(cursor);
        let offered = candidates(&prospective, request);
        let private = super::super::exile_play::private_offer(view, request);
        let (mut state, mut initial, mut events) = (state, initial, events);
        if offered.is_empty() && !private {
            let retired = uncast_copies(&prospective, request, None);
            if !retired.is_empty() {
                let (retired_state, plan, recorded) = stage_prepared(
                    &prospective,
                    object,
                    cause,
                    crate::game::command::BoundaryPlan {
                        zone_change_batches: vec![retired],
                        ..Default::default()
                    },
                )?;
                state = retired_state;
                initial.mutations.extend(plan.mutations);
                initial.mana_activations.extend(plan.mana_activations);
                events.extend(recorded);
            }
        }
        let decision = if offered.is_empty() && !private {
            evaluation.requests.pop_front();
            None
        } else {
            Some((
                request.player,
                InFlightStage::ObjectChoice {
                    candidates: offered,
                    chosen: Vec::new(),
                },
            ))
        };
        Ok(Step {
            state,
            initial,
            events,
            decision,
            pending: None,
            complete: false,
            work_required: None,
        })
    }

    /// Make the copies of an offer and then ask (rules 608.2g and 707.12).
    fn offer_of_copies(
        view: &MagicEngine,
        object: ObjectId,
        evaluation: &mut ProgramEvaluation,
        cause: CauseRef,
        request: &DrawCastInstruction,
        times: u8,
    ) -> Result<Step, EngineFault> {
        let made = crate::game::resolution_evaluation::copy_card::offer_copies(
            view,
            object,
            cause,
            request.player,
            &request.drawn,
            times,
        )?;
        let mut request = request.clone();
        request.drawn = made.objects;
        *evaluation
            .requests
            .front_mut()
            .ok_or(EngineFault::InvalidInFlightCursor)? =
            EvaluationRequest::DrawCast(request.clone());
        let mut staged = view.clone();
        staged.state = made.state;
        let mut result = step(&staged, object, evaluation, cause, &request)?;
        let mut initial = made.initial;
        initial.mutations.extend(result.initial.mutations);
        initial
            .mana_activations
            .extend(result.initial.mana_activations);
        let mut events = made.events;
        events.extend(result.events);
        result.initial = initial;
        result.events = events;
        Ok(result)
    }

    /// The copies of an offer that no play took. They cease to exist when the
    /// offer ends (rule 704.5e). One visit of each.
    pub(in crate::game::resolution_evaluation) fn uncast_copies(
        engine: &MagicEngine,
        request: &DrawCastInstruction,
        played: Option<ObjectId>,
    ) -> Vec<crate::state::ZoneChangeRequest> {
        // The exiled card of a combat-damage trigger is copied by the same
        // rule, and its copy ends with the offer too.
        let offered = request
            .offer
            .as_ref()
            .is_some_and(|offer| offer.terms.copies > 0);
        if !offered && request.copy.is_none() {
            return Vec::new();
        }
        request
            .drawn
            .iter()
            .copied()
            .filter(|&card| {
                Some(card) != played
                    && (!offered || offered_at(engine, request, card))
                    && crate::game::resolution_evaluation::copy_card::is_card_copy(engine, card)
            })
            .map(crate::state::ZoneChangeRequest::retire)
            .collect()
    }

    pub(in crate::game) fn finish(
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        object: ObjectId,
        selected: Option<ObjectId>,
    ) -> MagicOutcome {
        if let Some(card) = selected {
            if !current_candidates(engine, object).is_some_and(|offered| offered.contains(&card)) {
                return crate::game::command::rejected(
                    crate::CommandRejection::IllegalObjectDecision,
                );
            }
            if chooses_face(engine) {
                return super::super::exile_play::faces::choose_card(engine, meta, object, card);
            }
            return begin_selected_cast(engine, meta, card, CastFace::Front);
        }
        let Some(mut evaluation) = engine
            .in_flight
            .as_ref()
            .and_then(|cursor| cursor.evaluation.clone())
        else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        let retired = instruction(engine)
            .map(|request| uncast_copies(engine, request, None))
            .unwrap_or_default();
        evaluation.requests.pop_front();
        let prefix = (!retired.is_empty()).then(|| {
            Prefix::FinishRequest(crate::game::command::BoundaryPlan {
                zone_change_batches: vec![retired],
                ..Default::default()
            })
        });
        run(engine, meta, object, evaluation, prefix)
    }

    #[derive(Clone, Copy)]
    pub(in crate::game::resolution_evaluation) enum CastFace {
        Front,
        ModalBack,
        Adventure,
        Split(vizier_content_magic::FaceDefId),
    }

    impl CastFace {
        pub(in crate::game::resolution_evaluation) fn back(self) -> bool {
            matches!(self, Self::ModalBack)
        }

        pub(in crate::game::resolution_evaluation) fn subject(
            self,
            card: ObjectId,
        ) -> InFlightSubject {
            if self.back() {
                InFlightSubject::CastBack(card)
            } else {
                InFlightSubject::Cast(card)
            }
        }

        pub(in crate::game::resolution_evaluation) fn prepare(
            self,
            cursor: &mut InFlightAction,
            card: ObjectId,
        ) -> Result<crate::state::StackChoices, EngineFault> {
            cursor.subject = self.subject(card);
            let mut choices = crate::state::StackChoices::default();
            match self {
                Self::Adventure => choices.modes.push(crate::state::ModeId(2)),
                Self::Split(face) => cursor.cast_face = Some(face),
                Self::Front | Self::ModalBack => {}
            }
            cursor.begin_payment(choices.clone())?;
            Ok(choices)
        }
    }

    pub(in crate::game::resolution_evaluation) fn begin_selected_cast(
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        card: ObjectId,
        face: CastFace,
    ) -> MagicOutcome {
        let Some(cursor) = engine.in_flight.as_mut() else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        let Some(EvaluationRequest::DrawCast(request)) = cursor
            .evaluation
            .as_mut()
            .and_then(|evaluation| evaluation.requests.front_mut())
        else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        request.selected = Some(card);
        let choices = match face.prepare(cursor, card) {
            Ok(choices) => choices,
            Err(error) => return faulted(error),
        };
        let evaluation = engine
            .in_flight
            .as_ref()
            .and_then(|cursor| cursor.evaluation.clone());
        let outcome = engine.begin_cast_selected_face(
            MagicCommandMeta {
                player: request_player(engine).unwrap_or(meta.player),
                base_revision: engine.state.revision,
                ..meta
            },
            card,
            face.back(),
            choices,
            false,
        );
        if let Some(cursor) = engine.in_flight.as_mut()
            && matches!(
                cursor.subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            )
        {
            cursor.evaluation = evaluation;
            cursor.refresh_hash();
        }
        outcome
    }

    pub(in crate::game) fn request_player(engine: &MagicEngine) -> Option<PlayerId> {
        instruction(engine).map(|request| request.player)
    }

    /// Whether the player pays what an offered spell normally costs.
    pub(in crate::game) fn normal_play(engine: &MagicEngine) -> bool {
        instruction(engine).is_some_and(|request| {
            request.exile_play == Some(ExilePlayStage::PlayArrivals)
                || request
                    .offer
                    .as_ref()
                    .is_some_and(|offer| !offer.terms.terms.free)
        })
    }

    /// Whether the offer casts each card transformed.
    pub(in crate::game) fn casts_transformed(engine: &MagicEngine) -> bool {
        instruction(engine)
            .and_then(|request| request.offer.as_ref())
            .is_some_and(|offer| offer.face.transformed)
    }

    /// Whether the offer can ask again after a play.
    pub(in crate::game) fn repeats(engine: &MagicEngine) -> bool {
        instruction(engine).is_some_and(|request| {
            request.exile_play == Some(ExilePlayStage::PlayArrivals) || request.offer.is_some()
        })
    }

    /// Whether the offer lets the player play a land.
    pub(in crate::game::resolution_evaluation) fn plays_lands(
        request: &DrawCastInstruction,
    ) -> bool {
        request.exile_play == Some(ExilePlayStage::PlayArrivals)
            || request
                .offer
                .as_ref()
                .is_some_and(|offer| offer.terms.lands)
    }

    /// Whether the offer lets the player choose which face of a card to play.
    pub(in crate::game) fn chooses_face(engine: &MagicEngine) -> bool {
        instruction(engine).is_some_and(|request| {
            request.exile_play == Some(ExilePlayStage::PlayArrivals) || request.offer.is_some()
        })
    }

    pub(in crate::game) fn finish_cast(
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        prepared: &crate::game::controlled_play::PreparedCast,
    ) -> Option<MagicOutcome> {
        let request = instruction(engine)?;
        let played = request.selected?;
        let object = engine.active_flow().stack.live_resolving()?;
        let mut evaluation = engine.in_flight.as_ref()?.evaluation.clone()?;
        let mut plan = prepared.plan.clone();
        if let Some(copy) = &request.copy
            && let Err(error) = crate::game::resolution_evaluation::copy_card::convert_after_cast(
                engine, copy, &mut plan,
            )
        {
            return Some(faulted(error));
        }
        if request.exile_play.is_some() {
            let Some(EvaluationRequest::DrawCast(remaining)) = evaluation.requests.front_mut()
            else {
                return Some(faulted(EngineFault::InvalidInFlightCursor));
            };
            remaining.drawn.retain(|&card| card != played);
            remaining.selected = None;
        } else {
            // The last play of an offer of copies ends the other copies.
            if request.count <= 1 {
                let retired = uncast_copies(engine, request, Some(played));
                if !retired.is_empty() {
                    plan.zone_change_batches.push(retired);
                }
            }
            if let Err(error) = take_play(engine, &mut evaluation, played) {
                return Some(faulted(error));
            }
        }
        if let Some(cursor) = engine.in_flight.as_mut() {
            cursor.subject = InFlightSubject::ResolutionAbility(object);
            cursor.evaluation = Some(evaluation.clone());
            cursor.refresh_hash();
        }
        Some(run(
            engine,
            meta,
            object,
            evaluation,
            Some(Prefix::FinishRequest(plan)),
        ))
    }

    /// Count one play of the front offer. The offer stays while it gives
    /// another play (rule 608.2g); every other request is complete.
    pub(in crate::game::resolution_evaluation) fn take_play(
        engine: &MagicEngine,
        evaluation: &mut ProgramEvaluation,
        played: ObjectId,
    ) -> Result<(), EngineFault> {
        let Some(EvaluationRequest::DrawCast(request)) = evaluation.requests.front_mut() else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if let Some(offer) = &request.offer
            && request.count > 1
        {
            request.drawn.retain(|&card| card != played);
            if offer.terms.one_per_owner {
                // The play is not yet applied, so the card still has its owner.
                let query = engine.rules_query();
                let owner = |card| query.owner(card);
                let holder = owner(played).ok_or(EngineFault::InvalidInFlightCursor)?;
                request.drawn.retain(|&card| owner(card) != Some(holder));
                if request.drawn.is_empty() {
                    evaluation.requests.pop_front();
                    return Ok(());
                }
            }
            request.selected = None;
            request.count -= 1;
        } else {
            evaluation.requests.pop_front();
        }
        Ok(())
    }

    pub(in crate::game) fn evaluated_requests(
        effects: &[crate::game::evaluator::ProgramEffect],
    ) -> Option<std::collections::VecDeque<EvaluationRequest>> {
        if let [
            crate::game::evaluator::ProgramEffect::CopyCardCast {
                player,
                target,
                source,
            },
        ] = effects
        {
            return Some(
                [EvaluationRequest::DrawCast(
                    crate::state::DrawCastInstruction {
                        exile_play: None,
                        offer: None,
                        player: *player,
                        count: 1,
                        drawn: Vec::new(),
                        selected: None,
                        copy: Some(crate::state::CopyCastInstruction {
                            target: target.clone(),
                            convert_source: source.clone(),
                        }),
                    },
                )]
                .into(),
            );
        }
        if let [
            crate::game::evaluator::ProgramEffect::OfferPlays {
                player,
                cards,
                plays,
                offer,
            },
        ] = effects
        {
            return Some(
                [EvaluationRequest::DrawCast(
                    crate::state::DrawCastInstruction {
                        copy: None,
                        exile_play: None,
                        offer: Some(offer.clone()),
                        player: *player,
                        count: *plays,
                        drawn: cards.clone(),
                        selected: None,
                    },
                )]
                .into(),
            );
        }
        if let [crate::game::evaluator::ProgramEffect::DrawCast { player, count }] = effects {
            return Some(
                [
                    EvaluationRequest::Draw(crate::state::DrawInstruction {
                        player: *player,
                        count: i64::from(*count),
                        observation: Some(crate::state::DrawObservation::RevealOnly),
                    }),
                    EvaluationRequest::DrawCast(crate::state::DrawCastInstruction {
                        copy: None,
                        exile_play: None,
                        offer: None,
                        player: *player,
                        count: *count,
                        drawn: Vec::new(),
                        selected: None,
                    }),
                ]
                .into(),
            );
        }
        if let [crate::game::evaluator::ProgramEffect::ExileTopAndPlay { player, count }] = effects
        {
            return Some(
                [EvaluationRequest::DrawCast(DrawCastInstruction {
                    copy: None,
                    exile_play: Some(ExilePlayStage::ExileTop),
                    offer: None,
                    player: *player,
                    count: *count,
                    drawn: Vec::new(),
                    selected: None,
                })]
                .into(),
            );
        }
        None
    }

    #[cfg(test)]
    pub(in crate::game) fn assert_draw_cast() {
        use crate::game::test_support;
        mod fixture {
            include!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/mtg/revealed_draw_cast_input.rs"
            ));
        }
        use fixture::{DEVICE, KICKER};
        let pack =
            crate::CardPack::from_compiler_inputs(fixture::inputs(test_support::CARDS)).unwrap();
        for (select, drawn_card) in [
            (false, test_support::BEARS),
            (true, test_support::BEARS),
            (true, test_support::BOLT),
            (true, KICKER),
        ] {
            let (mut engine, _, mut driver, objects, _) = test_support::setup_battlefield_with_pack(
                vizier_core::MatchId([61; 16]),
                pack.clone(),
                &[DEVICE, drawn_card, test_support::FOREST],
                &[],
            );
            test_support::move_to_zone(
                &mut engine,
                objects[1],
                ZoneKind::Library,
                Some(PlayerId(1)),
                crate::state::ObjectRole::ZoneCard,
                900,
            );
            test_support::move_to_zone(
                &mut engine,
                objects[2],
                ZoneKind::Library,
                Some(PlayerId(1)),
                crate::state::ObjectRole::ZoneCard,
                901,
            );
            driver.commit(
                &mut engine,
                PlayerId(1),
                crate::MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source: objects[0],
                        ability_ordinal: 0,
                    },
                },
            );
            driver.pass_holder(&mut engine);
            let outcome = driver.pass_holder(&mut engine);
            let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
                panic!("draw cast offer: {outcome:?}");
            };
            assert_eq!(choice.candidates.len(), 1);
            let card = choice.candidates[0];
            let request = instruction(&engine).unwrap();
            assert!(request.drawn.contains(&card));
            assert_eq!(
                engine.state.active_object(card).unwrap().location,
                engine.location(ZoneKind::Hand, Some(PlayerId(1)))
            );
            if drawn_card == test_support::BEARS {
                assert_draw_cast_views(&engine);
            }
            driver.checkpoint(&engine);
            if drawn_card == test_support::BOLT {
                let outcome = driver.submit(
                    &mut engine,
                    choice.player,
                    choice.choose(card).unwrap(),
                    String::new(),
                );
                let MagicOutcome::Suspended(targets) = outcome else {
                    panic!("drawn spell targets: {outcome:?}");
                };
                assert_draw_cast_cast_phase(&engine);
                driver.checkpoint(&engine);
                driver.commit(
                    &mut engine,
                    targets.player,
                    targets
                        .choose_single(crate::Target::Player(PlayerId(2)))
                        .unwrap(),
                );
            } else if drawn_card == KICKER {
                let outcome = driver.submit(
                    &mut engine,
                    choice.player,
                    choice.choose(card).unwrap(),
                    String::new(),
                );
                let MagicOutcome::SuspendedPayment(payment) = outcome else {
                    panic!("free kicker payment: {outcome:?}");
                };
                assert_draw_cast_cast_phase(&engine);
                assert_eq!(
                    crate::game::resolution_evaluation::validate(
                        &engine,
                        engine.in_flight.as_ref().unwrap()
                    ),
                    Ok(()),
                    "live free kicker evaluation: {:?}",
                    engine.in_flight.as_ref().unwrap().subject
                );
                assert_eq!(
                    engine.validate_in_flight(),
                    Ok(()),
                    "live free kicker cursor"
                );
                driver.checkpoint(&engine);
                driver.commit(
                    &mut engine,
                    payment.player,
                    crate::MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: crate::ManaPaymentChoice::auto_pay(),
                    },
                );
            } else {
                driver.commit(
                    &mut engine,
                    choice.player,
                    if select {
                        choice.choose(card).unwrap()
                    } else {
                        choice.cancel()
                    },
                );
            }
            if select {
                let batch = &engine.batches().last().unwrap().events;
                let complete = batch
                    .iter()
                    .position(|event| {
                        matches!(
                            event.kind,
                            MagicEventKind::StackResolvingChanged { after: None, .. }
                        )
                    })
                    .expect("the parent ability completed");
                assert!(batch[..complete].iter().all(|event| !matches!(
                    event.kind,
                    MagicEventKind::PriorityChanged {
                        after: crate::state::PriorityState::Window { .. },
                        ..
                    }
                )));
                assert_eq!(
                    engine
                        .objects_in(engine.location(ZoneKind::Stack, None))
                        .len(),
                    1,
                    "original ability finishes after announcing drawn spell"
                );
                driver.resolve(&mut engine);
                if drawn_card == test_support::BOLT {
                    assert_eq!(engine.active_game().players[&PlayerId(2)].life, 17.into());
                } else if drawn_card == KICKER {
                    assert_eq!(engine.active_game().players[&PlayerId(1)].life, 21.into());
                } else {
                    assert!(
                        engine
                            .objects_in(engine.location(ZoneKind::Battlefield, None))
                            .iter()
                            .any(|id| engine.card_definition(*id)
                                == engine.pack.id_for_oracle(test_support::BEARS))
                    );
                }
            } else {
                assert!(engine.stack_objects().is_empty());
            }
            assert!(engine.in_flight.is_none());
            driver.checkpoint(&engine);
        }
    }

    /// Reconstruct the public phase from a pinned program and named drawn
    /// incarnations. `plays` is the number of plays that an offer has left.
    pub(in crate::game) fn rebuild(
        engine: &MagicEngine,
        object: ObjectId,
        drawn: Vec<ObjectId>,
        selected: Option<ObjectId>,
        plays: u16,
    ) -> Result<ProgramEvaluation, EngineFault> {
        let context = crate::game::resolution_evaluation::context::Context::load(
            engine.rules_query(),
            object,
        )?;
        let mut evaluation = context.new_evaluation(engine.rules_query())?;
        reach_offer(engine, &context, object, &mut evaluation)?;
        // Reading large zones takes more than one slice of work, as it did
        // when the resolution ran.
        let mut chunk = context.resume(engine.rules_query(), object, &mut evaluation, 16_384)?;
        for _ in 0..1024 {
            let waits = matches!(
                chunk.stop,
                crate::game::evaluator::sequence::Stop::Work { .. }
            );
            if !waits || !chunk.effects.is_empty() {
                break;
            }
            chunk = context.resume(engine.rules_query(), object, &mut evaluation, 16_384)?;
        }
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let mut requests =
            evaluated_requests(&chunk.effects).ok_or(EngineFault::InvalidInFlightCursor)?;
        if matches!(requests.front(), Some(EvaluationRequest::Draw(_))) {
            requests.pop_front();
        }
        let Some(EvaluationRequest::DrawCast(request)) = requests.front_mut() else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if request.exile_play == Some(ExilePlayStage::ExileTop) {
            request.exile_play = Some(ExilePlayStage::PlayArrivals);
            if drawn != super::super::exile_play::remaining(engine, object, request.count)? {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        if request.offer.is_some() {
            // Each card left is one that the instruction names now.
            let named = request
                .drawn
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            let (program, _) = engine
                .pack
                .verified_program(evaluation.program)
                .ok_or(EngineFault::AbilityProgram)?;
            if program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::InspectHand,
                ))
            {
                super::super::selection_prefix::verify_hand_offer(
                    engine, &context, object, program, request, &drawn,
                )?;
            }
            crate::game::resolution_evaluation::copy_card::validate_offer(
                engine, object, request, &drawn, plays,
            )?;
            // A single play of original cards has no earlier use that
            // could have consumed part of its set. In particular, removing
            // an exiled card must not shrink a linked offer in a root.
            let whole_record = request.count == 1
                && request.offer.as_ref().is_some_and(|offer| {
                    matches!(
                        offer.terms.terms.graveyard,
                        vizier_rules::SpellGraveyard::OwnersLibraryBottom
                            | vizier_rules::SpellGraveyard::ExileOwnedInstantOrSorcery
                    )
                });
            if plays == 0
                || plays > request.count
                || (whole_record && drawn.len() != named.len())
                || drawn.iter().any(|&card| {
                    // A copy stands for the card that the instruction names.
                    let card_named =
                        crate::game::resolution_evaluation::copy_card::copied_card(engine, card)
                            .filter(|_| {
                                request
                                    .offer
                                    .as_ref()
                                    .is_some_and(|offer| offer.terms.copies > 0)
                            })
                            .unwrap_or(card);
                    !named.contains(&card_named) || !offered_at(engine, request, card)
                })
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            request.count = plays;
        }
        request.drawn = drawn;
        request.selected = selected;
        validate_instruction(engine, request)?;
        crate::game::resolution_evaluation::copy_card::validate(engine, object, request)?;
        evaluation.requests = requests;
        Ok(evaluation)
    }

    /// An offer can follow other effects (rule 608.2g). They are part of the
    /// state, so the rebuild moves past them.
    fn reach_offer(
        engine: &MagicEngine,
        context: &crate::game::resolution_evaluation::context::Context<'_>,
        object: ObjectId,
        evaluation: &mut ProgramEvaluation,
    ) -> Result<(), EngineFault> {
        let offers = |operation: &vizier_rules::Operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::OfferPlays,
                    ..
                }
            )
        };
        let (program, _) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        if !crate::game::program_action::contains(
            &program.operations,
            vizier_rules::ActionKind::OfferPlays,
        ) {
            return Ok(());
        }
        super::super::staged_prefix::reach(engine, context, object, evaluation, &offers)
    }

    #[cfg(test)]
    fn assert_draw_cast_views(engine: &MagicEngine) {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
            let cursor = crate::recipient::ObservationCursor::new(
                crate::recipient::StreamScope {
                    session: engine.match_id().0,
                    recipient: viewer,
                    rules: engine.pack.ruleset().hash(),
                    content: engine.pack.canonical_hash(),
                    schema: crate::recipient::CURSOR_SCHEMA,
                },
                crate::recipient::Position {
                    sequence: 0,
                    digest: vizier_core::Hash256::ZERO,
                },
            )
            .unwrap();
            let view = engine
                .player_view(&mut projection, cursor, |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                })
                .unwrap_or_else(|error| panic!("draw cast view {viewer:?}: {error:?}"));
            let graph = view.recipient().graph();
            assert!(graph.draw_cast_source.is_some());
            assert!(graph.pending_object_choice.is_some());
            let truth = crate::game::test_support::recipient_truth(engine, graph);
            let mut root = MagicEngine::from_semantic_graph(
                vizier_core::MatchId([91; 16]),
                [92; 32],
                engine.pack.clone(),
                graph,
                &truth,
            )
            .unwrap_or_else(|error| panic!("draw cast root {viewer:?}: {error:?}"));
            let pending = root
                .pending_object_choice_decision()
                .expect("reconstructed object choice");
            let card = pending.candidates[0];
            let meta = MagicCommandMeta {
                player: pending.player,
                ..root.in_flight.as_ref().unwrap().meta
            };
            let outcome = root.submit(meta, pending.choose(card).unwrap());
            assert!(
                outcome.accepted_boundary(),
                "root cast {viewer:?}: {outcome:?}"
            );
            assert_eq!(root.stack_objects().len(), 1);
            for mutation in 0..4 {
                let mut bad = graph.clone();
                match mutation {
                    0 => bad.draw_cast_source.as_mut().unwrap().count = 1025,
                    1 => bad.draw_cast_source.as_mut().unwrap().player = PlayerId(2),
                    2 => {
                        bad.pending_object_choice.as_mut().unwrap().subject =
                            crate::SemanticPendingSubject::Cast(
                                bad.draw_cast_source.as_ref().unwrap().source,
                            );
                    }
                    3 => {
                        let duplicate = bad.draw_cast_source.as_ref().unwrap().drawn[0];
                        bad.draw_cast_source.as_mut().unwrap().drawn.push(duplicate);
                    }
                    _ => unreachable!(),
                }
                assert!(
                    MagicEngine::from_semantic_graph(
                        vizier_core::MatchId([91; 16]),
                        [92; 32],
                        engine.pack.clone(),
                        &bad,
                        &truth
                    )
                    .is_err(),
                    "draw cast mutation {mutation}"
                );
            }
        }
    }

    #[cfg(test)]
    fn assert_draw_cast_cast_phase(engine: &MagicEngine) {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
            let cursor = crate::recipient::ObservationCursor::new(
                crate::recipient::StreamScope {
                    session: engine.match_id().0,
                    recipient: viewer,
                    rules: engine.pack.ruleset().hash(),
                    content: engine.pack.canonical_hash(),
                    schema: crate::recipient::CURSOR_SCHEMA,
                },
                crate::recipient::Position {
                    sequence: 0,
                    digest: vizier_core::Hash256::ZERO,
                },
            )
            .unwrap();
            let view = engine
                .player_view(&mut projection, cursor, |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                })
                .unwrap_or_else(|error| panic!("draw cast phase view {viewer:?}: {error:?}"));
            let graph = view.recipient().graph();
            assert!(graph.draw_cast_source.as_ref().unwrap().selected.is_some());
            if viewer == PlayerId(2) {
                assert!(graph.pending_targets.is_none());
                assert!(graph.pending_payment.is_none());
                assert!(view.view().decision.is_none());
                assert!(view.view().payment.is_none());
                continue;
            }
            let truth = crate::game::test_support::recipient_truth(engine, graph);
            let mut root = MagicEngine::from_semantic_graph(
                vizier_core::MatchId([93; 16]),
                [94; 32],
                engine.pack.clone(),
                graph,
                &truth,
            )
            .unwrap_or_else(|error| panic!("draw cast phase root: {error:?}"));
            let mut meta = root.in_flight.as_ref().unwrap().meta;
            meta.player = root.in_flight.as_ref().unwrap().decision_player;
            let command = if let Some(targets) = root.pending_target_decision() {
                assert!(graph.pending_targets.is_some());
                targets
                    .choose_single(crate::Target::Player(PlayerId(2)))
                    .unwrap()
            } else {
                let payment = root.pending_payment().unwrap();
                assert!(graph.pending_payment.is_some());
                crate::MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                }
            };
            assert_eq!(
                root.in_flight.as_ref().unwrap().validate_fence_in(&root),
                Ok(()),
                "rebuilt phase fence"
            );
            assert_eq!(
                root.in_flight.as_ref().unwrap().decision_player,
                meta.player,
                "rebuilt phase payer"
            );
            let outcome = root.submit(meta, command);
            assert!(
                outcome.accepted_boundary(),
                "draw cast phase root response: {outcome:?}"
            );
            assert_eq!(root.stack_objects().len(), 1);
        }
    }
}

pub(in crate::game) mod venture {
    // Venture uses normal staged mutations and leaves room abilities on the trigger queue.
    use crate::game::command::{BoundaryPlan, faulted, rejected};
    use crate::game::in_flight::{InFlightAction, InFlightStage};
    use crate::game::resolution_evaluation::{Step, stage_prepared};
    use crate::state::dungeon_actions::{self as action, DungeonChoices};
    use crate::state::{CauseRef, EvaluationRequest, ProgramEvaluation, VentureInstruction};
    use crate::{
        CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
        VentureOption,
    };
    use vizier_core::ObjectId;

    pub(in crate::game) fn validate_instruction(
        engine: &MagicEngine,
        request: VentureInstruction,
    ) -> Result<(), EngineFault> {
        action::choices_for(
            &engine.state,
            engine.pack.catalog(),
            request.player,
            request.entrance,
        )
        .map(|_| ())
        .map_err(|_| EngineFault::InvalidInFlightCursor)
    }
    fn options(
        state: &crate::state::MagicState,
        catalog: &vizier_content_magic::DefinitionCatalog,
        request: VentureInstruction,
    ) -> Result<Vec<VentureOption>, EngineFault> {
        Ok(
            match action::choices_for(state, catalog, request.player, request.entrance)
                .map_err(|_| EngineFault::InvalidInFlightChoices)?
            {
                DungeonChoices::Dungeons(cards) => {
                    cards.into_iter().map(VentureOption::Dungeon).collect()
                }
                DungeonChoices::Rooms(rooms) => {
                    rooms.into_iter().map(VentureOption::Room).collect()
                }
            },
        )
    }
    pub(in crate::game) fn validate(
        engine: &MagicEngine,
        cursor: &InFlightAction,
        request: VentureInstruction,
    ) -> Result<(), EngineFault> {
        validate_instruction(engine, request)?;
        let offered = options(&engine.state, engine.pack.catalog(), request)?;
        if cursor.decision_player != request.player
            || offered.is_empty()
            || !matches!(&cursor.stage, InFlightStage::VentureChoice { options } if *options == offered)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        // Bottom-room venture must already have completed the old dungeon before issuing its new choice.
        if engine
            .state
            .active_instance()
            .dungeons
            .get(&request.player)
            .and_then(|progress| progress.visit)
            .is_some_and(|visit| {
                engine
                    .pack
                    .catalog()
                    .dungeons
                    .get(&visit.definition())
                    .is_some_and(|diagram| visit.room() == diagram.bottom())
            })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(())
    }
    pub(in crate::game::resolution_evaluation) fn step(
        view: &MagicEngine,
        object: ObjectId,
        _: &mut ProgramEvaluation,
        cause: CauseRef,
        request: VentureInstruction,
    ) -> Result<Step, EngineFault> {
        validate_instruction(view, request)?;
        let mut prefix = crate::game::resolution_evaluation::resolution_prefix(view, object);
        if view
            .state
            .active_instance()
            .dungeons
            .get(&request.player)
            .and_then(|progress| progress.visit)
            .is_some_and(|visit| {
                view.pack
                    .catalog()
                    .dungeons
                    .get(&visit.definition())
                    .is_some_and(|diagram| visit.room() == diagram.bottom())
            })
        {
            prefix.before.extend(
                action::complete(
                    &view.state,
                    view.pack.catalog(),
                    &view.characteristic_rules,
                    request.player,
                )
                .map_err(|_| EngineFault::ZoneChange)?,
            );
        }
        let (state, initial, events) = stage_prepared(view, object, cause, prefix)?;
        let offered = options(&state, view.pack.catalog(), request)?;
        if offered.is_empty() {
            return Err(EngineFault::AbilityDefinition);
        }
        Ok(Step {
            state,
            initial,
            events,
            decision: Some((
                request.player,
                InFlightStage::VentureChoice { options: offered },
            )),
            pending: None,
            complete: false,
            work_required: None,
        })
    }
    pub(in crate::game) fn resume(
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let MagicCommand::ChooseVenture {
            decision_id,
            decision_revision,
            option,
        } = command
        else {
            return faulted(EngineFault::DecisionRouting);
        };
        let (key, origin_meta) = match engine.stored_resume(meta, &command) {
            Ok((key, stored)) => (key, stored.meta),
            Err(outcome) => return *outcome,
        };
        if let Err(code) = engine.validate_meta(meta) {
            return rejected(code);
        }
        let Some(mut cursor) = engine.in_flight.clone() else {
            return rejected(CommandRejection::NoPendingDecision);
        };
        let Some(mut evaluation) = cursor.evaluation.clone() else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        let Some(EvaluationRequest::Venture(request)) = evaluation.requests.front().cloned() else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        if !cursor.matches_resume_meta(meta)
            || cursor.decision_player != meta.player
            || cursor.decision != decision_id
            || cursor.decision_revision != decision_revision
            || cursor.validate_fence_in(engine).is_err()
            || validate(engine, &cursor, request).is_err()
            || !options(&engine.state, engine.pack.catalog(), request)
                .is_ok_and(|options| options.contains(&option))
        {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        let mutations = match option {
            VentureOption::Dungeon(card) => {
                action::enter(&engine.state, engine.pack.catalog(), request.player, card)
            }
            VentureOption::Room(room) => {
                action::advance(&engine.state, engine.pack.catalog(), request.player, room)
                    .map(|event| vec![event])
            }
        };
        let Ok(before) = mutations else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        evaluation.requests.pop_front();
        let subject = cursor.subject.object();
        cursor.evaluation = Some(evaluation.clone());
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        let outcome = crate::game::resolution_evaluation::run(
            engine,
            origin_meta,
            subject,
            evaluation,
            Some(crate::game::resolution_evaluation::Prefix::FinishRequest(
                BoundaryPlan {
                    before,
                    ..BoundaryPlan::default()
                },
            )),
        );
        engine.record_resumed_outcome(key, meta, command, outcome)
    }

    pub(in crate::game) fn evaluated_request(
        effects: &[crate::game::evaluator::ProgramEffect],
    ) -> Option<EvaluationRequest> {
        let [
            crate::game::evaluator::ProgramEffect::CoreAction(
                crate::game::evaluator::CoreActionEffect::Venture { player, entrance },
            ),
        ] = effects
        else {
            return None;
        };
        Some(EvaluationRequest::Venture(VentureInstruction {
            player: *player,
            entrance: *entrance,
        }))
    }

    pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
        engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| matches!(cursor.stage, InFlightStage::VentureChoice { .. }))
    }
}
