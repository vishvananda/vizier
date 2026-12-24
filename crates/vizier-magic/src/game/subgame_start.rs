//! Suspend a resolving program and prepare the child through canonical events.

use vizier_content_magic::{ResolutionSubgameDefinition, SubgameDeckSource};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::opening_hands::{append_hands, stage};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ContinuationId, ContinuationState, EventTransaction, ExecutionState, FlowAddress, FlowStatus,
    GameInstanceId, GameInstanceState, MagicEventKind, MagicState, ObjectReference, ObjectRole,
    PlayerTopology, RegionPlacement, RegionScope, RuleTag, RulesSource, SpellState,
    SuspendedParent, TopologyDescriptor, ZoneChangeContext, ZoneChangeRequest, ZoneKind,
    propose_zone_changes,
};

const SUBGAME_RULE: RuleTag = RuleTag(729);

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &SpellState,
    definition: ResolutionSubgameDefinition,
) -> MagicOutcome {
    match prepare(engine, object, spell, definition) {
        Ok(events) => engine.commit(
            meta,
            RulesSource::Object(ObjectReference::Live(object)),
            events,
        ),
        Err(error) => faulted(error),
    }
}

fn prepare(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &SpellState,
    definition: ResolutionSubgameDefinition,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if engine.state.active_object(object).is_none_or(
        |value| !matches!(&value.role, ObjectRole::Spell(current) if current.as_ref() == spell),
    ) || engine.stack_objects().last() != Some(&object)
        || engine.active_flow().stack.resolving.is_some()
    {
        return Err(EngineFault::StackObject);
    }
    let parent = engine.state.active_flow_address();
    let players = engine.participating_players();
    let mut state = engine.state.clone();
    let mut transaction = EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut events = Vec::new();
    let (index, _, random) = super::random_outcome::index(
        parent.game,
        transaction.state().rng,
        u64::try_from(players.len()).map_err(|_| EngineFault::ProgramEvaluation)?,
    )?;
    let first = *players
        .get(usize::try_from(index).map_err(|_| EngineFault::ProgramEvaluation)?)
        .ok_or(EngineFault::DrawPlayer)?;
    stage(&mut transaction, &mut events, random, SUBGAME_RULE)?;
    let (child, address) = fresh_child(transaction.state(), &players, first)?;
    let ante = child
        .regions
        .iter()
        .any(|(_, region)| region.kind == ZoneKind::Ante);
    let hands = players
        .iter()
        .map(|player| {
            usize::try_from(child.players[player].opening_hand.starting_size)
                .map(|size| (*player, size))
                .map_err(|_| EngineFault::DrawCountOverflow)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let child_game = child.id;
    for event in suspend_parent(engine, object, spell, &child, definition.result_players)? {
        stage(&mut transaction, &mut events, event, SUBGAME_RULE)?;
    }
    stage(
        &mut transaction,
        &mut events,
        MagicEventKind::GameInstanceCreated(Box::new(child)),
        SUBGAME_RULE,
    )?;
    match definition.decks {
        SubgameDeckSource::Libraries => {
            if let Some(event) =
                transfer_libraries(transaction.state(), engine, parent, address, &players)?
            {
                stage(&mut transaction, &mut events, event, SUBGAME_RULE)?;
            }
        }
    }
    let before = transaction.state().scheduler.clone();
    let mut after = before.clone();
    after.runnable.retain(|flow| *flow != parent);
    after.runnable.push_front(address);
    after.active = address;
    after.current = None;
    after.next_ticket = after
        .next_ticket
        .checked_add(1)
        .ok_or(EngineFault::RevisionOverflow)?;
    stage(
        &mut transaction,
        &mut events,
        MagicEventKind::SchedulerChanged { before, after },
        SUBGAME_RULE,
    )?;
    append_hands(
        &mut transaction,
        &mut events,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &hands,
        ante,
    )?;
    debug_assert_eq!(transaction.state().active_game_id(), child_game);
    Ok(events)
}

fn fresh_child(
    state: &MagicState,
    players: &[PlayerId],
    first: PlayerId,
) -> Result<(GameInstanceState, FlowAddress), EngineFault> {
    // A shared-life variant needs its starting-resource policy, not its current
    // life total. Keep this declaration closed to those formats until supplied.
    if !state.active_instance().teams.is_empty() {
        return Err(EngineFault::UnsupportedTeamTarget);
    }
    let topology = TopologyDescriptor {
        players: players
            .iter()
            .map(|player| {
                let seat = state
                    .participants
                    .seats
                    .iter()
                    .find(|seat| seat.player == *player)
                    .ok_or(EngineFault::DrawPlayer)?
                    .seat;
                Ok(PlayerTopology {
                    seat,
                    player: *player,
                    starting_life: state
                        .active_instance()
                        .players
                        .get(player)
                        .ok_or(EngineFault::DrawPlayer)?
                        .starting_life,
                })
            })
            .collect::<Result<_, EngineFault>>()?,
        teams: Vec::new(),
        active_player: first,
        enabled_shared_zones: state
            .active_instance()
            .regions
            .iter()
            .filter(|(_, region)| region.scope == RegionScope::Shared)
            .map(|(_, region)| region.kind)
            .collect(),
    };
    let id = GameInstanceId::from_index(
        u32::try_from(state.instances.len()).map_err(|_| EngineFault::Arena)?,
    );
    let (mut child, flow) =
        GameInstanceState::new(id, &topology).map_err(|_| EngineFault::Arena)?;
    for (player, value) in &mut child.players {
        value.opening_hand.starting_size = state
            .active_instance()
            .players
            .get(player)
            .ok_or(EngineFault::DrawPlayer)?
            .opening_hand
            .starting_size;
    }
    let parent = state.active_flow_address();
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: ContinuationId(state.next_transaction.0),
    });
    child.flows.get_mut(flow).ok_or(EngineFault::Arena)?.status = FlowStatus::Runnable {
        ticket: state.scheduler.next_ticket,
    };
    Ok((child, FlowAddress { game: id, flow }))
}

