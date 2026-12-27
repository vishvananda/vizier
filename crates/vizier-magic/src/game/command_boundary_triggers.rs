//! Deferred observations and one APNAP trigger-placement pass.
use super::{
    BoundaryContext, BoundaryTail, BoundaryTransition, CauseRef, Creations, EngineFault,
    EventTransaction, MAXIMUM_BOUNDARY_EVENTS, MagicEventKind, RulesEnvironment, RulesSource,
    can_place_boundary_triggers, stage_boundary_events, state_based, triggers,
};
use crate::game::trigger_rule;

/// Waiting-work hook used only after the common driver finds a stable batch.
pub(super) fn prepare_boundary_triggers(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    tail: &mut BoundaryTail,
    resume_pass: bool,
) -> Result<bool, EngineFault> {
    if !can_place_boundary_triggers(transaction.state()) {
        enqueue_observed_triggers(transaction, queries, tail)?;
        return Ok(false);
    }
    if resume_pass {
        enqueue_observed_triggers(transaction, queries, tail)?;
    } else {
        materialize_boundary_triggers(transaction, queries, tail)?;
    }
    place_boundary_triggers(transaction, queries, tail, resume_pass)
}

fn materialize_boundary_triggers(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    tail: &mut BoundaryTail,
) -> Result<(), EngineFault> {
    collect_turn_transition_triggers(transaction, queries, tail)?;
    let observed = tail.observed_triggers.len();
    let unobserved = tail.events.partition_point(|event| {
        tail.observed_through
            .is_some_and(|sequence| event.sequence <= sequence)
    });
    crate::game::suspend::collect_last_removed(
        queries.query(transaction.state()),
        &tail.events[unobserved..],
        &mut tail.observed_triggers,
    );
    crate::game::counter_removal_trigger::collect_in_exile(
        queries.query(transaction.state()),
        &tail.events[unobserved..],
        &mut tail.observed_triggers,
    )?;
    crate::game::plot::collect_plotted(
        queries.query(transaction.state()),
        &tail.events[unobserved..],
        &mut tail.observed_triggers,
    );
    triggers::collect_state_triggers(
        queries.query(transaction.state()),
        tail.parent,
        &mut tail.observed_triggers,
        transaction.validates_indexes(),
    )?;
    trigger_rule::apply_uncaused(
        queries.query(transaction.state()),
        &mut tail.observed_triggers,
        observed,
    )?;
    tail.observed_through = tail.events.last().map(|event| event.sequence);
    enqueue_observed_triggers(transaction, queries, tail)
}

/// Observes the turn transition this boundary staged.
///
/// A boundary that pauses for a rules decision keeps this observation: its
/// continuation stages no `TurnChanged` event and could not recover it.
pub(super) fn collect_turn_transition_triggers(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    tail: &mut BoundaryTail,
) -> Result<(), EngineFault> {
    let observed = tail.observed_triggers.len();
    for event in tail.events.iter().filter(|event| {
        tail.observed_through
            .is_none_or(|sequence| event.sequence > sequence)
    }) {
        if let MagicEventKind::TurnChanged {
            game,
            flow,
            before,
            after,
        } = &event.kind
            && *game == transaction.state().active_game_id()
            && *flow == transaction.state().active_flow_address().flow
        {
            let transition = BoundaryTransition::between(before, after);
            triggers::collect_boundary_triggers(
                queries.query(transaction.state()),
                triggers::BoundaryTriggerObservation {
                    transition: &transition,
                    caused_by: event.sequence,
                    turn_start: tail.turn_start,
                },
                &mut tail.observed_triggers,
            )?;
        }
    }
    trigger_rule::apply_uncaused(
        queries.query(transaction.state()),
        &mut tail.observed_triggers,
        observed,
    )
}

