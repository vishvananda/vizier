//! Typed continuation for resolution instructions repeated from captured input.

use vizier_content_magic::{AbilityDefinition, TriggerCapture};
use vizier_core::ObjectId;

use super::{EngineFault, MagicCommandMeta, MagicEngine, ResolutionContext};
use crate::state::{MagicEventKind, ObjectRole, StackAbilityState, TypedValue, VariableId};

// Resolution variables are allocated from zero upward. High reserved values
// are engine-owned continuation state, as in combat target payment.
const PROGRESS: VariableId = VariableId(u32::MAX - 2);

fn progress(
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Result<Option<(i64, i64)>, EngineFault> {
    if definition.resolution_payment.is_none() {
        return Ok(None);
    }
    let Some(trigger) = definition.trigger.as_ref() else {
        return Ok(None);
    };
    let Some(capture) = trigger
        .captures
        .iter()
        .position(|capture| *capture == TriggerCapture::LifeLost)
    else {
        return Ok(None);
    };
    let Some(TypedValue::Integer(total)) = ability.captured.get(capture) else {
        return Err(EngineFault::AbilityDefinition);
    };
    let completed = ability
        .choices
        .variables
        .get(&PROGRESS)
        .copied()
        .unwrap_or(vizier_core::CheckedI64::ZERO);
    if total.get() <= 0 || completed.get() < 0 || completed >= *total {
        return Err(EngineFault::AbilityDefinition);
    }
    Ok(Some((completed.get(), total.get())))
}

pub(super) fn advance(
    object: ObjectId,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    context: &mut ResolutionContext,
) -> Result<(), EngineFault> {
    let Some((completed, total)) = progress(ability, definition)? else {
        return Ok(());
    };
    if completed + 1 >= total {
        return Ok(());
    }
    let before = ability.choices.clone();
    let mut after = before.clone();
    after.variables.insert(PROGRESS, (completed + 1).into());
    context.finalize = false;
    context.progress_change = Some(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before),
        after: Box::new(after),
    });
    Ok(())
}

pub(in crate::game) fn begin_pending(engine: &mut MagicEngine, meta: MagicCommandMeta) -> bool {
    if engine.in_flight.is_some() {
        return false;
    }
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let Some(ability) = engine.rules_query().object(object).and_then(|object| {
        let ObjectRole::StackAbility(ability) = &object.role else {
            return None;
        };
        Some(ability.as_ref().clone())
    }) else {
        return false;
    };
    if !ability.choices.variables.contains_key(&PROGRESS) {
        return false;
    }
    let Some(definition) = engine.pack.catalog().ability(ability.definition) else {
        return false;
    };
    if !matches!(progress(&ability, definition), Ok(Some(_))) {
        return false;
    }
    let mut meta = meta;
    meta.base_revision = engine.state.revision;
    let _ = engine.resolve_stack_ability(meta, object, &ability);
    true
}
