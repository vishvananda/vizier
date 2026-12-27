//! CR 514.3: a trigger or a state-based action during cleanup requires
//! priority and another cleanup.
use super::command::{BoundaryPlan, faulted};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{EffectKind, PhaseKind, RuleTag, RulesSource, StepKind};

const CLEANUP_PRIORITY_RULE: RuleTag = RuleTag(514_003);

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cleanup: &[super::in_flight::ObjectGroupSelection],
) -> Option<MagicOutcome> {
    match plan(engine, cleanup) {
        Ok(None) => None,
        Err(error) => Some(faulted(error)),
        Ok(Some(plan)) => {
            let suspended = engine.in_flight.take();
            let active = engine.priority_starter();
            let outcome = engine.commit_with_state_based_plan(
                meta,
                RulesSource::Rule(CLEANUP_PRIORITY_RULE),
                plan,
                active,
            );
            if !outcome.accepted_boundary() {
                engine.in_flight = suspended;
            }
            Some(outcome)
        }
    }
}

fn plan(
    engine: &MagicEngine,
    cleanup: &[super::in_flight::ObjectGroupSelection],
) -> Result<Option<BoundaryPlan>, EngineFault> {
    let before = engine.active_flow().turn.clone();
    let mut after = super::turn::with_part(&before, PhaseKind::Ending, Some(StepKind::Cleanup))?;
    after.cleanup_iteration = before
        .cleanup_iteration
        .checked_add(1)
        .ok_or(EngineFault::StepOrdinalOverflow)?;
    let mut events = Vec::new();
    let transition = engine.push_turn_transition(&mut events, before, after);
    let scheduled =
        super::schedule::plan_boundary(engine.rules_query(), &transition, engine.state.next_event)?;
    // The expiration of a control effect can create a delayed trigger
    // during cleanup. Only preview the unscheduled path while a control
    // watcher is live, using the same reducer and trigger collector as commit.
    let watches_control = scheduled.observed.is_empty()
        && ((!engine.state.effects().is_empty()
            && engine.rules_query().effects().any(|(_, effect)| {
                matches!(&effect.kind, EffectKind::DelayedTrigger(trigger)
                    if trigger.event_kind == super::schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE)
            }))
            || super::triggers::has_printed_watcher(&engine.rules_query())?);
    // A trigger can wait here only after an effect ended the turn (724.1f).
    let waiting = !engine.active_flow().pending_triggers.is_empty();
    let requests = super::hand_size::cleanup_zone_changes(engine, cleanup)?;
    // A discard of the hand size can trigger too (rules 514.1 and 514.3a).
    let unscheduled = scheduled.observed.is_empty();
    // An effect that ends can leave a state-based action to perform.
    let mut ended = Vec::new();
    engine.append_duration_expirations(&engine.state, &transition, &mut ended);
    if unscheduled && !watches_control && !waiting && requests.is_empty() && ended.is_empty() {
        return Ok(None);
    }
    engine.cleanup_turn_facts(&transition, &mut events);
    if !unscheduled {
        engine.append_scheduled_boundary(&transition, &mut events)?;
    }
    let plan = BoundaryPlan {
        before: events,
        zone_change_batches: vec![requests],
        ..BoundaryPlan::default()
    };
    if unscheduled
        && !waiting
        && !engine.rule_boundary_would_act(CLEANUP_PRIORITY_RULE, plan.clone())?
    {
        return Ok(None);
    }
    Ok(Some(plan))
}
