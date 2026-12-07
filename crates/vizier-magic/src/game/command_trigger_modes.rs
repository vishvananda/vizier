use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::ObjectRole;

pub(super) fn begin_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Result<Option<MagicOutcome>, EngineFault> {
    if engine.in_flight.is_some() {
        return Ok(None);
    }
    let Some(object) = engine.stack_objects().into_iter().rev().find(|object| {
        let Some(ObjectRole::StackAbility(ability)) =
            engine.state.objects().get(*object).map(|value| &value.role)
        else {
            return false;
        };
        matches!(
            ability.kind,
            crate::state::StackAbilityKind::Triggered { .. }
                | crate::state::StackAbilityKind::ReflexiveTriggered { .. }
        ) && !ability.choices.modes_announced()
            && engine
                .pack
                .catalog()
                .ability(ability.definition)
                .is_some_and(|definition| {
                    definition.trigger.is_some() && definition.mode_choice.is_some()
                })
    }) else {
        return Ok(None);
    };
    let subject = super::super::in_flight::InFlightSubject::ResolutionAbility(object);
    if !engine.modal_ability_has_completion(subject) {
        return Ok(None);
    }
    match engine.suspend_subject_for_modes(meta, subject) {
        outcome @ MagicOutcome::SuspendedModes(_) => Ok(Some(outcome)),
        MagicOutcome::Faulted(error) => Err(error),
        _ => unreachable!("trigger mode suspension returned a non-mode outcome"),
    }
}
