//! The reveal is chosen after one actual draw and before any later occurrence.
use super::super::command::{BoundaryPlan, faulted, rejected};
use super::super::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec,
};
use super::super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    CauseRef, CommittedEvent, DrawInstruction, EvaluationRequest, MagicEventKind, MagicState,
    ObjectReference, ProgramEvaluation, ResolutionMutation, RulesSource, TypedValue, ZoneKind,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

#[path = "miracle_draw_prefix.rs"]
pub(in crate::game) mod prefix;

/// Existing draw handlers remain in charge unless an actual first draw can
/// expose this keyword. No recipient continuation imports a hidden top card.
pub(in crate::game) fn needed(engine: &MagicEngine) -> bool {
    engine.active_game().players.keys().copied().any(|player| {
        may_interrupt(
            engine,
            DrawInstruction {
                player,
                count: 1,
                observation: None,
            },
        )
    })
}

pub(in crate::game) fn may_interrupt(engine: &MagicEngine, request: DrawInstruction) -> bool {
    engine
        .active_game()
        .players
        .get(&request.player)
        .is_some_and(|p| p.turn_usage.cards_drawn.get() == 0)
        && super::super::draw::top_card(&engine.state, request.player)
            .ok()
            .flatten()
            .and_then(|id| engine.card_definition(id))
            .and_then(|id| engine.pack.default_face(id))
            .is_some_and(|face| face.miracle_cost.is_some())
}

pub(in crate::game) fn offered(
    state: &MagicState,
    pack: &crate::CardPack,
    events: &[CommittedEvent],
    player: PlayerId,
) -> Option<ObjectId> {
    // A replaced draw can draw several cards at once. Only the first card of
    // the turn has miracle.
    let mut drawn = events
        .iter()
        .filter_map(|e| match &e.kind {
            MagicEventKind::CardsDrawn {
                player: drawer,
                cards,
                ..
            } if *drawer == player => Some(cards),
            _ => None,
        })
        .flat_map(|cards| &cards.transitions)
        .peekable();
    let first = *drawn.peek()?;
    let in_these_events = i64::try_from(drawn.count()).ok()?;
    if crate::game::query::active_game(state)
        .players
        .get(&player)?
        .turn_usage
        .cards_drawn
        .get()
        != in_these_events
    {
        return None;
    }
    let card = first.successors.iter().map(|s| s.object.id).next()?;
    let object = state.objects().get(card)?;
    let definition = object.representation.card_like()?.card_definition()?;
    (object.location == crate::game::query::location(state, ZoneKind::Hand, Some(player))
        && pack.default_face(definition)?.miracle_cost.is_some())
    .then_some(card)
}

pub(in crate::game) fn choice(card: ObjectId) -> ObjectGroupChoiceSpec {
    ObjectGroupChoiceSpec {
        source: Some(card),
        kind: ObjectGroupChoiceKind::MiracleReveal,
        minimum: 0,
        maximum: 1,
        ordered: false,
        candidates: vec![card],
    }
}

pub(in crate::game) fn stage(card: ObjectId) -> InFlightStage {
    InFlightStage::ObjectGroupChoice {
        source: Some(card),
        kind: ObjectGroupChoiceKind::MiracleReveal,
        minimum: 0,
        maximum: 1,
        ordered: false,
        candidates: vec![card],
    }
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|c| {
        matches!(
            c.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::MiracleReveal,
                ..
            }
        )
    })
}

pub(in crate::game) fn evaluated_pending(engine: &MagicEngine) -> bool {
    pending(engine)
        && engine
            .in_flight
            .as_ref()
            .is_some_and(|c| c.evaluation.is_some())
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    card: ObjectId,
) -> Result<(), EngineFault> {
    let owner = engine
        .owner(card)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if cursor.decision_player != owner
        || super::super::turn_history::last_drawn_this_turn(engine.rules_query(), owner)
            != Some(card)
        || cursor.stage != stage(card)
        || engine
            .state
            .objects()
            .get(card)
            .is_none_or(|o| o.location != engine.location(ZoneKind::Hand, Some(owner)))
        || engine
            .active_game()
            .players
            .get(&owner)
            .is_none_or(|p| p.turn_usage.cards_drawn.get() != 1)
        || engine
            .card_definition(card)
            .and_then(|id| engine.pack.default_face(id))
            .is_none_or(|f| f.miracle_cost.is_none())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(in crate::game) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    objects: &[ObjectId],
) -> Result<super::super::command::InitialPlan, EngineFault> {
    let Some(EvaluationRequest::MiracleReveal { card, remainder }) =
        evaluation.requests.pop_front()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if objects.len() > 1 || objects.first().is_some_and(|id| *id != card) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if let Some(draw) = remainder {
        evaluation
            .requests
            .push_front(EvaluationRequest::Draw(draw));
    }
    let mut initial = super::super::command::initial_mutations(BoundaryPlan::default());
    if !objects.is_empty() {
        initial
            .mutations
            .push(ResolutionMutation::MiracleReveal(card));
    }
    let _ = engine;
    Ok(initial)
}

