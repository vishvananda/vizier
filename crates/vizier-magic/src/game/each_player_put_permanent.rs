//! Resolves the repeated turn-order choice to put permanent cards from hand
//! onto the battlefield.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::command::{
    BoundaryPlan, InitialMutation, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted,
};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::resolve::{InstantResolutionEffects, start_resolving, stop_resolving};
use super::{
    EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{
    CauseRef, MagicEventKind, MagicState, ObjectReference, ObjectRole, RulesSource, SpellState,
    TargetRef, VariableId, ZoneChangeRequest, ZoneKind,
};

#[path = "each_player_put_permanent_staged.rs"]
mod staged;
pub(in crate::game) use staged::{complete_staged_visit, public_entry_receipt, staged_request};

// The current round's next visit and whether a card arrived are public progress.
// Previous choices need no private replay once their zone changes commit.
const NEXT_VISIT: VariableId = VariableId(u32::MAX - 24_576);
const ANY_ARRIVAL: VariableId = VariableId(u32::MAX - 24_577);
pub(super) const STAGED_ENTRY: VariableId = VariableId(u32::MAX - 24_578);

#[derive(Clone, Copy, Default)]
struct Round {
    next: usize,
    arrived: bool,
}

impl Round {
    fn from_spell(spell: &SpellState, seats: usize) -> Result<Self, EngineFault> {
        let values = &spell.choices.variables;
        match (values.get(&NEXT_VISIT), values.get(&ANY_ARRIVAL)) {
            (None, None) => Ok(Self::default()),
            (Some(next), Some(arrived)) => {
                let next =
                    usize::try_from(next.get()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
                if next >= seats || !matches!(arrived.get(), 0 | 1) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                Ok(Self {
                    next,
                    arrived: arrived.get() == 1,
                })
            }
            _ => Err(EngineFault::InvalidInFlightChoices),
        }
    }
}

struct Offer {
    seat: usize,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
    players: &[PlayerId],
    controller: PlayerId,
) -> MagicOutcome {
    let Ok((expected_players, expected_controller)) = action(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if players != expected_players || controller != expected_controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let result = resolve_next(engine, meta, stack_object, spell, controller);
    result.unwrap_or_else(faulted)
}

fn resolve_next(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    spell: &SpellState,
    controller: PlayerId,
) -> Result<MagicOutcome, EngineFault> {
    let seats = seats_from_controller(engine, controller)?;
    let round = Round::from_spell(spell, seats.len())?;
    let Some(offer) = next_offer(engine, stack, &seats, round.next) else {
        return Ok(finish(engine, meta, stack, Vec::new()));
    };
    let selections = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.object_group_selections.as_slice())
        .unwrap_or_default();
    match selections {
        [] if engine.in_flight.is_none() => {
            Ok(begin(engine, meta, stack, offer.player, &offer.spec))
        }
        [] => Ok(suspend(engine, meta, stack, offer.player, offer.spec)),
        [selection] => {
            validate_selection(selection, &offer.spec)?;
            let request = selection
                .objects
                .first()
                .map(|id| request(engine, *id, offer.player))
                .transpose()?
                .flatten();
            finish_visit(
                engine,
                meta,
                stack,
                spell,
                &seats,
                round,
                (offer.seat, request),
            )
        }
        _ => Err(EngineFault::InvalidInFlightChoices),
    }
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let (_, controller) = action(engine, stack_object).ok()?;
    let ObjectRole::Spell(spell) = &engine.state.active_object(stack_object)?.role else {
        return None;
    };
    let seats = seats_from_controller(engine, controller).ok()?;
    let round = Round::from_spell(spell, seats.len()).ok()?;
    let offer = next_offer(engine, stack_object, &seats, round.next)?;
    Some((offer.player, offer.spec))
}

pub(super) fn is_spell(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    action(engine, stack_object).is_ok()
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightSubject::ResolutionSpell(stack) = cursor.subject else {
        return None;
    };
    (matches!(cursor.stage, InFlightStage::ObjectGroupChoice { .. })
        && cursor.object_group_selections.len() == 1
        && is_spell(engine, stack))
    .then(|| engine.in_flight.take())
    .flatten()
}

pub(super) fn prior_choice_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<PlayerId>> {
    // A completed visit immediately commits its move or pass. Buffered groups
    // here would forge private answers for a procedure that has no such history.
    let cursor = engine.in_flight.as_ref()?;
    (is_spell(engine, stack_object) && cursor.object_group_selections.is_empty()).then(Vec::new)
}

fn seats_from_controller(
    engine: &MagicEngine,
    controller: PlayerId,
) -> Result<Vec<PlayerId>, EngineFault> {
    let mut seats = engine.active_game().player_ring.to_vec();
    let first = seats
        .iter()
        .position(|player| *player == controller)
        .ok_or(EngineFault::SpellController)?;
    seats.rotate_left(first);
    Ok(seats)
}

fn next_offer(
    engine: &MagicEngine,
    stack: ObjectId,
    seats: &[PlayerId],
    from: usize,
) -> Option<Offer> {
    let query = engine.rules_query();
    seats
        .iter()
        .copied()
        .enumerate()
        .skip(from)
        .find_map(|(seat, player)| {
            if !query.player_is_playing(player) {
                return None;
            }
            let mut candidates = engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .filter(|object| {
                    engine
                        .card_definition(*object)
                        .is_some_and(|definition| engine.pack.is_permanent(definition))
                })
                .collect::<Vec<_>>();
            candidates.sort_unstable();
            (!candidates.is_empty()).then(|| Offer {
                seat,
                player,
                spec: choice_spec(stack, candidates),
            })
        })
}

fn finish_visit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    spell: &SpellState,
    seats: &[PlayerId],
    mut round: Round,
    (seat, request): (usize, Option<ZoneChangeRequest>),
) -> Result<MagicOutcome, EngineFault> {
    let mut initial = InitialPlan::default();
    let mut next_state = None;
    if let Some(request) = &request {
        initial
            .mutations
            .push(InitialMutation::ZoneChanges(vec![request.clone()]));
        // An entrant with a question is staged below with a new request.
        super::resolution_evaluation::entry_integer::settle_offers(engine, &mut initial.mutations)?;
        let source = RulesSource::Object(ObjectReference::Live(stack));
        let (state, events) = engine.preview_initial_mutations(
            &engine.state,
            source,
            CauseRef::Command(meta.command_id),
            initial.mutations.clone(),
        )?;
        let arrived =
            super::command::conditional_zone_move_successor(&events, request, false).is_some();
        if arrived
            && super::resolution_evaluation::freeze_entry_plan(engine, initial.clone(), false, &[])?
                .is_err()
        {
            return Ok(staged::begin(engine, meta, stack, spell, request.object));
        }
        round.arrived |= arrived;
        next_state = Some(state);
    }
    settle_visit(
        engine,
        meta,
        stack,
        spell,
        seats,
        Visit {
            round,
            seat,
            initial,
            next_state,
            staged: false,
        },
    )
}

struct Visit {
    round: Round,
    seat: usize,
    initial: InitialPlan,
    next_state: Option<MagicState>,
    staged: bool,
}

fn settle_visit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    spell: &SpellState,
    seats: &[PlayerId],
    visit: Visit,
) -> Result<MagicOutcome, EngineFault> {
    let Visit {
        mut round,
        seat,
        mut initial,
        next_state,
        staged,
    } = visit;
    let mut preview = engine.clone();
    if let Some(state) = next_state {
        preview.state = state;
    }
    let source = RulesSource::Object(ObjectReference::Live(stack));
    let mut offer = next_offer(&preview, stack, seats, seat + 1);
    if offer.is_none() && round.arrived {
        round = Round::default();
        offer = next_offer(&preview, stack, seats, round.next);
    }
    let before = spell.choices.clone();
    let mut after = before.clone();
    if staged {
        after.ordered_objects.pop();
        after.variables.remove(&STAGED_ENTRY);
    }
    if let Some(offer) = &offer {
        after.variables.insert(
            NEXT_VISIT,
            i64::try_from(offer.seat)
                .map_err(|_| EngineFault::InvalidInFlightChoices)?
                .into(),
        );
        after
            .variables
            .insert(ANY_ARRIVAL, i64::from(round.arrived).into());
    }
    if after != before {
        initial.mutations.insert(
            0,
            InitialMutation::Events(vec![MagicEventKind::StackChoicesChanged {
                object: stack,
                before: Box::new(before),
                after: Box::new(after),
            }]),
        );
    }
    let Some(offer) = offer else {
        let owner = engine.owner(stack).ok_or(EngineFault::SpellOwner)?;
        let departure =
            super::adventure_layout::resolved_spell_move(preview.rules_query(), stack, owner)?;
        initial
            .mutations
            .push(InitialMutation::ZoneChanges(vec![departure]));
        initial
            .mutations
            .push(InitialMutation::Events(vec![stop_resolving(
                &preview, stack,
            )]));
        let old_cursor = engine.in_flight.take();
        let outcome =
            engine.commit_prepared_initial(meta, source, initial, Some(engine.priority_starter()));
        if matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
        ) {
            engine.in_flight = old_cursor;
        }
        return Ok(outcome);
    };
    Ok(continue_visit(engine, meta, stack, source, &offer, initial))
}

