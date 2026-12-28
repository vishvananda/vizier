//! CR 724.1: a resolving spell or ability ends the turn.
//!
//! The action's own commit exiles the other objects of the stack, removes
//! every creature from combat and moves the turn to a cleanup step that has not
//! begun, which is cleanup iteration zero. No player gets priority there. The
//! command then advances the turn, and that advance runs the cleanup step
//! (514.1, 514.2). A cleanup step that a trigger of this process waits for
//! gives priority and is followed by another one (724.1f).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

use vizier_core::ObjectId;

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use super::{EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CommittedEvent, Duration, MagicEventKind, ObjectReference, ObjectRole, PhaseKind,
    RegionPlacement, RulesSource, StepKind, ZoneChangeRequest, ZoneDestination, ZoneKind,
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
    // Abilities that triggered before this process cease to exist.
    let pending = &engine.active_flow().pending_triggers;
    if !pending.is_empty() {
        sink.mutations.push(MagicEventKind::PendingTriggersChanged {
            game,
            flow,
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
    if let Some(combat) = &engine.active_flow().combat {
        sink.mutations.push(MagicEventKind::CombatChanged {
            game,
            flow,
            before: Some(Box::new(combat.clone())),
            after: None,
        });
    }
    Ok(())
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

/// Whether a committed event is the move to the cleanup step that has not
/// begun. A turn advance leaves cleanup iteration zero in one batch, so the
/// caller also asks `waiting`.
pub(super) fn began(event: &MagicEventKind) -> bool {
    matches!(event, MagicEventKind::TurnChanged { before, after, .. }
        if after.step == Some(StepKind::Cleanup)
            && after.cleanup_iteration == 0
            && (before.step != after.step || before.cleanup_iteration != 0))
}

/// Rule 724.1a. The initial events of the commit that ends the turn hold the
/// instructions before the process and the process itself. What they triggered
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
        && query.active_flow().turn.step == Some(StepKind::Cleanup)
        && query.active_flow().turn.cleanup_iteration == 0
    {
        observed.clear();
    }
}

/// Whether the turn still waits for that cleanup step.
pub(super) fn waiting(engine: &MagicEngine) -> bool {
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
