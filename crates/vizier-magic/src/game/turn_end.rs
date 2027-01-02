//! CR 724: a resolving spell or ability ends the turn or the combat phase.
//!
//! The action's own commit exiles the other objects of the stack, removes
//! every creature from combat and moves the turn to a cleanup step that has not
//! begun, which is cleanup iteration zero. No player gets priority there. The
//! command then advances the turn, and that advance runs the cleanup step
//! (514.1, 514.2). A cleanup step that a trigger of this process waits for
//! gives priority and is followed by another one (724.1f).
//!
//! The combat phase ends in the same two parts. The commit exiles the other
//! objects of the stack and removes the combat, which a combat phase otherwise
//! holds until it is left. The command then leaves the phase (724.2d).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

use vizier_core::ObjectId;

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use super::{EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CommittedEvent, Duration, MagicEventKind, ObjectReference, ObjectRole, PhaseKind,
    RegionPlacement, RulesSource, StepKind, TurnPlayer, ZoneChangeRequest, ZoneDestination,
    ZoneKind,
};

/// Plan steps 724.1a, b and d. The resolving spell leaves through its own exit
/// and a resolving ability ceases as it always does. Work is linear in the
/// stack, the pending triggers and the active effects.
pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    stop_stack_and_triggers(engine, source, sink)?;
    let before = engine.active_flow().turn.clone();
    let mut after = super::turn::with_part(&before, PhaseKind::Ending, Some(StepKind::Cleanup))?;
    // A turn that ends in combat ends the combat phase too (CR 724.1d).
    let active = engine.active_player();
    super::turn::phases::control_phase(&mut after, active, before.phase, PhaseKind::Ending);
    after.cleanup_iteration = 0;
    let transition = engine.push_turn_transition(sink.mutations, before, after);
    // Effects "until end of turn" end with the cleanup step, after the damage
    // is removed (514.2). Effects "until end of combat" end here.
    let first = sink.mutations.len();
    sink.mutations.extend(
        engine
            .state
            .active_effects()
            .filter(|(_, value)| {
                matches!(value.duration, Duration::UntilEndOfCombat(_))
                    && transition.expires_duration(&value.duration, game, flow)
            })
            .map(|(effect, value)| MagicEventKind::EffectRemoved {
                effect,
                before: Box::new(value.clone()),
            }),
    );
    if sink.mutations.len() > first && !engine.state.effects().is_empty() {
        super::copy_effect::end_layers(&engine.state, sink.mutations, first);
    }
    remove_combat(engine, sink);
    Ok(())
}

/// Rule 724.2. Outside a combat phase nothing happens (724.2g).
pub(super) fn plan_combat(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if engine.active_flow().turn.phase != PhaseKind::Combat {
        return Ok(());
    }
    stop_stack_and_triggers(engine, source, sink)?;
    remove_combat(engine, sink);
    Ok(())
}

/// Steps 724.1a and b, and 724.2a and b.
fn stop_stack_and_triggers(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    // Abilities that triggered before this process cease to exist.
    let pending = &engine.active_flow().pending_triggers;
    if !pending.is_empty() {
        sink.mutations.push(MagicEventKind::PendingTriggersChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: pending.clone(),
            after: VecDeque::new(),
        });
    }
    let query = engine.rules_query();
    for &object in engine.objects_in(engine.location(ZoneKind::Stack, None)) {
        if source.stack_object == ObjectReference::Live(object) {
            continue;
        }
        sink.requests.push(leave_for_exile(query, object)?);
    }
    Ok(())
}

fn remove_combat(engine: &MagicEngine, sink: &mut CoreActionSink<'_>) {
    if let Some(combat) = &engine.active_flow().combat {
        sink.mutations.push(MagicEventKind::CombatChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: Some(combat.clone()),
            after: None,
        });
    }
}