fn choice_spec(stack_object: ObjectId, candidates: Vec<ObjectId>) -> ObjectGroupChoiceSpec {
    ObjectGroupChoiceSpec {
        source: Some(stack_object),
        kind: ObjectGroupChoiceKind::PutPermanentFromHand,
        minimum: 0,
        maximum: 1,
        ordered: false,
        candidates,
    }
}

fn validate_selection(
    selection: &super::in_flight::ObjectGroupSelection,
    spec: &ObjectGroupChoiceSpec,
) -> Result<(), EngineFault> {
    let unique = selection.objects.iter().copied().collect::<BTreeSet<_>>();
    let count =
        u32::try_from(selection.objects.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    if !selection.choice.same_selection_domain(spec)
        || count < spec.minimum
        || count > spec.maximum
        || unique.len() != selection.objects.len()
        || selection
            .objects
            .iter()
            .any(|object| !spec.candidates.contains(object))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

fn request(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    super::zone_move::plan(
        engine,
        &TargetRef::Object(object),
        engine.location(ZoneKind::Battlefield, None),
        player,
    )
}

fn action(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Result<(Vec<PlayerId>, PlayerId), EngineFault> {
    let object = engine
        .state
        .objects()
        .get(stack_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let ObjectRole::Spell(spell) = &object.role else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let query = engine.rules_query();
    let ability = query
        .spell_ability(stack_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let (program, verification) = query
        .pack
        .verified_program(spell.program)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)
            .ok_or(EngineFault::ProgramEvaluation)?;
    let effects = super::evaluator::evaluate_verified(
        &super::query::AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query,
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(stack_object),
            variables: Some(&spell.choices.variables),
            settled: None,
        },
        query.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::EachPlayerMayPutPermanentFromHand {
                players,
                controller,
            },
        ),
    ] = effects.as_slice()
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    Ok((players.clone(), *controller))
}

fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    spec: &ObjectGroupChoiceSpec,
) -> MagicOutcome {
    let decision = ResolutionDecision {
        subject: InFlightSubject::ResolutionSpell(stack_object),
        player,
        stage: stage(spec),
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::default(),
    };
    let source = crate::state::RulesSource::Object(ObjectReference::Live(stack_object));
    let outcome = engine.commit_resolution_pause(
        meta,
        source,
        BoundaryPlan {
            before: vec![start_resolving(engine, stack_object)],
            ..BoundaryPlan::default()
        },
        decision,
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("stored permanent choice projects"),
        )
    } else {
        outcome
    }
}

