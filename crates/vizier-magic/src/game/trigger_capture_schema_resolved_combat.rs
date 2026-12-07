//! A resolved spell's printed combat observer captures one public attacker.
use crate::state::TypedValue;
use vizier_content_magic::{AbilityDefinition, AbilityKind, AbilityOwner, DefinitionCatalog};
use vizier_rules::{ProgramKind, ValueType};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    if !super::super::schedule::is_resolved_spell_combat_trigger(ability)
        || ability.link.is_some()
        || !ability.captures.is_empty()
        || !matches!(values, [TypedValue::Object(_)])
    {
        return false;
    }
    let trigger = ability.trigger.as_ref().expect("checked combat observer");
    if !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.step.is_some()
    {
        return false;
    }
    let AbilityOwner::Face(face) = ability.owner else {
        return false;
    };
    let Some(face) = catalog.face(face) else {
        return false;
    };
    // Only the spell's own printed observer is armed by this native producer.
    // Linked registrations have their separate checked capture contracts.
    if !face.abilities.contains(&ability.id)
        || !face.abilities.iter().any(|id| {
            catalog
                .ability(*id)
                .is_some_and(|sibling| sibling.kind == AbilityKind::Spell)
        })
    {
        return false;
    }
    ability.programs.resolution.and_then(|id| catalog.program(id)).is_some_and(|program| {
        program.kind == ProgramKind::TriggerResolution
            && program.captures.is_empty()
            && matches!(program.parameters.as_slice(), [subject] if subject.value_type == ValueType::Object)
    })
}
