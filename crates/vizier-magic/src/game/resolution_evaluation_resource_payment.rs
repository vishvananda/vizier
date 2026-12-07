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

    pub(in crate::game) fn record_drawn(
        evaluation: &mut ProgramEvaluation,
        events: &[CommittedEvent],
        player: PlayerId,
    ) -> Result<(), EngineFault> {
        let Some(EvaluationRequest::DrawCast(request)) = evaluation.requests.front_mut() else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if request.player != player || !request.drawn.is_empty() {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        request.drawn = events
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
            .map(|card| card.object.id)
            .collect();
        if request.drawn.len() > usize::from(request.count) {
            return Err(EngineFault::InvalidResolutionEffect);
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
            || (request.exile_play == Some(ExilePlayStage::ExileTop) && !request.drawn.is_empty())
            || request.count == 0
            || request.count > 1024
            || !engine.active_game().players.contains_key(&request.player)
            || request.drawn.len() > usize::from(request.count)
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
            && engine.state.active_object(card)?.location == offered_location(engine, request))
        .then_some(object)
    }

    pub(in crate::game) fn offered_location(
        engine: &MagicEngine,
        request: &DrawCastInstruction,
    ) -> crate::state::ObjectLocation {
        if request.copy.is_some() || request.exile_play.is_some() {
            engine.location(ZoneKind::Exile, None)
        } else {
            engine.location(ZoneKind::Hand, Some(request.player))
        }
    }
    fn candidates(engine: &MagicEngine, request: &DrawCastInstruction) -> Vec<ObjectId> {
        request
            .drawn
            .iter()
            .copied()
            .filter(|card| {
                if engine
                    .state
                    .active_object(*card)
                    .is_none_or(|row| row.location != offered_location(engine, request))
                {
                    return false;
                }
                if request.exile_play.is_some() {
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
                    || !engine.card_casting_restrictions_allow(request.player, definition)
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
            let rebuilt = rebuild(engine, resolving, request.drawn.clone(), request.selected)?;
            if cursor.evaluation.as_ref() != Some(&rebuilt) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        crate::game::resolution_evaluation::copy_card::validate(engine, resolving, request)?;
        if matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        ) {
            if cast_context(engine, cursor.subject.object(), request.player).is_none() {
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
        } else {
            request
        };
        if request.copy.is_some() && request.drawn.is_empty() {
            return crate::game::resolution_evaluation::copy_card::step(
                view, object, evaluation, cause, request,
            );
        }
        validate_instruction(view, request)?;
        // The normal casting cost planner needs the retained typed request to see
        // the permission while probing candidates on the speculative draw result.
        let mut prospective = view.clone();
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
        let decision =
            if offered.is_empty() && !super::super::exile_play::private_offer(view, request) {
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
        let (state, initial, events) = stage_prepared(
            view,
            object,
            cause,
            crate::game::resolution_evaluation::resolution_prefix(view, object),
        )?;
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
            if normal_play(engine) {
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
        evaluation.requests.pop_front();
        run(engine, meta, object, evaluation, None)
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

    pub(in crate::game) fn normal_play(engine: &MagicEngine) -> bool {
        instruction(engine)
            .is_some_and(|request| request.exile_play == Some(ExilePlayStage::PlayArrivals))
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
            evaluation.requests.pop_front();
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

    /// Reconstruct the public phase from a pinned program and named drawn incarnations.
    pub(in crate::game) fn rebuild(
        engine: &MagicEngine,
        object: ObjectId,
        drawn: Vec<ObjectId>,
        selected: Option<ObjectId>,
    ) -> Result<ProgramEvaluation, EngineFault> {
        let context = crate::game::resolution_evaluation::context::Context::load(
            engine.rules_query(),
            object,
        )?;
        let mut evaluation = context.new_evaluation(engine.rules_query())?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, 16384)?;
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
        request.drawn = drawn;
        request.selected = selected;
        validate_instruction(engine, request)?;
        crate::game::resolution_evaluation::copy_card::validate(engine, object, request)?;
        evaluation.requests = requests;
        Ok(evaluation)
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