pub(super) fn enqueue_observed_triggers(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    tail: &mut BoundaryTail,
) -> Result<(), EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    crate::game::trigger_condition::retain_intervening_triggers(
        transaction.state(),
        queries,
        &mut tail.observed_triggers,
    )?;
    let mut trigger_mutations = crate::game::trigger_once_each_turn::admit_queued(
        transaction.state(),
        queries,
        &mut tail.observed_triggers,
    )?;
    trigger_mutations.extend(triggers::enqueue_triggers(
        transaction.state(),
        std::mem::take(&mut tail.observed_triggers),
    )?);
    if !trigger_mutations.is_empty() {
        let mut ignored_triggers = Vec::new();
        let mut context = BoundaryContext {
            opened_draw_step: None,
            creations: Creations::default(),
            pack,
            rules,
            queries,
            observed_triggers: &mut ignored_triggers,
            source: RulesSource::Rule(state_based::STATE_BASED_RULE),
            deferred_life_losses: None,
            control_changes: None,
            lifelink: Vec::new(),
            tap_payers: Vec::new(),
        };
        let staged = stage_boundary_events(
            transaction,
            &mut context,
            CauseRef::Event(tail.parent),
            Some(tail.parent),
            trigger_mutations,
        )?;
        tail.parent = staged
            .last()
            .map(|event| event.sequence)
            .ok_or(EngineFault::EmptyTriggerEvent)?;
        tail.events.extend(staged);
    }
    Ok(())
}

fn place_boundary_triggers(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    tail: &mut BoundaryTail,
    resume_pass: bool,
) -> Result<bool, EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    let mut placed =
        resume_pass || crate::game::trigger_placement::has_active_pass(transaction.state(), pack);
    loop {
        // Triggers observed while placing this pass wait until after the next
        // state-based check, even if this pass needed no player choices.
        if placed && !crate::game::trigger_placement::has_active_pass(transaction.state(), pack) {
            break;
        }
        let mutations = crate::game::trigger_placement::next_events(transaction.state(), queries)?;
        if mutations.is_empty() {
            break;
        }
        placed = true;
        if tail.events.len().saturating_add(mutations.len()) > MAXIMUM_BOUNDARY_EVENTS {
            return Err(EngineFault::EventApply);
        }
        let mut observed = Vec::new();
        let mut context = BoundaryContext {
            opened_draw_step: None,
            creations: Creations::default(),
            pack,
            rules,
            queries,
            observed_triggers: &mut observed,
            source: RulesSource::Rule(state_based::STATE_BASED_RULE),
            deferred_life_losses: None,
            control_changes: None,
            lifelink: Vec::new(),
            tap_payers: Vec::new(),
        };
        let staged = stage_boundary_events(
            transaction,
            &mut context,
            CauseRef::Event(tail.parent),
            Some(tail.parent),
            mutations,
        )?;
        tail.parent = staged
            .last()
            .ok_or(EngineFault::EmptyTriggerEvent)?
            .sequence;
        tail.events.extend(staged);
        let mut queued = crate::game::trigger_once_each_turn::admit_queued(
            transaction.state(),
            queries,
            &mut observed,
        )?;
        queued.extend(triggers::enqueue_triggers(transaction.state(), observed)?);
        if !queued.is_empty() {
            let mut ignored = Vec::new();
            let mut context = BoundaryContext {
                opened_draw_step: None,
                creations: Creations::default(),
                pack,
                rules,
                queries,
                observed_triggers: &mut ignored,
                source: RulesSource::Rule(state_based::STATE_BASED_RULE),
                deferred_life_losses: None,
                control_changes: None,
                lifelink: Vec::new(),
                tap_payers: Vec::new(),
            };
            let staged = stage_boundary_events(
                transaction,
                &mut context,
                CauseRef::Event(tail.parent),
                Some(tail.parent),
                queued,
            )?;
            tail.parent = staged
                .last()
                .ok_or(EngineFault::EmptyTriggerEvent)?
                .sequence;
            tail.events.extend(staged);
        }
    }
    Ok(placed)
}
