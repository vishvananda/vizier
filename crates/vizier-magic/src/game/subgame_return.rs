//! Return physical cards, retire a child, and run its parent's typed aftermath.

use vizier_content_magic::{ProgramId, SubgameResultPlayers};
use vizier_core::PlayerId;

use super::command::BoundaryPlan;
use super::evaluator::{ProgramEffect, RuntimeValue, evaluate_verified};
use super::opening_hands::{stage, zone_event};
use super::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, EventTransaction, ExecutionState, FlowAddress, FlowStatus, GameInstanceId,
    GameInstanceStatus, MagicEventKind, MagicState, ObjectReference, ObjectRole, RegionPlacement,
    RuleTag, RulesSource, WinLossDraw, ZoneChangeRequest, ZoneKind,
};

const RULE: RuleTag = RuleTag(729);

struct ReturnContext {
    child: GameInstanceId,
    parent: FlowAddress,
    source: ObjectReference,
    program: ProgramId,
    players: Vec<PlayerId>,
    participants: Vec<PlayerId>,
}

pub(super) struct ReturnPlan {
    pub(super) boundary: BoundaryPlan,
    pub(super) source: RulesSource,
    pub(super) priority: PlayerId,
}

/// Plan against reducer-staged work without publishing the child's terminal
/// state separately from the parent return.
pub(super) fn prepare(
    engine: &mut MagicEngine,
    mut state: MagicState,
) -> Result<Option<ReturnPlan>, EngineFault> {
    if !engine
        .pack
        .ruleset()
        .capabilities()
        .contains(&vizier_rules::Capability::Subgames)
    {
        return Ok(None);
    }
    let Some(context) = pending(&state)? else {
        return Ok(None);
    };
    let mut transaction = EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut before = Vec::new();
    let requests = return_requests(transaction.state(), &context)?;
    if !requests.is_empty() {
        let event = zone_event(transaction.state(), engine, &requests)?;
        stage(&mut transaction, &mut before, event, RULE)?;
    }
    let removals = transaction
        .state()
        .effects()
        .iter()
        .filter(|(_, effect)| effect.game == context.child)
        .map(|(effect, value)| MagicEventKind::EffectRemoved {
            effect,
            before: Box::new(value.clone()),
        })
        .collect::<Vec<_>>();
    for event in removals {
        stage(&mut transaction, &mut before, event, RULE)?;
    }
    resume_parent(&mut transaction, &mut before, &context)?;
    for player in &context.participants {
        let event = super::shuffle::library_event(transaction.state(), *player)?;
        stage(&mut transaction, &mut before, event, RULE)?;
    }
    transaction.persist_slice();
    engine
        .query_staged_state(state, |engine| aftermath(engine, &context, before))
        .map(Some)
}

pub(super) fn is_pending(state: &MagicState) -> bool {
    let child = state.active_instance();
    matches!(child.status, GameInstanceStatus::Complete { .. }) && child.parent.is_some()
}

fn pending(state: &MagicState) -> Result<Option<ReturnContext>, EngineFault> {
    let child = state.active_instance();
    let GameInstanceStatus::Complete { outcomes, .. } = &child.status else {
        return Ok(None);
    };
    let Some(parent) = &child.parent else {
        return Ok(None);
    };
    let parent_game = state
        .instances
        .get(parent.game)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let ExecutionState::SuspendedBySubgame {
        flow,
        child: suspended,
        source,
        result_players,
        continuation,
        ..
    } = &parent_game.execution
    else {
        return Ok(None);
    };
    if *suspended != child.id
        || *flow != parent.flow
        || continuation.id != parent.continuation
        || continuation.instruction != 0
        || !continuation.frames.is_empty()
        || !continuation.registers.is_empty()
        || continuation.semantic_work != 0
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let players = child
        .player_ring
        .iter()
        .filter_map(|player| {
            outcomes
                .iter()
                .find(|outcome| outcome.player == *player)
                .filter(|outcome| match result_players {
                    SubgameResultPlayers::Nonwinners => outcome.result != WinLossDraw::Win,
                    SubgameResultPlayers::Winners => outcome.result == WinLossDraw::Win,
                    SubgameResultPlayers::Participants => true,
                })
                .map(|outcome| outcome.player)
        })
        .collect();
    Ok(Some(ReturnContext {
        child: child.id,
        parent: FlowAddress {
            game: parent.game,
            flow: parent.flow,
        },
        source: source.clone(),
        program: continuation.program,
        players,
        participants: child.player_ring.to_vec(),
    }))
}