fn suspend_parent(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &SpellState,
    child: &GameInstanceState,
    result_players: vizier_content_magic::SubgameResultPlayers,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let parent = engine.state.active_flow_address();
    let continuation = child
        .parent
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .continuation;
    Ok(vec![
        super::resolve::start_resolving(engine, object),
        MagicEventKind::ExecutionChanged {
            game: parent.game,
            before: Box::new(engine.active_game().execution.clone()),
            after: Box::new(ExecutionState::SuspendedBySubgame {
                flow: parent.flow,
                child: child.id,
                source: ObjectReference::Live(object),
                controller: spell.controller,
                result_players,
                continuation: Box::new(ContinuationState {
                    id: continuation,
                    program: spell.program,
                    instruction: 0,
                    frames: Vec::new(),
                    registers: Vec::new(),
                    live_objects: vec![object],
                    semantic_work: 0,
                    choices: Some(spell.choices.clone()),
                }),
            }),
        },
        MagicEventKind::FlowStatusChanged {
            game: parent.game,
            flow: parent.flow,
            before: engine.active_flow().status.clone(),
            after: FlowStatus::SuspendedBySubgame { child: child.id },
        },
    ])
}

fn transfer_libraries(
    state: &MagicState,
    engine: &MagicEngine,
    parent: FlowAddress,
    child: FlowAddress,
    players: &[PlayerId],
) -> Result<Option<MagicEventKind>, EngineFault> {
    let origin = state
        .flow_context(parent)
        .map_err(|_| EngineFault::ZoneChange)?;
    let destination = state
        .flow_context(child)
        .map_err(|_| EngineFault::ZoneChange)?;
    let mut requests = Vec::new();
    for player in players {
        let library = origin
            .location(ZoneKind::Library, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        let child_library = destination
            .location(ZoneKind::Library, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        for object in origin.objects_in(library).ok_or(EngineFault::DrawPlayer)? {
            requests.push(ZoneChangeRequest::move_to(
                *object,
                child.game,
                child_library,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ));
        }
    }
    if requests.is_empty() {
        return Ok(None);
    }
    propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .map(|batch| Some(MagicEventKind::ZoneChanged(batch)))
    .map_err(|_| EngineFault::ZoneChange)
}
