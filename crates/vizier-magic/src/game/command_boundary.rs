use super::super::ExecutionMode;
use std::collections::BTreeMap;

use super::created_together::Creations;
use super::{
    BoundaryContext, BoundaryObservedTrigger, BoundaryStage, BoundaryTurnStart, BoundaryWork,
    CauseRef, CheckedI64, CommittedEvent, EngineFault, EventSeq, EventTransaction, InitialMutation,
    InitialPlan, MAXIMUM_EVENT_TRANSACTION_ENTRIES, MagicCommandMeta, MagicEngine, MagicEventKind,
    MagicOutcome, MagicState, PendingWork, PlayerId, RulesSource, StagedInitial,
    StateBasedContinuation, stage_boundary_events, stage_initial_mutations,
};
use crate::game::query_environment::RulesEnvironment;
use crate::game::{
    boundary::BoundaryTransition, mana_activation_triggers, state_based, trigger_condition,
    triggers,
};
use crate::state::{MatchStatus, PriorityState};
use vizier_core::StateRevision;

const MAXIMUM_BOUNDARY_EVENTS: usize = MAXIMUM_EVENT_TRANSACTION_ENTRIES / 3;
pub(super) const MAXIMUM_BOUNDARY_WORK_BUDGET: u32 = 1_000_000;

#[path = "command_evaluation_work.rs"]
mod evaluation;

#[path = "command_boundary_triggers.rs"]
mod boundary_triggers;
#[path = "command_priority.rs"]
mod priority;
#[path = "command_boundary_rules.rs"]
mod rules;
use boundary_triggers::{
    collect_turn_transition_triggers, enqueue_observed_triggers, prepare_boundary_triggers,
};
#[cfg(test)]
pub(super) use rules::advance_state_based_slice;
use rules::{BoundaryPass, Suspension, advance_boundary_slice};
use vizier_engine::state_based::ChoiceProgress;

/// An event that will not apply. The inner error is the only thing that says
/// why, and the fault does not carry it, so a diagnostic run keeps it beside
/// the state instead of discarding it.
pub(in crate::game) fn event_apply(error: impl std::fmt::Debug) -> EngineFault {
    crate::game::analysis::fault_capture::note_subject(|| format!("stage refused: {error:?}"));
    EngineFault::EventApply
}