fn return_requests(
    state: &MagicState,
    context: &ReturnContext,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let parent = state
        .flow_context(context.parent)
        .map_err(|_| EngineFault::ZoneChange)?;
    state
        .active_objects()
        .map(|(id, object)| {
            if object
                .representation
                .card_like()
                .is_some_and(|card| matches!(card.substrate, CardSubstrate::Components { .. }))
            {
                let owner = super::query::owner(state, id).ok_or(EngineFault::ZoneChange)?;
                let library = parent
                    .location(ZoneKind::Library, Some(owner))
                    .ok_or(EngineFault::ZoneChange)?;
                Ok(ZoneChangeRequest::move_to(
                    id,
                    context.parent.game,
                    library,
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                ))
            } else {
                Ok(ZoneChangeRequest::retire(id))
            }
        })
        .collect()
}

fn resume_parent(
    transaction: &mut EventTransaction<'_>,
    events: &mut Vec<MagicEventKind>,
    context: &ReturnContext,
) -> Result<(), EngineFault> {
    let before = transaction.state().active_instance().status.clone();
    let event = transaction.state().next_event;
    stage(
        transaction,
        events,
        MagicEventKind::GameInstanceStatusChanged {
            game: context.child,
            before,
            after: GameInstanceStatus::Retired { event },
        },
        RULE,
    )?;
    let before = transaction
        .state()
        .instances
        .get(context.parent.game)
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .execution
        .clone();
    stage(
        transaction,
        events,
        MagicEventKind::ExecutionChanged {
            game: context.parent.game,
            before: Box::new(before),
            after: Box::new(ExecutionState::Ready),
        },
        RULE,
    )?;
    let before = transaction
        .state()
        .flow_context(context.parent)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?
        .flow()
        .status
        .clone();
    let ticket = transaction.state().scheduler.next_ticket;
    stage(
        transaction,
        events,
        MagicEventKind::FlowStatusChanged {
            game: context.parent.game,
            flow: context.parent.flow,
            before,
            after: FlowStatus::Runnable { ticket },
        },
        RULE,
    )?;
    let before = transaction.state().scheduler.clone();
    let mut after = before.clone();
    after
        .runnable
        .retain(|address| address.game != context.child && *address != context.parent);
    after.runnable.push_front(context.parent);
    after.active = context.parent;
    after.current = None;
    after.next_ticket = ticket.checked_add(1).ok_or(EngineFault::RevisionOverflow)?;
    stage(
        transaction,
        events,
        MagicEventKind::SchedulerChanged { before, after },
        RULE,
    )
}

fn aftermath(
    engine: &MagicEngine,
    context: &ReturnContext,
    before: Vec<MagicEventKind>,
) -> Result<ReturnPlan, EngineFault> {
    let (program, verification) = engine
        .pack
        .verified_program(context.program)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let effects = evaluate_verified(
        &engine.rules_query(),
        engine.pack.ruleset(),
        program,
        verification,
        vec![RuntimeValue::PlayerSet(context.players.clone())],
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let mut boundary = BoundaryPlan {
        before,
        ..BoundaryPlan::default()
    };
    for effect in effects {
        let ProgramEffect::LifeChange { player, amount } = effect else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if let Some(event) = super::effect_creation::life_change_mutation(engine, player, amount)? {
            boundary.middle.push(event);
        }
    }
    if let ObjectReference::Live(object) = context.source {
        let owner = engine.owner(object).ok_or(EngineFault::SpellOwner)?;
        if engine.active_flow().stack.live_resolving() != Some(object) {
            return Err(EngineFault::StackObject);
        }
        boundary
            .zone_change_batches
            .push(vec![super::adventure_layout::resolved_spell_move(
                engine, object, owner,
            )?]);
        boundary
            .after
            .push(super::resolve::stop_resolving(engine, object));
    }
    let boundary = super::life_replacement::plan(engine, boundary)?;
    Ok(ReturnPlan {
        boundary,
        source: RulesSource::Object(context.source.clone()),
        priority: engine.priority_starter(),
    })
}
