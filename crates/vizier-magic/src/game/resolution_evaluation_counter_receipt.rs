//! A single counter-change step publishes its result only after staging. The
//! result is how many counters the step added or removed.
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::evaluator::ProgramEffect;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{CommittedEvent, EvaluationValue, MagicEventKind, ProgramEvaluation, TargetRef};
use vizier_rules::{Operation, ProposalKind};

/// An explicit actor belongs to this counter receipt alone (rule 122.6).
/// Bind it before the reducer records or replaces the event. The normal
/// resolving-controller default applies to a proposal without an actor.
pub(super) fn attribute(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    effects: &[ProgramEffect],
    plan: &mut super::BoundaryPlan,
) -> Result<(), EngineFault> {
    let [ProgramEffect::CounterChange { target, .. }] = effects else {
        return Ok(());
    };
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some(Operation::ProposeEventWithResult {
        kind: ProposalKind::CounterChange,
        inputs,
        ..
    }) = evaluation.continuation.previous_instruction(program)
    else {
        return Ok(());
    };
    let [_, _, _, actor] = inputs.as_slice() else {
        return Ok(());
    };
    let Some(Some(EvaluationValue::Player(player))) = evaluation
        .continuation
        .registers
        .values
        .get(usize::from(actor.index))
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    for event in plan
        .before
        .iter_mut()
        .chain(&mut plan.middle)
        .chain(&mut plan.post_middle)
        .chain(&mut plan.after)
    {
        if let MagicEventKind::ObjectCounterChanged { object, by, .. } = event {
            if target != &TargetRef::Object(*object) || by.is_some() {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            *by = Some(*player);
        }
    }
    Ok(())
}

pub(super) fn observe(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    evaluation: &mut ProgramEvaluation,
    effects: &[ProgramEffect],
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let [
        ProgramEffect::CounterChange {
            target,
            counter_kind,
            amount,
        },
    ] = effects
    else {
        return Ok(());
    };
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    // The step that just ran stands in the root or in a nested block.
    let Some(Operation::ProposeEventWithResult {
        kind: ProposalKind::CounterChange,
        out,
        ..
    }) = evaluation.continuation.previous_instruction(program)
    else {
        return Ok(());
    };
    let kind = crate::game::source_counter::kind_id_from_runtime_tag(*counter_kind)
        .ok_or(EngineFault::ProgramEvaluation)?;
    // The first effect may open resolution for this exact stack object.
    // Later steps (including a second fused half) have no such prefix.
    let events = match events.split_first() {
        Some((event, rest))
            if matches!(&event.kind,
                MagicEventKind::StackResolvingChanged {
                    game, flow, before: None, after: Some(started), ..
                } if *game == engine.state.active_game_id()
                    && *flow == engine.active_flow_id() && *started == object
            ) =>
        {
            rest
        }
        _ => events,
    };
    // A pack that counts the resolutions of abilities records this one as the
    // resolution starts.
    let events = match events.split_first() {
        Some((event, rest)) if crate::game::ability_resolutions::is_record(&event.kind) => rest,
        _ => events,
    };
    // This step owns exactly one change. Refuse an ambiguous event batch
    // instead of adding unrelated changes to the amount changed. The history
    // that a pack keeps of the change is no second change.
    let mut owned = events.iter().filter(|event| {
        !matches!(
            event.kind,
            MagicEventKind::RulesHistoryChanged { .. }
                | MagicEventKind::RulesHistoryAppended { .. }
        )
    });
    let changed = match (owned.next(), owned.next()) {
        (None, _) => 0,
        (Some(event), None) => match (&event.kind, target) {
            (
                MagicEventKind::ObjectCounterChanged {
                    object,
                    kind: k,
                    before,
                    after,
                    ..
                },
                TargetRef::Object(id),
            ) if id == object && *k == kind => before
                .get()
                .checked_sub(after.get())
                .and_then(i64::checked_abs)
                .ok_or(EngineFault::ProgramEvaluation)?,
            (
                MagicEventKind::PlayerCounterChanged {
                    game,
                    player,
                    kind: k,
                    before,
                    after,
                },
                TargetRef::Player(id),
            ) if id == player && *k == kind && *game == engine.state.active_game_id() => before
                .get()
                .checked_sub(after.get())
                .and_then(i64::checked_abs)
                .ok_or(EngineFault::ProgramEvaluation)?,
            _ => return Err(EngineFault::InvalidResolutionEffect),
        },
        _ => return Err(EngineFault::InvalidResolutionEffect),
    };
    // A removal cannot exceed its instruction. A replacement can add more
    // counters than an instruction names (rule 614.1a).
    if *amount < 0 && changed > amount.saturating_neg() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let values = &mut evaluation.continuation.registers.values;
    let index = usize::from(out.index);
    if values.len() <= index {
        values.resize_with(index + 1, || None);
    }
    if values[index]
        .replace(EvaluationValue::Int(changed))
        .is_some()
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(())
}
