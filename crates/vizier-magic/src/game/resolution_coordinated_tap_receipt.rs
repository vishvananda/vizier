//! Public evidence of the simultaneous tap batch before the Plains choices.

use std::collections::BTreeSet;

use vizier_core::ObjectId;
use vizier_rules::{ActionKind, ResourceSequenceMode, inspect_invocations};

use super::super::super::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, CoordinatedLandSelectionTappedCreature, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, StackChoices, TargetRef, VariableId,
};

const TAP_COUNT: VariableId = VariableId(u32::MAX - 8192);

fn choices(engine: &MagicEngine, object: ObjectId) -> Option<&StackChoices> {
    match &engine.state.active_object(object)?.role {
        ObjectRole::StackAbility(ability) => Some(&ability.choices),
        ObjectRole::Spell(spell) => Some(&spell.choices),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

pub(in crate::game) fn public(
    engine: &MagicEngine,
    object: ObjectId,
    program: vizier_content_magic::ProgramId,
) -> Option<StackChoices> {
    if !engine.rules_query().is_resolving_object(object)
        || !engine
            .pack
            .verified_program(program)
            .is_some_and(|(program, _)| {
                inspect_invocations(program).actions.iter().any(|action| {
                    action.kind == ActionKind::EachPlayerResourceSequence
                        && super::super::requirements::resource_mode(action)
                            == Some(ResourceSequenceMode::CoordinatedTapAndLandDestruction)
                })
            })
    {
        return None;
    }
    let rows = recorded(engine, object).ok()??;
    let mut original = choices(engine, object)?.clone();
    original
        .ordered_objects
        .truncate(original.ordered_objects.len() - rows.len());
    original.variables.remove(&TAP_COUNT);
    Some(original)
}

fn recorded(engine: &MagicEngine, object: ObjectId) -> Result<Option<Vec<ObjectId>>, EngineFault> {
    let choices = choices(engine, object).ok_or(EngineFault::InvalidInFlightCursor)?;
    let Some(count) = choices.variables.get(&TAP_COUNT) else {
        return Ok(None);
    };
    let invalid = EngineFault::InvalidInFlightCursor;
    let count = usize::try_from(count.get()).map_err(|_| invalid)?;
    if count == 0 || choices.ordered_objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(invalid);
    }
    let mut seen = BTreeSet::new();
    let mut epoch = None;
    let mut recorded = Vec::with_capacity(count);
    let first = choices
        .ordered_objects
        .len()
        .checked_sub(count)
        .ok_or(invalid)?;
    for reference in &choices.ordered_objects[first..] {
        let ObjectReference::Live(id) = *reference else {
            return Err(invalid);
        };
        let Some(ObjectRole::Permanent(permanent)) =
            engine.state.active_object(id).map(|object| &object.role)
        else {
            return Err(invalid);
        };
        if !permanent.tapped
            || permanent.phased_out
            || !seen.insert(id)
            || epoch.is_some_and(|stamp| stamp != permanent.tap_state_epoch)
        {
            return Err(invalid);
        }
        epoch = Some(permanent.tap_state_epoch);
        recorded.push(id);
    }
    Ok(Some(recorded))
}

pub(in crate::game::resolution_evaluation) fn applied(
    engine: &MagicEngine,
    object: ObjectId,
    taps: &[CoordinatedLandSelectionTappedCreature],
) -> Result<bool, EngineFault> {
    let Some(recorded) = recorded(engine, object)? else {
        return Ok(false);
    };
    if !recorded.into_iter().eq(taps.iter().map(|row| row.creature)) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(true)
}

pub(in crate::game::resolution_evaluation) fn before_batch(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<MagicState>, EngineFault> {
    let Some(recorded) = recorded(engine, object)? else {
        return Ok(None);
    };
    let mut state = engine.state.clone();
    for id in recorded {
        let objects = state.objects_mut();
        let permanent = objects
            .get_mut(id)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let ObjectRole::Permanent(permanent) = &mut permanent.role else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        // Tap eligibility reads untapped characteristics. Durations locked to
        // this tap epoch also require the source to be tapped.
        permanent.tapped = false;
    }
    crate::state::forget_derived(&state);
    Ok(Some(state))
}

pub(super) fn tap(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    taps: &[CoordinatedLandSelectionTappedCreature],
) -> Result<
    (
        MagicState,
        super::super::InitialPlan,
        Vec<crate::state::CommittedEvent>,
    ),
    EngineFault,
> {
    let before = choices(view, object).ok_or(EngineFault::StackObject)?;
    if before.variables.contains_key(&TAP_COUNT)
        || before.ordered_objects.len().saturating_add(taps.len())
            > crate::MAX_ENUMERATED_OBJECT_POSITIONS
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut plan = super::super::resolution_prefix(view, object);
    let mut after = before.clone();
    for row in taps {
        let Some(MagicEventKind::PermanentChanged {
            object,
            before,
            after: tapped,
            ..
        }) = super::super::super::trigger_tapped::mutation(
            view.rules_query(),
            None,
            &TargetRef::Object(row.creature),
            true,
        )?
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        plan.before.push(MagicEventKind::PermanentChanged {
            object,
            before,
            after: tapped,
            tapped_by: Some(row.player),
        });
        after
            .ordered_objects
            .push(ObjectReference::Live(row.creature));
    }
    let count = i64::try_from(taps.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    after.variables.insert(TAP_COUNT, count.into());
    plan.before.push(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before.clone()),
        after: Box::new(after),
    });
    super::super::stage_prepared(view, object, cause, plan)
}

pub(in crate::game::resolution_evaluation) fn remove_departed(
    engine: &MagicEngine,
    object: ObjectId,
    departed: vizier_core::PlayerId,
    taps: &[CoordinatedLandSelectionTappedCreature],
) -> Result<MagicEventKind, EngineFault> {
    let before = choices(engine, object).ok_or(EngineFault::StackObject)?;
    let recorded = recorded(engine, object)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    if !recorded
        .iter()
        .copied()
        .eq(taps.iter().map(|tap| tap.creature))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut after = before.clone();
    after
        .ordered_objects
        .truncate(after.ordered_objects.len() - recorded.len());
    after.ordered_objects.extend(
        taps.iter().filter_map(|tap| {
            (tap.player != departed).then_some(ObjectReference::Live(tap.creature))
        }),
    );
    let count = taps.iter().filter(|tap| tap.player != departed).count();
    if count == 0 {
        after.variables.remove(&TAP_COUNT);
    } else {
        let count = i64::try_from(count).map_err(|_| EngineFault::InvalidInFlightChoices)?;
        after.variables.insert(TAP_COUNT, count.into());
    }
    Ok(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before.clone()),
        after: Box::new(after),
    })
}

pub(super) fn clear(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let before = choices(engine, object).ok_or(EngineFault::StackObject)?;
    let Some(recorded) = recorded(engine, object)? else {
        return Ok(None);
    };
    let mut after = before.clone();
    after.variables.remove(&TAP_COUNT);
    after
        .ordered_objects
        .truncate(after.ordered_objects.len() - recorded.len());
    Ok(Some(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before.clone()),
        after: Box::new(after),
    }))
}