pub(super) fn observe_damage(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    damage: &crate::state::DamageEvent,
    excess: &std::collections::BTreeMap<vizier_core::ObjectId, i64>,
    caused_by: EventSeq,
) -> Result<(), EngineFault> {
    let observe_damage_triggers = context.pack.has_damage_triggers()
        || !state.effects().is_empty()
        || context.pack.has_ring();
    let observe_life_loss = context.pack.has_life_change_triggers() || !state.effects().is_empty();
    if !observe_damage_triggers && !observe_life_loss {
        return Ok(());
    }
    if !crate::state::verifying_memos()
        && state.instances.len() == 1
        && state
            .battlefield_trigger_mask(
                state.active_game_id(),
                context.pack.catalog(),
                context.rules,
            )
            .is_some_and(|mask| {
                mask & (crate::state::battlefield_trigger_bits::DAMAGE
                    | crate::state::battlefield_trigger_bits::LIFE_CHANGE
                    | crate::state::battlefield_trigger_bits::OTHER)
                    == 0
            })
        && state
            .active_instance()
            .players
            .values()
            .all(|player| player.designations.is_empty())
    {
        return Ok(());
    }
    let mut address = state.active_flow_address();
    loop {
        let query = context
            .queries
            .for_flow(state, address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if matches!(
            query.active_game().status,
            crate::state::GameInstanceStatus::Running
        ) && damage
            .assignments
            .iter()
            .flat_map(|assignment| &assignment.recipients)
            .any(|recipient| crate::game::damage_triggers::recipient_in_game(query, recipient))
        {
            if observe_damage_triggers {
                crate::game::damage_triggers::collect(
                    query,
                    damage,
                    excess,
                    caused_by,
                    context.observed_triggers,
                )?;
            }
            if observe_life_loss {
                // CR 118.3: damage lowers the life total inside the damage event, so
                // the loss it caused is the damage assigned to each player here.
                let mut life_losses = BTreeMap::new();
                for recipient in damage
                    .assignments
                    .iter()
                    .flat_map(|assignment| &assignment.recipients)
                    .filter(|recipient| {
                        crate::game::damage_triggers::recipient_in_game(query, recipient)
                    })
                {
                    let crate::state::DamageRecipient::Player { player, amount, .. } = recipient
                    else {
                        continue;
                    };
                    let total = life_losses.entry(*player).or_insert(CheckedI64::ZERO);
                    *total = total
                        .checked_add(*amount)
                        .map_err(|_| EngineFault::LifeOverflow)?;
                }
                for (player, lost) in life_losses {
                    crate::game::life_change_triggers::collect(
                        query,
                        player,
                        lost,
                        caused_by,
                        context.observed_triggers,
                    )?;
                }
            }
        }
        let Some(parent) = &query.active_game().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(())
}

pub(super) fn observe_life_change(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    game: crate::state::GameInstanceId,
    player: PlayerId,
    before: CheckedI64,
    after: CheckedI64,
    caused_by: EventSeq,
) -> Result<(), EngineFault> {
    // Use the actual, post-replacement magnitude without negating
    // a signed minimum. One change causes one trigger per observer.
    let (loss, amount) = match before.cmp(&after) {
        std::cmp::Ordering::Greater => (true, before.checked_sub(after)),
        std::cmp::Ordering::Less => (false, after.checked_sub(before)),
        std::cmp::Ordering::Equal => return Ok(()),
    };
    let amount = amount.map_err(|_| EngineFault::LifeOverflow)?;
    let mut address = state.active_flow_address();
    loop {
        let query = context
            .queries
            .for_flow(state, address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if game == query.address().game
            && matches!(
                query.active_game().status,
                crate::state::GameInstanceStatus::Running
            )
        {
            if loss {
                crate::game::life_change_triggers::collect(
                    query,
                    player,
                    amount,
                    caused_by,
                    context.observed_triggers,
                )?;
            } else {
                crate::game::life_change_triggers::collect_gain(
                    query,
                    player,
                    amount,
                    caused_by,
                    context.observed_triggers,
                )?;
            }
        }
        let Some(parent) = &query.active_game().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(())
}

pub(super) fn observe_land_play(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    earlier: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let MagicEventKind::TurnUsageChanged {
        game,
        player,
        before,
        after,
    } = &event.kind
    else {
        return Ok(());
    };
    let context_flow = state
        .active_or_enclosing_flow(*game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = context
        .queries
        .for_flow(state, context_flow.address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let (from, land) = played_land(earlier).unzip();
    crate::game::land_play_triggers::collect(
        query,
        &crate::game::land_play_triggers::LandPlayObservation {
            player: *player,
            before,
            after,
            caused_by: event.sequence,
            from,
            land: land.flatten().map(crate::state::ObjectReference::Live),
        },
        context.observed_triggers,
    )
}

/// Where the land was and the permanent that it became. The land play commits
/// the move of its land just before its usage record.
fn played_land(
    earlier: &[CommittedEvent],
) -> Option<(crate::state::ObjectLocation, Option<vizier_core::ObjectId>)> {
    earlier.iter().rev().find_map(|event| {
        let MagicEventKind::ZoneChanged(batch) = &event.kind else {
            return None;
        };
        batch.transitions.first().map(|transition| {
            let land = transition
                .successors
                .first()
                .map(|successor| successor.object.id);
            (transition.from.location, land)
        })
    })
}

pub(super) fn observe_becomes_target(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<(), EngineFault> {
    crate::game::ward_triggers::collect(
        state,
        context.pack,
        context.rules,
        event,
        context.observed_triggers,
    )
}

pub(super) fn observe_permanent_tap(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut removals = Vec::new();
    if let MagicEventKind::PermanentChanged {
        object,
        before,
        after,
        ..
    } = &event.kind
    {
        crate::game::permanent_tap_triggers::collect_with_removals(
            state,
            context.queries,
            &crate::game::permanent_tap_triggers::TapObservation {
                object: *object,
                before,
                after,
                caused_by: event.sequence,
                declaration: event.provenance.source
                    == RulesSource::Rule(crate::game::combat::DECLARATION),
                pending: context.control_changes.as_ref(),
            },
            context.observed_triggers,
            &mut removals,
        )?;
    }
    Ok(removals)
}

#[cold]
pub(super) fn stage_observation_removals(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<EventSeq>,
    removals: Vec<MagicEventKind>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mut events = Vec::with_capacity(removals.len());
    for mutation in removals {
        if transaction.validates_indexes() {
            crate::state::ensure_event_proposal_resolved_checked(
                transaction.state(),
                &mutation,
                &std::collections::BTreeSet::new(),
            )
        } else {
            super::ensure_event_proposal_resolved(
                transaction.state(),
                &mutation,
                &std::collections::BTreeSet::new(),
            )
        }
        .map_err(|_| EngineFault::Proposal)?;
        let event = super::boundary_event(
            transaction.state(),
            context.source.clone(),
            cause,
            parent,
            mutation,
        );
        let (receipts, observed) =
            crate::game::control_continuity::acquisition::stage(transaction, context, &event)?;
        context.observed_triggers.extend(observed);
        let last = receipts.last().unwrap_or(&event).sequence;
        parent = Some(last);
        cause = CauseRef::Event(last);
        events.push(event);
        events.extend(receipts);
    }
    Ok(events)
}

fn append_observation_events(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    observed: &CommittedEvent,
    staged: &mut Vec<CommittedEvent>,
    mutations: Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if mutations.is_empty() {
        return Ok(());
    }
    let parent = staged.last().unwrap_or(observed).sequence;
    staged.extend(stage_observation_removals(
        transaction,
        context,
        CauseRef::Event(parent),
        Some(parent),
        mutations,
    )?);
    Ok(())
}

/// Stage a `RulesHistoryChanged` marker directly when no observer can react
/// to it on a stable single-game battlefield.
pub(super) fn stage_isolated_history_marker(
    transaction: &mut EventTransaction<'_>,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<bool, EngineFault> {
    if !isolated_update(transaction, context, event) {
        return Ok(false);
    }
    transaction.stage(event).map_err(event_apply)?;
    Ok(true)
}

/// Preserve land-play and inherent turn observers, as well as the normal
/// event sequence and journal. The caller still collects step triggers.
pub(super) fn stage_isolated_update(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    remaining: &mut std::collections::VecDeque<MagicEventKind>,
    earlier: &[CommittedEvent],
) -> Result<bool, EngineFault> {
    if !isolated_update(transaction, context, event) {
        return Ok(false);
    }
    transaction
        .stage(event)
        .map_err(|error| event_apply((error, &event.kind)))?;
    if matches!(event.kind, MagicEventKind::TurnChanged { .. }) {
        for mutation in super::inherent_events(transaction.state(), context, event)?
            .into_iter()
            .rev()
        {
            remaining.push_front(mutation);
        }
    }
    if let MagicEventKind::TurnUsageChanged { before, .. } = &event.kind
        && crate::game::land_play_triggers::needs_observation(context.pack, before, None)
    {
        observe_land_play(transaction.state(), context, event, earlier)?;
    }
    Ok(true)
}

/// No intrinsic observer on these writes can change a stable battlefield.
/// Keep the land count observer on usage events, and handle the start of
/// resolution separately since the spell itself can have Ascend.
fn isolated_update(
    transaction: &EventTransaction<'_>,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> bool {
    use crate::state::battlefield_trigger_bits as tb;
    if transaction.validates_indexes() {
        return false;
    }
    let state = transaction.state();
    if matches!(&event.kind, MagicEventKind::PriorityChanged { .. }) {
        return priority::isolated(state, context.pack, context.rules, &event.kind);
    }
    if state.instances.len() != 1 || state.expires_rules_input() {
        return false;
    }
    let Some(mask) = state.battlefield_trigger_mask(
        state.active_game_id(),
        context.pack.catalog(),
        context.rules,
    ) else {
        return false;
    };
    match &event.kind {
        MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::StackResolvingChanged { after: None, .. } => true,
        MagicEventKind::CombatChanged { .. } => mask & (tb::COMBAT | tb::OTHER) == 0,
        // Same-turn transitions do not roll over history. Their inherent
        // abilities and the boundary's step triggers still run separately.
        MagicEventKind::TurnChanged { before, after, .. } => {
            before.turn == after.turn && mask & (tb::STEP_OR_PHASE | tb::OTHER) == 0
        }
        // A tap or untap cannot introduce a source. Phasing can also
        // release an attachment or restore a prepared permanent.
        MagicEventKind::PermanentChanged { before, after, .. } => {
            before.base_controller == after.base_controller
                && before.phased_out == after.phased_out
                && before.damage == after.damage
                && mask & (tb::PERMANENT_TAP | tb::OTHER) == 0
        }
        _ => false,
    }
}

fn pre_stage_damage_observations(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
    checked: bool,
) -> Result<
    (
        Vec<MagicEventKind>,
        Option<crate::game::prowl_history::DamageTypes>,
    ),
    EngineFault,
> {
    let MagicEventKind::DamageDealt(damage) = &event.kind else {
        return Ok((Vec::new(), None));
    };
    let freerunning = if context.pack.has_assassin_subtype()
        || state.has_objects_with_designations()
    {
        crate::game::freerunning::after_damage(state, context.pack, context.rules, damage, checked)?
    } else {
        Vec::new()
    };
    let prowl = if context.pack.has_prowl() {
        crate::game::prowl_history::snapshot(state, context.pack, context.rules, damage, checked)?
    } else {
        None
    };
    Ok((freerunning, prowl))
}

fn event_may_change_control(kind: &MagicEventKind) -> bool {
    matches!(
        kind,
        MagicEventKind::ObjectCreated { .. }
            | MagicEventKind::ZoneChanged(_)
            | MagicEventKind::CardsDrawn { .. }
            | MagicEventKind::EffectCreated(_)
            | MagicEventKind::EffectChanged { .. }
            | MagicEventKind::CopyStateChanged { .. }
            | MagicEventKind::FaceStateChanged { .. }
            | MagicEventKind::CardSpecialized(_)
            | MagicEventKind::ObjectsMerged { .. }
            | MagicEventKind::GameInstanceCreated(_)
    ) || matches!(
        kind,
        MagicEventKind::PermanentChanged { before, after, .. }
            if before.base_controller != after.base_controller
    )
}

/// Stages one boundary event, then queues any delayed ability that the event
/// made observe its controller losing an object. Returns the events that
/// retire those one-shot abilities, for the caller to chain and record.
pub(super) fn stage_with_controller_change_watch(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    use crate::game::control_continuity::{Observation, acquisition};
    let control_timestamp = transaction.state().next_timestamp;
    let observer_free_before = !transaction.validates_indexes()
        && transaction.state().instances.len() == 1
        && transaction.state().has_static_free_battlefield(
            transaction.state().active_game_id(),
            context.pack.catalog(),
            context.rules,
        );
    let may_change_control = if observer_free_before {
        event_may_change_control(&event.kind)
    } else {
        transaction.validates_indexes()
            || !transaction.state().effects().is_empty()
            || context.pack.has_static_control_sources()
            || context.pack.tracks_control_acquisition()
            || event_may_change_control(&event.kind)
    };
    let (control_snapshot, snapshot) = if may_change_control {
        let control_snapshot = crate::game::control_continuity::snapshot(
            transaction.state(),
            context.pack,
            context.rules,
            event,
            transaction.validates_indexes(),
        )?;
        let snapshot = triggers::snapshot_controller_changes(
            transaction.state(),
            context.queries,
            crate::game::control_continuity::may_move_control(
                control_snapshot.as_ref(),
                context.rules,
                &event.kind,
            ),
        );
        (control_snapshot, snapshot)
    } else {
        (None, None)
    };
    let suspend_snapshot = if transaction
        .state()
        .has_objects_cast_with(crate::state::SUSPEND_CAST)
    {
        crate::game::suspend_control::snapshot(transaction.state(), context.pack, context.rules)?
    } else {
        Vec::new()
    };
    // Both histories read the damage source before applying the event.
    let (mut observations, prowl) = pre_stage_damage_observations(
        transaction.state(),
        context,
        event,
        transaction.validates_indexes(),
    )?;
    // An authored position establishes current life without inventing prior loss.
    let life_totals = if event.provenance.source
        != RulesSource::Rule(crate::game::puzzle::SETUP_RULE)
        && matches!(
            event.kind,
            MagicEventKind::DamageDealt(_) | MagicEventKind::LifeChanged { .. }
        ) {
        crate::game::spectacle::life_totals(transaction.state(), &event.kind)
    } else {
        Vec::new()
    };
    let room_door_event = context.pack.has_rooms()
        && matches!(
            event.kind,
            MagicEventKind::RoomDoorsUnlocked { .. } | MagicEventKind::ZoneChanged(_)
        );
    let mut staged = if control_snapshot.is_none() && !room_door_event {
        transaction
            .stage(event)
            .map_err(|error| event_apply((error, &event.kind)))?;
        Vec::new()
    } else {
        let (staged, observed) = acquisition::stage_observed(
            transaction,
            context,
            event,
            control_snapshot.as_ref().and_then(Observation::history),
        )?;
        context.observed_triggers.extend(observed);
        staged
    };
    if let Some(control_snapshot) = control_snapshot.as_ref().and_then(Observation::continuity) {
        let control_changes = crate::game::control_continuity::changes(
            transaction.state(),
            context.pack,
            context.rules,
            control_snapshot,
            control_timestamp,
        )?;
        if let Some(pending) = context.control_changes.as_mut() {
            crate::game::control_continuity::defer(pending, control_changes);
        } else {
            append_observation_events(transaction, context, event, &mut staged, control_changes)?;
        }
    }
    let observer_free_after = !transaction.validates_indexes()
        && transaction.state().has_static_free_battlefield(
            transaction.state().active_game_id(),
            context.pack.catalog(),
            context.rules,
        );
    // A continuously revealed hand is observed as soon as it becomes public
    // and whenever a card enters it. Capture the current incarnations before
    // a later event can remove the visibility rule.
    if !observer_free_after {
        while let Some(grant) = crate::game::query::RulesQuery::next_revealed_hand_grant(
            transaction.state(),
            context.pack,
            context.rules,
        )? {
            append_observation_events(transaction, context, event, &mut staged, vec![grant])?;
        }
    }
    if !life_totals.is_empty() {
        observations.extend(crate::game::spectacle::record_losses(
            transaction.state(),
            &life_totals,
            &mut context.deferred_life_losses,
        ));
    }
    let observe_permanents = (context.pack.storied_keyword.is_some()
        || context.pack.ascend_keyword.is_some())
        && !observer_free_after;
    let observe_ascend_resolving = context.pack.ascend_keyword.is_some()
        && matches!(
            event.kind,
            MagicEventKind::StackResolvingChanged {
                before: None,
                after: Some(_),
                ..
            }
        );
    let check_exile_look = !observer_free_after && context.pack.looks_at_exile_record();
    if !transaction.state().effects().is_empty()
        || check_exile_look
        || (transaction
            .state()
            .active_flow_context()
            .is_ok_and(|flow| flow.flow().turn.schedule().is_some())
            && crate::game::player_control::any_control(transaction.state()))
        || observe_permanents
        || observe_ascend_resolving
        || !observations.is_empty()
        || prowl.is_some()
    {
        stage_rare_watch_observations(
            transaction,
            context,
            event,
            (
                observe_permanents,
                observe_ascend_resolving,
                check_exile_look,
            ),
            observations,
            prowl,
            &mut staged,
        )?;
    }
    let mut retirements = if let Some(snapshot) = snapshot {
        triggers::collect_controller_change_triggers(
            transaction.state(),
            context.queries,
            &snapshot,
            event.sequence,
            context.observed_triggers,
            context.control_changes.as_mut(),
        )?
    } else {
        Vec::new()
    };
    if !suspend_snapshot.is_empty() {
        retirements.extend(crate::game::suspend_control::clear_after_change(
            transaction.state(),
            context.pack,
            context.rules,
            &suspend_snapshot,
        )?);
    }
    let prepared_applies = (context.pack.has_prepared()
        || transaction.state().has_objects_with_designations())
        && (matches!(event.kind, MagicEventKind::ZoneChanged(_))
            || matches!(
                &event.kind,
                MagicEventKind::ObjectCreated { object, .. }
                    if matches!(object.role, crate::state::ObjectRole::Permanent(_))
            )
            || matches!(
                &event.kind,
                MagicEventKind::PermanentChanged { before, after, .. }
                    if before.phased_out && !after.phased_out
            ));
    if prepared_applies {
        let prepared_parent = staged.last().unwrap_or(event).sequence;
        staged.extend(super::prepared::stage_entries(
            transaction,
            context,
            event,
            prepared_parent,
        )?);
    }
    let last = staged.last().unwrap_or(event).sequence;
    let mut parent = Some(last);
    let mut cause = CauseRef::Event(last);
    for kind in retirements {
        let retirement = super::boundary_event(
            transaction.state(),
            context.source.clone(),
            cause,
            parent,
            kind,
        );
        transaction
            .stage(&retirement)
            .map_err(|error| event_apply((error, &retirement.kind)))?;
        parent = Some(retirement.sequence);
        cause = CauseRef::Event(retirement.sequence);
        staged.push(retirement);
    }
    Ok(staged)
}

#[cold]
#[inline(never)]
fn stage_rare_watch_observations(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    (observe_permanents, observe_ascend_resolving, check_exile_look): (bool, bool, bool),
    mut observations: Vec<MagicEventKind>,
    prowl: Option<crate::game::prowl_history::DamageTypes>,
    staged: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    if !transaction.state().effects().is_empty() {
        // Each iteration grants a previously missing player's knowledge of one
        // fixed exile incarnation; no iteration changes the finite candidate set.
        while let Some(grant) = crate::game::library_top_reorder::hideaway::knowledge::next_grant(
            transaction.state(),
            context.pack,
            context.rules,
        )? {
            append_observation_events(transaction, context, event, staged, vec![grant])?;
        }
    }
    if check_exile_look {
        // Rule 406.3: a player who may look at a face-down exiled card goes on
        // looking at it. Each grant removes a pair of the finite set of players
        // and recorded cards.
        while let Some(grant) = crate::game::look_permission::next_record_grant(
            transaction.state(),
            context.pack,
            context.rules,
        )? {
            append_observation_events(transaction, context, event, staged, vec![grant])?;
        }
    }
    if crate::game::player_control::any_control(transaction.state()) {
        // Rule 723.4: the controller of a player sees what that player sees.
        // Each grant adds a missing fact of a finite set.
        while let Some(grant) = crate::game::player_control::next_grant(
            transaction.state(),
            context.pack,
            context.rules,
        )? {
            append_observation_events(transaction, context, event, staged, vec![grant])?;
        }
    }
    if observe_permanents && context.pack.storied_keyword.is_some() {
        observations.extend(crate::game::storied::permanent_mutations(
            transaction.state(),
            context.pack,
            context.rules,
            transaction.validates_indexes(),
        )?);
    }
    if context.pack.ascend_keyword.is_some() && (observe_permanents || observe_ascend_resolving) {
        observations.extend(crate::game::ascend::after_event(
            transaction.state(),
            context.pack,
            context.rules,
            &event.kind,
            transaction.validates_indexes(),
        )?);
    }
    append_observation_events(transaction, context, event, staged, observations)?;
    if !transaction.state().effects().is_empty() {
        let ended = crate::game::duration_occurrence::after_event(
            transaction.state(),
            context.queries,
            &event.kind,
        )?;
        append_observation_events(transaction, context, event, staged, ended)?;
    }
    if let Some(prowl) = prowl {
        let grants = crate::game::prowl_history::record(transaction.state(), prowl)?;
        append_observation_events(transaction, context, event, staged, grants)?;
    }
    Ok(())
}

#[cold]
pub(super) fn stage_player_departures(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<EventSeq>,
    departures: &std::collections::BTreeMap<
        crate::state::GameInstanceId,
        std::collections::BTreeSet<PlayerId>,
    >,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mut events = Vec::new();
    for (game, departed) in departures {
        for phase in crate::game::player_departure::PHASES {
            let mutations = crate::game::player_departure::mutations(
                transaction.state(),
                context.pack,
                context.rules,
                *game,
                departed,
                phase,
            )?;
            if mutations.is_empty() {
                continue;
            }
            let staged = stage_boundary_events(
                transaction,
                &mut BoundaryContext {
                    opened_draw_step: None,
                    creations: Creations::default(),
                    pack: context.pack,
                    rules: context.rules,
                    queries: context.queries,
                    observed_triggers: context.observed_triggers,
                    source: RulesSource::Rule(crate::game::player_departure::RULE),
                    deferred_life_losses: None,
                    control_changes: None,
                    lifelink: Vec::new(),
                    tap_payers: Vec::new(),
                },
                cause,
                parent,
                mutations,
            )?;
            if let Some(last) = staged.last() {
                parent = Some(last.sequence);
                cause = CauseRef::Event(last.sequence);
            }
            events.extend(staged);
        }
    }
    Ok(events)
}

pub(super) fn stage_combat_membership(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    games: &[crate::state::GameInstanceId],
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mutations = crate::game::combat_membership::mutations(
        transaction.state(),
        context.pack,
        context.rules,
        games,
    )?;
    if mutations.is_empty() {
        return Ok(Vec::new());
    }
    stage_boundary_events(
        transaction,
        &mut BoundaryContext {
            opened_draw_step: None,
            creations: Creations::default(),
            pack: context.pack,
            rules: context.rules,
            queries: context.queries,
            observed_triggers: context.observed_triggers,
            source: RulesSource::Rule(crate::game::combat_membership::COMBAT_MEMBERSHIP_RULE),
            deferred_life_losses: None,
            control_changes: None,
            lifelink: Vec::new(),
            tap_payers: Vec::new(),
        },
        cause,
        parent,
        mutations,
    )
}

pub(super) enum BoundaryProgress {
    Complete(Vec<CommittedEvent>),
    Yielded(Box<BoundaryWork>),
    /// The state-based fixpoint reached rule 704.5j and needs its controller's
    /// choice before it can finish.
    LegendChoice(
        Box<BoundaryWork>,
        Box<crate::game::state_based_choice::Choice>,
    ),
}

/// How one resumed boundary slice ended.
pub(super) enum BoundaryAdvance {
    /// The slice used its budget; the caller retains the updated work.
    Yielded,
    Complete(Vec<CommittedEvent>),
    LegendChoice(Box<crate::game::state_based_choice::Choice>),
}

pub(super) struct BoundaryTransactionPlan {
    pub(super) meta: MagicCommandMeta,
    pub(super) source: RulesSource,
    pub(super) initial_prefixes: Vec<Vec<InitialMutation>>,
    pub(super) initial: InitialPlan,
    pub(super) priority_holder: Option<PlayerId>,
    pub(super) work_budget: u32,
    pub(super) execution_mode: ExecutionMode,
}

impl MagicEngine {
    pub(super) fn pending_work_receipt(&self) -> Option<&super::StoredOutcome> {
        let work = self.boundary_work.as_deref()?;
        let mut owners = self.idempotency.values().filter(|stored| {
            stored.outcome == MagicOutcome::WorkYield(pending_work(work))
                && (MagicCommandMeta {
                    // Resolution can advance the execution revision, and a cast
                    // during it names its caster, while the work keeps the
                    // original command's receipt identity.
                    base_revision: work.meta.base_revision,
                    player: work.meta.player,
                    ..stored.meta
                } == work.meta
                    || stored.resumes.iter().any(|answer| {
                        MagicCommandMeta {
                            base_revision: work.meta.base_revision,
                            ..answer.meta
                        } == work.meta
                    }))
        });
        let owner = owners.next()?;
        owners.next().is_none().then_some(owner)
    }
}

pub(super) fn validate_boundary_work(engine: &MagicEngine) -> Result<(), EngineFault> {
    if engine.work_budget == 0 || engine.work_budget > MAXIMUM_BOUNDARY_WORK_BUDGET {
        return Err(EngineFault::ZeroStateBasedWorkBudget);
    }
    let Some(work) = engine.boundary_work.as_deref() else {
        return if engine
            .idempotency
            .values()
            .any(|stored| matches!(stored.outcome, MagicOutcome::WorkYield(_)))
        {
            Err(EngineFault::InFlightFenceMismatch)
        } else {
            Ok(())
        };
    };
    work.frame.validate_for(&work.working_state)?;
    let pending = pending_work(work);
    let stored = engine
        .pending_work_receipt()
        .ok_or(EngineFault::InFlightFenceMismatch)?;
    if engine.in_flight.is_some()
        || stored.outcome != MagicOutcome::WorkYield(pending)
        || work.meta.match_id != engine.match_id()
        || (work.meta.base_revision != engine.state.revision
            && !engine.batches.iter().any(|batch| {
                batch.actor == work.meta.actor
                    && batch.command == work.meta.command_id
                    && batch.revision == engine.state.revision
            }))
        || work.working_state.header != engine.state.header
        || work.working_state.revision != engine.state.revision
        || work.working_state.next_transaction != engine.state.next_transaction
        || !matches!(
            work.stage,
            BoundaryStage::StateBasedActions
                | BoundaryStage::SubgameReturn
                | BoundaryStage::Evaluation
        )
        || (work.stage == BoundaryStage::SubgameReturn
            && !has_pending_return(&work.working_state, &engine.pack))
        || (work.completed_iterations == 0 && work.stage == BoundaryStage::StateBasedActions)
        || work.completed_slices == 0
        || work.work_budget == 0
        || work.work_budget != engine.work_budget
        || u64::from(work.work_budget)
            .checked_mul(work.completed_slices)
            .is_none_or(|limit| work.completed_iterations > limit)
        || (work.events.is_empty() && work.stage != BoundaryStage::Evaluation)
        || (work.stage == BoundaryStage::Evaluation && work.observed_through.is_some())
        || work
            .observed_through
            .is_some_and(|sequence| !work.events.iter().any(|event| event.sequence == sequence))
        || work.events.len() > MAXIMUM_BOUNDARY_EVENTS
        || work.events.last().map(|event| event.sequence) != work.parent
        || work
            .events
            .first()
            .is_some_and(|event| event.provenance.cause != CauseRef::Command(work.meta.command_id))
        || work
            .events
            .iter()
            .any(|event| event.provenance.transaction != engine.state.next_transaction)
        || work.observed_triggers.iter().any(|trigger| {
            engine.pack.catalog().ability(trigger.ability).is_none()
                || (trigger.program != crate::game::query::CORE_SPELL_PROGRAM
                    && engine.pack.catalog().program(trigger.program).is_none())
                || !work
                    .working_state
                    .flow_context(trigger.address)
                    .is_ok_and(|context| {
                        context.instance().players.contains_key(&trigger.controller)
                    })
                || !work
                    .events
                    .iter()
                    .any(|event| event.sequence == trigger.caused_by)
        })
    {
        return Err(EngineFault::InFlightFenceMismatch);
    }
    crate::game::resolution_evaluation::validate_work(engine, work)?;
    let maximum_entries = work
        .events
        .len()
        .checked_mul(3)
        .and_then(|count| count.checked_add(1))
        .ok_or(EngineFault::EventApply)?;
    let mut replayed = engine.state.clone();
    let mut transaction = EventTransaction::new(&mut replayed, maximum_entries);
    for event in &work.events {
        crate::state::validate_pinned_event(transaction.state(), event, engine.pack.catalog())
            .map_err(event_apply)?;
        transaction
            .stage(event)
            .map_err(|error| event_apply((error, &event.kind)))?;
    }
    if transaction.state() != &work.working_state {
        return Err(EngineFault::InFlightFenceMismatch);
    }
    Ok(())
}

pub(super) fn advance_boundary_work(
    work: &mut BoundaryWork,
    queries: RulesEnvironment<'_>,
    execution_mode: ExecutionMode,
) -> Result<BoundaryAdvance, EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    work.frame.validate_for(&work.working_state)?;
    if work.stage != BoundaryStage::StateBasedActions {
        return Err(EngineFault::DecisionRouting);
    }
    let work_budget = usize::try_from(work.work_budget)
        .ok()
        .filter(|budget| *budget > 0)
        .ok_or(EngineFault::ZeroStateBasedWorkBudget)?;
    let mut events = std::mem::take(&mut work.events);
    let mut observed_triggers =
        restore_observed_triggers(pack, std::mem::take(&mut work.observed_triggers))?;
    let mut transaction = transaction(
        &mut work.working_state,
        MAXIMUM_EVENT_TRANSACTION_ENTRIES,
        execution_mode,
    );
    let mut context = BoundaryContext {
        opened_draw_step: None,
        creations: Creations::default(),
        pack,
        rules,
        queries,
        observed_triggers: &mut observed_triggers,
        source: RulesSource::Rule(state_based::STATE_BASED_RULE),
        deferred_life_losses: None,
        control_changes: None,
        lifelink: Vec::new(),
        tap_payers: Vec::new(),
    };
    let continuation = StateBasedContinuation {
        parent: work.parent.ok_or(EngineFault::EmptyEventTransaction)?,
        observed_through: work.observed_through,
        completed_iterations: work.completed_iterations,
    };
    let progress = advance_boundary_slice(
        &mut transaction,
        &mut context,
        &mut events,
        continuation,
        work_budget,
        BoundaryPass {
            initial: false,
            checked: execution_mode == ExecutionMode::Checked,
            turn_start: work
                .frame
                .turn_start
                .map(|turn| (turn.player, turn.untapped_lands)),
        },
    )?;
    let (next, stage) = match progress {
        ChoiceProgress::Complete(next)
        | ChoiceProgress::Awaiting {
            continuation: next,
            choice: Suspension::TriggerPlacement,
        } => {
            return complete_boundary_transaction(
                transaction,
                queries,
                BoundaryTail {
                    events,
                    observed_triggers,
                    turn_start: work
                        .frame
                        .turn_start
                        .map(|turn| (turn.player, turn.untapped_lands)),
                    parent: next.parent,
                    observed_through: next.observed_through,
                    priority_holder: work.frame.priority_holder,
                },
            )
            .map(BoundaryAdvance::Complete);
        }
        ChoiceProgress::Awaiting {
            continuation,
            choice: Suspension::Legend(group),
        } => {
            transaction.persist_slice();
            work.events = events;
            work.observed_triggers = observed_triggers
                .into_iter()
                .map(boundary_observed_trigger)
                .collect();
            work.parent = Some(continuation.parent);
            work.observed_through = continuation.observed_through;
            return Ok(BoundaryAdvance::LegendChoice(group));
        }
        ChoiceProgress::Awaiting {
            continuation,
            choice: Suspension::SubgameReturn,
        } => (continuation, BoundaryStage::SubgameReturn),
        ChoiceProgress::Yielded(next) => (next, BoundaryStage::StateBasedActions),
    };
    if events.len() > MAXIMUM_BOUNDARY_EVENTS {
        return Err(EngineFault::EventApply);
    }
    let slices = work
        .completed_slices
        .checked_add(1)
        .ok_or(EngineFault::StateBasedIterationOverflow)?;
    transaction.persist_slice();
    work.events = events;
    work.observed_triggers = observed_triggers
        .into_iter()
        .map(boundary_observed_trigger)
        .collect();
    work.parent = Some(next.parent);
    work.observed_through = next.observed_through;
    work.stage = stage;
    work.completed_iterations = next.completed_iterations;
    work.completed_slices = slices;
    Ok(BoundaryAdvance::Yielded)
}

fn has_pending_return(state: &MagicState, pack: &crate::CardPack) -> bool {
    crate::game::subgame_return::is_pending(state)
        && pack
            .ruleset()
            .capabilities()
            .contains(&vizier_rules::Capability::Subgames)
}

pub(super) fn stage_subgame_return(
    engine: &mut MagicEngine,
    work: &mut BoundaryWork,
) -> Result<(), EngineFault> {
    work.frame.validate_for(&work.working_state)?;
    let returned = crate::game::subgame_return::prepare(engine, work.working_state.clone())?
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut transaction = transaction(
        &mut work.working_state,
        MAXIMUM_EVENT_TRANSACTION_ENTRIES,
        engine.execution_mode,
    );
    let mut observed_triggers =
        restore_observed_triggers(&engine.pack, std::mem::take(&mut work.observed_triggers))?;
    let returned_initial = super::initial_mutations(returned.boundary);
    let staged = stage_initial_mutations(
        &mut transaction,
        engine.query_environment(),
        &mut observed_triggers,
        returned.source,
        CauseRef::Event(work.parent.ok_or(EngineFault::EmptyEventTransaction)?),
        returned_initial.mutations,
        &returned_initial.mana_activations,
    )?;
    if work
        .events
        .len()
        .checked_add(staged.events.len())
        .is_none_or(|count| count > MAXIMUM_BOUNDARY_EVENTS)
    {
        return Err(EngineFault::EventApply);
    }
    let parent = staged
        .events
        .last()
        .ok_or(EngineFault::EmptyEventTransaction)?
        .sequence;
    transaction.persist_slice();
    work.events.extend(staged.events);
    work.observed_triggers = observed_triggers
        .into_iter()
        .map(boundary_observed_trigger)
        .collect();
    work.frame = crate::game::BoundaryGameFrame {
        address: work.working_state.active_flow_address(),
        turn_start: None,
        priority_holder: Some(returned.priority),
    };
    work.parent = Some(parent);
    work.stage = BoundaryStage::StateBasedActions;
    Ok(())
}

pub(super) fn pending_work(work: &BoundaryWork) -> PendingWork {
    PendingWork {
        stage: work.stage,
        completed_iterations: work.completed_iterations,
        completed_slices: work.completed_slices,
    }
}

fn boundary_observed_trigger(trigger: triggers::ObservedTrigger) -> BoundaryObservedTrigger {
    BoundaryObservedTrigger {
        address: trigger.address,
        ability: trigger.ability.id,
        program: triggers::resolution_program(&trigger.ability),
        source: trigger.source,
        controller: trigger.controller,
        caused_by: trigger.caused_by,
        captured: trigger.captured,
    }
}

fn restore_observed_triggers(
    pack: &crate::CardPack,
    records: Vec<BoundaryObservedTrigger>,
) -> Result<Vec<triggers::ObservedTrigger>, EngineFault> {
    records
        .into_iter()
        .map(|record| {
            let mut ability = pack
                .catalog()
                .ability(record.ability)
                .cloned()
                .ok_or(EngineFault::AbilityDefinition)?;
            ability.programs.resolution = Some(record.program);
            Ok(triggers::ObservedTrigger {
                address: record.address,
                ability,
                source: record.source,
                controller: record.controller,
                caused_by: record.caused_by,
                captured: record.captured,
            })
        })
        .collect()
}

pub(super) fn run_state_based_transaction(
    state: &mut MagicState,
    queries: RulesEnvironment<'_>,
    plan: BoundaryTransactionPlan,
) -> Result<BoundaryProgress, EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    let work_budget = usize::try_from(plan.work_budget)
        .ok()
        .filter(|budget| *budget > 0)
        .ok_or(EngineFault::ZeroStateBasedWorkBudget)?;
    let mut transaction = transaction(
        state,
        MAXIMUM_EVENT_TRANSACTION_ENTRIES,
        plan.execution_mode,
    );
    let mut observed_triggers = Vec::new();
    let span_initial = crate::state::profile::span("tx_stage_initial");
    let mut cause = CauseRef::Command(plan.meta.command_id);
    let mut prefix_events = Vec::new();
    for prefix in plan.initial_prefixes {
        let staged = stage_initial_mutations(
            &mut transaction,
            queries,
            &mut observed_triggers,
            plan.source.clone(),
            cause,
            prefix,
            &plan.initial.mana_activations,
        )?;
        if let Some(last) = staged.events.last() {
            cause = CauseRef::Event(last.sequence);
        }
        prefix_events.extend(staged.events);
    }
    let StagedInitial {
        mut events,
        turn_start,
        priority_holder,
    } = super::initial::stage_initial_mutations_with_buffer(
        &mut transaction,
        queries,
        &mut observed_triggers,
        plan.source,
        cause,
        plan.initial.mutations,
        super::super::search_history::take_event_buffer(plan.execution_mode),
        plan.initial.lifelink,
        &plan.initial.mana_activations,
    )?;
    if !prefix_events.is_empty() {
        prefix_events.append(&mut events);
        events = prefix_events;
    }
    drop(span_initial);
    let span_triggers = crate::state::profile::span("tx_triggers");
    let priority_holder = priority_holder.or(plan.priority_holder);
    if !observed_triggers.is_empty() {
        trigger_condition::retain_intervening_triggers(
            transaction.state(),
            queries,
            &mut observed_triggers,
        )?;
    }
    if (queries.pack.has_mana_activation_triggers() || !transaction.state().effects().is_empty())
        && (!plan.initial.mana_activations.is_empty()
            || events.iter().any(|event| {
                matches!(
                    &event.kind,
                    MagicEventKind::ObjectCreated { object, .. }
                        if matches!(object.role, crate::state::ObjectRole::StackAbility(_))
                )
            }))
    {
        mana_activation_triggers::collect(
            transaction.state(),
            queries,
            &plan.initial.mana_activations,
            &events,
            &mut observed_triggers,
        )?;
    }
    drop(span_triggers);
    let parent = events
        .last()
        .map(|event| event.sequence)
        .ok_or(EngineFault::EmptyEventTransaction)?;
    let continuation = StateBasedContinuation {
        parent,
        observed_through: None,
        completed_iterations: 0,
    };
    let span_state_based = crate::state::profile::span("tx_state_based");
    let mut context = BoundaryContext {
        opened_draw_step: None,
        creations: Creations::default(),
        pack,
        rules,
        queries,
        observed_triggers: &mut observed_triggers,
        source: RulesSource::Rule(state_based::STATE_BASED_RULE),
        deferred_life_losses: None,
        control_changes: None,
        lifelink: Vec::new(),
        tap_payers: Vec::new(),
    };
    let progress = advance_boundary_slice(
        &mut transaction,
        &mut context,
        &mut events,
        continuation,
        work_budget,
        BoundaryPass {
            initial: true,
            checked: plan.execution_mode == ExecutionMode::Checked,
            turn_start,
        },
    )?;
    drop(span_state_based);
    let _span_complete = crate::state::profile::span("tx_complete");
    let mut legend_choice = None;
    let (value, phase) = match progress {
        ChoiceProgress::Complete(value)
        | ChoiceProgress::Awaiting {
            continuation: value,
            choice: Suspension::TriggerPlacement,
        } => {
            return complete_boundary_transaction(
                transaction,
                queries,
                BoundaryTail {
                    events,
                    observed_triggers,
                    turn_start,
                    parent: value.parent,
                    observed_through: value.observed_through,
                    priority_holder,
                },
            )
            .map(BoundaryProgress::Complete);
        }
        ChoiceProgress::Awaiting {
            continuation,
            choice: Suspension::Legend(group),
        } => {
            legend_choice = Some(group);
            (continuation, BoundaryStage::StateBasedActions)
        }
        ChoiceProgress::Awaiting {
            continuation,
            choice: Suspension::SubgameReturn,
        } => (continuation, BoundaryStage::SubgameReturn),
        ChoiceProgress::Yielded(value) => (value, BoundaryStage::StateBasedActions),
    };
    if events.len() > MAXIMUM_BOUNDARY_EVENTS {
        return Err(EngineFault::EventApply);
    }
    let work = Box::new(BoundaryWork {
        meta: plan.meta,
        working_state: transaction.state().clone(),
        events,
        observed_triggers: observed_triggers
            .into_iter()
            .map(boundary_observed_trigger)
            .collect(),
        frame: crate::game::BoundaryGameFrame {
            address: transaction.state().active_flow_address(),
            turn_start: turn_start.map(|(player, untapped_lands)| BoundaryTurnStart {
                player,
                untapped_lands,
            }),
            priority_holder,
        },
        parent: Some(value.parent),
        observed_through: value.observed_through,
        stage: phase,
        completed_iterations: value.completed_iterations,
        completed_slices: 1,
        work_budget: u32::try_from(work_budget)
            .map_err(|_| EngineFault::StateBasedIterationOverflow)?,
        evaluation: None,
    });
    Ok(match legend_choice {
        Some(group) => BoundaryProgress::LegendChoice(work, group),
        None => BoundaryProgress::Yielded(work),
    })
}

/// Commits a paused boundary's events and opens the legend-rule choice.
///
/// The staged events commit first so the deciding player answers against the
/// permanents the boundary actually produced. Observed triggers stay queued:
/// they wait for the next time a player would receive priority, which is after
/// the surviving permanent is chosen and the fixpoint finishes.
pub(super) fn commit_state_based_choice(
    engine: &mut MagicEngine,
    mut work: BoundaryWork,
    group: &crate::game::state_based_choice::Choice,
) -> MagicOutcome {
    let base_revision = engine.state.revision;
    let Some(chooser) = engine
        .rules_query()
        .surviving_rule_chooser(group.controller)
    else {
        return super::faulted(EngineFault::DecisionRouting);
    };
    // The entry questions of a return need the committed state.
    let returning = matches!(
        group.action,
        crate::game::state_based_choice::Action::ReturnEntry
    );
    let stage = match (!returning).then(|| group.stage()).transpose() {
        Ok(stage) => stage,
        Err(error) => return super::faulted(error),
    };
    let priority_holder = work.frame.priority_holder;
    let result = (|| {
        let mut journal = transaction(
            &mut work.working_state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            engine.execution_mode,
        );
        let mut tail = BoundaryTail {
            observed_through: work.observed_through,
            events: work.events,
            observed_triggers: restore_observed_triggers(&engine.pack, work.observed_triggers)?,
            turn_start: work
                .frame
                .turn_start
                .map(|turn| (turn.player, turn.untapped_lands)),
            parent: work.parent.ok_or(EngineFault::EmptyEventTransaction)?,
            priority_holder: None,
        };
        collect_turn_transition_triggers(&mut journal, engine.query_environment(), &mut tail)?;
        enqueue_observed_triggers(&mut journal, engine.query_environment(), &mut tail)?;
        // Commit the priority grant this boundary had already chosen. Nobody
        // can use it while the choice is pending, and the continuation then
        // reproduces it instead of inventing a new holder. Waiting triggers
        // stay queued: rule 704.3 places them only after the state-based
        // actions finish.
        if let Some(priority) = boundary_priority(journal.state(), priority_holder, false)? {
            let mut ignored = Vec::new();
            let mut context = BoundaryContext {
                opened_draw_step: None,
                creations: Creations::default(),
                pack: &engine.pack,
                rules: &engine.characteristic_rules,
                queries: engine.query_environment(),
                observed_triggers: &mut ignored,
                source: RulesSource::Rule(state_based::STATE_BASED_RULE),
                deferred_life_losses: None,
                control_changes: None,
                lifelink: Vec::new(),
                tap_payers: Vec::new(),
            };
            let staged = stage_boundary_events(
                &mut journal,
                &mut context,
                CauseRef::Event(tail.parent),
                Some(tail.parent),
                vec![priority],
            )?;
            tail.parent = staged
                .last()
                .map(|event| event.sequence)
                .ok_or(EngineFault::EmptyEventTransaction)?;
            tail.events.extend(staged);
        }
        let cursor = journal
            .commit_with(|state| {
                stage
                    .map(|stage| {
                        crate::game::in_flight::InFlightAction::after_boundary(
                            state,
                            work.meta,
                            crate::game::in_flight::InFlightSubject::TurnBoundary,
                            chooser,
                            stage,
                        )
                    })
                    .transpose()
                    .map_err(|_| crate::state::EventApplyError::Precondition)
            })
            .map_err(event_apply)?;
        Ok((cursor, tail.events))
    })();
    let (cursor, events) = match result {
        Ok(value) => value,
        Err(error) => return super::faulted(error),
    };
    engine.state = work.working_state;
    engine.in_flight = cursor;
    let unasked = match returning
        .then(|| crate::game::linked_exile::entry::open(engine, work.meta))
        .transpose()
    {
        Ok(value) => value.flatten(),
        Err(error) => return super::faulted(error),
    };
    let outcome = engine.accept_events(work.meta, base_revision, events);
    // The cards had nothing to ask after all.
    if let Some(events) = unasked
        && outcome.accepted_boundary()
    {
        return crate::game::linked_exile::entry::commit(engine, work.meta, events);
    }
    // The command that reached this boundary now waits for the first answer.
    if returning
        && matches!(outcome, MagicOutcome::Committed(_))
        && let Some(pending) = crate::game::resolution_evaluation::entry_choice_pending(engine)
    {
        return pending;
    }
    if matches!(outcome, MagicOutcome::Committed(_))
        && let Some(pending) = engine.pending_replacement_decision()
    {
        return MagicOutcome::SuspendedReplacement(pending);
    }
    outcome
}

struct BoundaryTail {
    observed_through: Option<EventSeq>,
    events: Vec<CommittedEvent>,
    observed_triggers: Vec<triggers::ObservedTrigger>,
    turn_start: Option<(PlayerId, CheckedI64)>,
    parent: EventSeq,
    priority_holder: Option<PlayerId>,
}

pub(super) fn run_resolution_pause_transaction(
    state: &mut MagicState,
    queries: RulesEnvironment<'_>,
    plan: BoundaryTransactionPlan,
    mut decision: super::ResolutionDecision,
) -> Result<(Vec<CommittedEvent>, crate::game::in_flight::InFlightAction), EngineFault> {
    let BoundaryTransactionPlan {
        meta,
        source,
        initial,
        priority_holder,
        execution_mode,
        ..
    } = plan;
    if priority_holder.is_some() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let InitialPlan {
        mutations,
        lifelink,
        mana_activations,
    } = initial;
    let mut transaction = transaction(state, MAXIMUM_EVENT_TRANSACTION_ENTRIES, execution_mode);
    let mut observed_triggers = Vec::new();
    let mut staged = super::initial::stage_initial_mutations_with_buffer(
        &mut transaction,
        queries,
        &mut observed_triggers,
        source.clone(),
        CauseRef::Command(meta.command_id),
        mutations,
        super::super::search_history::take_event_buffer(execution_mode),
        lifelink,
        &mana_activations,
    )?;
    let retained = super::resolution_pause::retain_payment_objects(
        queries.query(transaction.state()),
        &mut decision,
    )?;
    let withdrawn = super::resolution_pause::withdraw_priority(
        transaction.state(),
        queries.query(transaction.state()),
    );
    let adjustments: Vec<_> = retained.into_iter().chain(withdrawn).collect();
    if !adjustments.is_empty() {
        let mut context = BoundaryContext {
            opened_draw_step: None,
            creations: Creations::default(),
            pack: queries.pack,
            rules: queries.rules,
            queries,
            observed_triggers: &mut observed_triggers,
            source,
            deferred_life_losses: None,
            control_changes: None,
            lifelink: Vec::new(),
            tap_payers: Vec::new(),
        };
        let parent = staged.events.last().map(|event| event.sequence);
        let retained = stage_boundary_events(
            &mut transaction,
            &mut context,
            // The batch links each event to the one before it.
            parent.map_or(CauseRef::Command(meta.command_id), CauseRef::Event),
            parent,
            adjustments,
        )?;
        staged.events.extend(retained);
    }
    let resolving = transaction
        .state()
        .active_flow_context()
        .map_err(|_| EngineFault::StackObject)?
        .flow()
        .stack
        .resolving
        .clone();
    if staged.turn_start.is_some()
        || staged.priority_holder.is_some()
        || (resolving.is_none()
            && !(decision.subject == crate::game::in_flight::InFlightSubject::TurnBoundary
                && matches!(
                    decision.stage,
                    crate::game::in_flight::InFlightStage::ObjectGroupChoice {
                        kind: crate::ObjectGroupChoiceKind::MiracleReveal,
                        ..
                    }
                )))
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if (queries.pack.has_mana_activation_triggers() || !transaction.state().effects().is_empty())
        && (!mana_activations.is_empty()
            || staged.events.iter().any(|event| {
                matches!(
                    &event.kind,
                    MagicEventKind::ObjectCreated { object, .. }
                        if matches!(object.role, crate::state::ObjectRole::StackAbility(_))
                )
            }))
    {
        mana_activation_triggers::collect(
            transaction.state(),
            queries,
            &mana_activations,
            &staged.events,
            &mut observed_triggers,
        )?;
    }
    let parent = staged
        .events
        .last()
        .ok_or(EngineFault::EmptyEventTransaction)?
        .sequence;
    let mut tail = BoundaryTail {
        observed_through: None,
        events: staged.events,
        observed_triggers,
        turn_start: None,
        parent,
        priority_holder: None,
    };
    if resolving.is_none() {
        collect_turn_transition_triggers(&mut transaction, queries, &mut tail)?;
    }
    // Triggers wait until resolution finishes. No state-based actions or
    // priority window may intervene before the survivor answers.
    enqueue_observed_triggers(&mut transaction, queries, &mut tail)?;
    let continuation = transaction
        .commit_with(|state| {
            decision
                .into_cursor(state, meta)
                .map_err(|_| crate::state::EventApplyError::Precondition)
        })
        .map_err(event_apply)?;
    Ok((tail.events, continuation))
}

fn complete_boundary_transaction(
    mut transaction: EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    mut tail: BoundaryTail,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    let can_place_triggers = can_place_boundary_triggers(transaction.state());
    let placement_pending = can_place_triggers
        && crate::game::trigger_placement::has_pending(transaction.state(), pack)
        && crate::game::event_body::on_stack(queries.query(transaction.state())).is_none();
    if placement_pending {
        crate::game::trigger_placement::validate_decision_capacity(transaction.state())?;
    }
    let holder = tail.priority_holder.or_else(|| {
        crate::game::trigger_placement::priority_recipient(transaction.state()).filter(|_| {
            can_place_triggers
                && (placement_pending
                    || matches!(
                        transaction
                            .state()
                            .active_flow_context()
                            .expect("active flow")
                            .flow()
                            .priority,
                        PriorityState::TriggerPlacement { .. }
                    ))
        })
    });
    if let Some(priority) = boundary_priority(transaction.state(), holder, placement_pending)? {
        let source = RulesSource::Rule(state_based::STATE_BASED_RULE);
        let cause = CauseRef::Event(tail.parent);
        if !transaction.validates_indexes()
            && priority::isolated(transaction.state(), pack, rules, &priority)
        {
            let event = super::boundary_event(
                transaction.state(),
                source,
                cause,
                Some(tail.parent),
                priority,
            );
            transaction
                .stage(&event)
                .map_err(|error| event_apply((error, &event.kind)))?;
            tail.events.push(event);
        } else {
            let mut ignored_triggers = Vec::new();
            let mut context = BoundaryContext {
                opened_draw_step: None,
                creations: Creations::default(),
                pack,
                rules,
                queries,
                observed_triggers: &mut ignored_triggers,
                source,
                deferred_life_losses: None,
                control_changes: None,
                lifelink: Vec::new(),
                tap_payers: Vec::new(),
            };
            tail.events = super::stage_boundary_events_with_buffer(
                &mut transaction,
                &mut context,
                cause,
                Some(tail.parent),
                vec![priority],
                tail.events,
                None,
            )?;
        }
    }
    if transaction.validates_indexes()
        && !transaction
            .state()
            .validate_static_contribution_source_index(pack.catalog(), rules)
            .map_err(event_apply)?
    {
        return Err(event_apply("static contribution source index"));
    }
    transaction.commit().map_err(event_apply)?;
    Ok(tail.events)
}

fn can_place_boundary_triggers(state: &MagicState) -> bool {
    !crate::game::turn::opening_hands_pending(state)
        && !matches!(
            state.active_instance().status,
            crate::state::GameInstanceStatus::Complete { .. }
        )
}

pub(super) fn transaction(
    state: &mut MagicState,
    maximum_entries: usize,
    execution_mode: ExecutionMode,
) -> EventTransaction<'_> {
    match execution_mode {
        ExecutionMode::Production => EventTransaction::new_production(state, maximum_entries),
        ExecutionMode::Search => EventTransaction::new_disposable(state, maximum_entries),
        ExecutionMode::Checked => EventTransaction::new(state, maximum_entries),
    }
}

fn boundary_priority(
    state: &MagicState,
    holder: Option<PlayerId>,
    placement_pending: bool,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let child_complete = matches!(
        state.active_instance().status,
        crate::state::GameInstanceStatus::Complete { .. }
    );
    if holder.is_none() && !child_complete {
        return Ok(None);
    }
    let revision = state
        .revision
        .0
        .checked_add(1)
        .map(StateRevision)
        .ok_or(EngineFault::RevisionOverflow)?;
    let flow = crate::game::query::active_flow_id(state);
    let before = state
        .active_flow_context()
        .expect("active flow invariant")
        .flow()
        .priority
        .clone();
    let after = if matches!(state.status, MatchStatus::Ended { .. }) || child_complete {
        PriorityState::Unavailable
    } else {
        let Some(holder) = holder else {
            return Ok(None);
        };
        let Some(holder) = crate::game::player_departure::priority_recipient(
            state,
            state.active_game_id(),
            holder,
        ) else {
            // Every player has lost before state-based actions finish the draw.
            return Ok((before != PriorityState::Unavailable).then_some(
                MagicEventKind::PriorityChanged {
                    game: state.active_game_id(),
                    flow,
                    before,
                    after: PriorityState::Unavailable,
                },
            ));
        };
        if placement_pending {
            PriorityState::TriggerPlacement { holder }
        } else {
            PriorityState::Window {
                holder,
                started_with: holder,
                passed: Vec::new(),
                revision,
            }
        }
    };
    Ok(
        (before != after).then_some(MagicEventKind::PriorityChanged {
            game: state.active_game_id(),
            flow,
            before,
            after,
        }),
    )
}

#[cfg(test)]
#[path = "boundary_trigger_program_tests.rs"]
mod trigger_program_tests;

/// Persist observed transitions after all original writes in the prepared group.
pub(super) fn flush_control_changes(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let pending = context.control_changes.take().unwrap_or_default();
    let changes = crate::game::control_continuity::finish(transaction.state(), pending);
    if changes.is_empty() {
        return Ok(Vec::new());
    }
    stage_observation_removals(transaction, context, cause, parent, changes)
}

/// Continue the existing event chain when releasing deferred observer writes.
pub(super) fn flush_control_changes_after_events(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    events: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    let (cause, parent) = events.last().map_or((cause, parent), |event| {
        (CauseRef::Event(event.sequence), Some(event.sequence))
    });
    events.extend(flush_control_changes(transaction, context, cause, parent)?);
    Ok(())
}