pub(in crate::game) fn stage_reveal(
    transaction: &mut crate::state::EventTransaction<'_>,
    context: &mut crate::game::command::BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    card: ObjectId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let query = context.queries.query(transaction.state());
    let owner = query.owner(card).ok_or(EngineFault::SpellOwner)?;
    let definition = query
        .card_definition(card)
        .ok_or(EngineFault::SpellDefinition)?;
    let face = context
        .pack
        .default_face(definition)
        .ok_or(EngineFault::SpellDefinition)?;
    let ability = face
        .abilities
        .iter()
        .filter_map(|id| context.pack.catalog().ability(*id))
        .find(|a| {
            a.trigger
                .as_ref()
                .is_some_and(|t| t.event == vizier_content_magic::TriggerEventKind::MiracleRevealed)
        })
        .cloned()
        .ok_or(EngineFault::AbilityDefinition)?;
    let viewers = query
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let spec = super::super::knowledge::ObjectKnowledgeSpec {
        facts: crate::state::KnowledgeMask::ALL,
        duration: crate::state::Duration::MiracleReveal {
            source: ObjectReference::Live(card),
            ability: ability.id,
        },
    };
    let mut reveals = super::super::knowledge::objects_mutations_with(
        query,
        &RulesSource::Object(ObjectReference::Live(card)),
        &viewers,
        &[card],
        &spec,
    )?;
    for event in &mut reveals {
        super::super::knowledge::record_observation(
            event,
            owner,
            crate::state::CardObservation::Revealed,
        );
    }
    let events =
        crate::game::command::stage_boundary_events(transaction, context, cause, parent, reveals)?;
    let caused_by = events
        .last()
        .map(|e| e.sequence)
        .or(parent)
        .ok_or(EngineFault::EmptyEventTransaction)?;
    context
        .observed_triggers
        .push(crate::game::triggers::ObservedTrigger {
            address: transaction.state().active_flow_address(),
            ability,
            source: ObjectReference::Live(card),
            controller: owner,
            caused_by,
            captured: vec![TypedValue::Object(ObjectReference::Live(card))],
        });
    Ok(events)
}

pub(in crate::game) fn begin_turn(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    plan: BoundaryPlan,
) -> Option<MagicOutcome> {
    let request = *plan.draws.first()?;
    if !may_interrupt(engine, request) {
        return None;
    }
    let state = match engine.preview_boundary_prefix(
        meta,
        RulesSource::Rule(super::MIRACLE_CAST),
        plan.clone(),
    ) {
        Ok(state) => state,
        Err(e) => return Some(faulted(e)),
    };
    let card = super::super::turn_history::last_drawn_this_turn(
        crate::game::query::RulesQuery::new(&state, &engine.pack, &engine.characteristic_rules),
        request.player,
    )?;
    let decision = crate::game::command::ResolutionDecision {
        subject: InFlightSubject::TurnBoundary,
        player: request.player,
        stage: stage(card),
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: crate::game::command::ResolutionAnswers::default(),
    };
    Some(engine.commit_resolution_pause(
        meta,
        RulesSource::Rule(super::MIRACLE_CAST),
        plan,
        decision,
    ))
}

pub(in crate::game) fn resume_turn(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, original) = match engine.stored_resume(meta, &command) {
        Ok((key, stored)) => (key, stored.meta),
        Err(outcome) => return *outcome,
    };
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::ObjectGroupChoice {
        source: Some(card), ..
    } = cursor.stage
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if cursor.subject != InFlightSubject::TurnBoundary
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || !cursor.matches_resume_meta(meta)
        || cursor.validate_fence_in(engine).is_err()
        || validate(engine, cursor, card).is_err()
        || objects.len() > 1
        || objects.first().is_some_and(|id| *id != card)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    engine.in_flight = None;
    let mut plan = BoundaryPlan::default();
    if !objects.is_empty() {
        plan.ordered_draws
            .push(ResolutionMutation::MiracleReveal(card));
    }
    // A declined reveal still completes a real boundary and grants priority.
    plan.after.push(MagicEventKind::PriorityChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().priority.clone(),
        after: crate::state::PriorityState::Window {
            holder: engine.priority_starter(),
            started_with: engine.priority_starter(),
            passed: Vec::new(),
            revision: vizier_core::StateRevision(engine.state.revision.0 + 1),
        },
    });
    let outcome = engine.commit_with_state_based_plan(
        original,
        RulesSource::Rule(super::MIRACLE_CAST),
        plan,
        engine.priority_starter(),
    );
    engine.record_resumed_outcome(key, meta, command, outcome)
}