fn continue_visit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: RulesSource,
    offer: &Offer,
    initial: InitialPlan,
) -> MagicOutcome {
    let decision = ResolutionDecision {
        subject: InFlightSubject::ResolutionSpell(stack_object),
        player: offer.player,
        stage: stage(&offer.spec),
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::default(),
    };
    let outcome = engine.commit_resolution_pause_initial(meta, source, initial, decision);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("stored next permanent choice projects"),
        )
    } else {
        outcome
    }
}

fn stage(spec: &ObjectGroupChoiceSpec) -> InFlightStage {
    InFlightStage::ObjectGroupChoice {
        source: spec.source,
        kind: spec.kind,
        minimum: spec.minimum,
        maximum: spec.maximum,
        ordered: spec.ordered,
        candidates: spec.candidates.clone(),
    }
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    let in_flight = match engine.in_flight.take() {
        Some(mut value) => {
            if let Err(error) = value.continue_object_group_choice(player, spec.clone()) {
                engine.in_flight = Some(value);
                return faulted(error);
            }
            value
        }
        None => match InFlightAction::for_object_group_choice(
            &engine.state,
            meta,
            player,
            InFlightSubject::ResolutionSpell(stack_object),
            spec,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        },
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored permanent choice projects"),
    )
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    requests: Vec<ZoneChangeRequest>,
) -> MagicOutcome {
    let mutations = if engine.in_flight.is_some() {
        Vec::new()
    } else {
        vec![start_resolving(engine, stack_object)]
    };
    engine.finish_instant(
        meta,
        stack_object,
        InstantResolutionEffects {
            mutations,
            before_zone_change_batches: (!requests.is_empty())
                .then_some(vec![requests])
                .unwrap_or_default(),
            ..InstantResolutionEffects::default()
        },
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    super::in_flight::resume_spell_object_group(engine, meta, command, current_choice)
}

pub(super) fn is_pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|in_flight| {
        matches!(
            in_flight.subject,
            InFlightSubject::ResolutionSpell(object) if is_spell(engine, object)
        )
    })
}