/// The move that takes one object of the stack to exile. An ability ceases to
/// exist.
pub(super) fn leave_for_exile(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let value = query.object(object).ok_or(EngineFault::StackObject)?;
    Ok(match &value.role {
        ObjectRole::Spell(_) => {
            let owner = query.owner(object).ok_or(EngineFault::SpellOwner)?;
            let ordinary = super::zone_move::spell_after_stack(query, object, owner)?;
            // A copy of a spell ceases to exist (707.10a).
            if matches!(ordinary.destination, ZoneDestination::Retire) {
                ordinary
            } else {
                ZoneChangeRequest::move_to(
                    object,
                    query.address().game,
                    query.location(ZoneKind::Exile, None),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
            }
        }
        ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_) => {
            ZoneChangeRequest::retire(object)
        }
        ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::Emblem { .. } => {
            return Err(EngineFault::InvalidStackRole);
        }
    })
}

/// Whether a committed event can be the end of a turn or of a combat phase:
/// the move to the cleanup step that has not begun, or the removal of a
/// combat. A turn advance leaves cleanup iteration zero in one batch and a
/// left combat phase removes its combat too, so the caller also asks `waiting`
/// or `combat_ended`.
pub(super) fn began(event: &MagicEventKind) -> bool {
    match event {
        MagicEventKind::TurnChanged { before, after, .. } => {
            after.step == Some(StepKind::Cleanup)
                && after.cleanup_iteration == 0
                && (before.step != after.step || before.cleanup_iteration != 0)
        }
        event => removes_combat(event),
    }
}

fn removes_combat(event: &MagicEventKind) -> bool {
    matches!(
        event,
        MagicEventKind::CombatChanged {
            before: Some(_),
            after: None,
            ..
        }
    )
}

/// Whether an effect ended the combat phase and the turn did not leave it yet.
/// The player who attacks can leave the game during the declaration of
/// attackers, which removes the combat and keeps the step (rule 508.8).
fn combat_ended(query: RulesQuery<'_>) -> bool {
    let flow = query.active_flow();
    flow.turn.phase == PhaseKind::Combat
        && flow.combat.is_none()
        && (flow.turn.step != Some(StepKind::DeclareAttackers)
            || matches!(flow.turn.player, TurnPlayer::Active(_)))
}

/// Rules 724.1a and 724.2a. The initial events of the commit that ends the
/// turn hold the instructions before the process and the process itself. What they triggered
/// ceases to exist. The state-based actions of 724.1c follow them, so their
/// triggers wait for the cleanup step (724.1f). A turn advance can stop at
/// cleanup iteration zero too, before the events of the next turn, and keeps
/// its triggers: day that becomes night is one (rule 731.2a). Without a move
/// to a cleanup step the cost is one look at each event.
pub(super) fn drop_earlier_triggers<T>(
    query: RulesQuery<'_>,
    source: &RulesSource,
    events: &[CommittedEvent],
    observed: &mut Vec<T>,
) {
    if *source != RulesSource::Rule(super::turn::TURN_ADVANCE)
        && events.iter().any(|event| began(&event.kind))
        && (query.active_flow().turn.step == Some(StepKind::Cleanup)
            && query.active_flow().turn.cleanup_iteration == 0
            || combat_ended(query) && events.iter().any(|event| removes_combat(&event.kind)))
    {
        observed.clear();
    }
}

/// Go on after a commit that `began` accepts, if an effect still waits for the
/// turn to move. No player gets priority before that (724.1f and 724.2f).
pub(super) fn advance(engine: &mut MagicEngine, meta: MagicCommandMeta) -> Option<MagicOutcome> {
    if waiting(engine) {
        Some(super::hand_size::begin_turn(engine, meta))
    } else if combat_ended(engine.rules_query())
        && engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    {
        Some(engine.leave_phase(meta, PhaseKind::PostcombatMain, false))
    } else {
        None
    }
}

/// Whether the turn still waits for the cleanup step of an ended turn.
fn waiting(engine: &MagicEngine) -> bool {
    let turn = &engine.active_flow().turn;
    turn.step == Some(StepKind::Cleanup)
        && turn.cleanup_iteration == 0
        && engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
}

/// Go on with a turn boundary after one of its choices. A boundary runs its
/// command again, but the command that ended a turn is already committed, so
/// the advance starts itself there (rule 724.1d).
pub(super) fn replay_boundary(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    let at_boundary = engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.subject == InFlightSubject::TurnBoundary);
    if at_boundary && waiting(engine) {
        super::skip_replacement::begin_turn(engine, meta)
    } else {
        engine.execute(meta, command)
    }
}
