//! Decode the shared temporary control, untap and haste spell contract.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, GrantedKeyword,
    StaticOperation, decode_static_operation,
};
use vizier_rules::{ActionKind, DurationKind, Operation, RegionKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("temporary control, untap and haste");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [subject, definition, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if !matches!(ability.kind, AbilityKind::Spell | AbilityKind::Activated)
        || subject.value_type != ValueType::Target
        || definition.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || decoder.continuous_effect_duration()? != DurationKind::UntilEndOfTurn
        || decoder.unique_set_object_tapped()?
        || decoder.unique_action(ActionKind::SetObjectTapped)?[0] != *subject
    {
        return Err(invalid());
    }
    let [control, haste] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    if decode_static_operation(catalog.program(*control).ok_or_else(invalid)?)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
        || decode_static_operation(catalog.program(*haste).ok_or_else(invalid)?)
            != Ok(StaticOperation::GrantKeyword {
                target_capture: 0,
                keyword: GrantedKeyword::Haste,
            })
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.kind == AbilityKind::Activated {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Gain control of target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" until end of turn. Untap that creature. It gains haste until end of turn.");
    if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                ..
            }
        )
    }) {
        let [chooser, library, count, destination] =
            decoder.unique_action(ActionKind::ReorderRegionTop)?
        else {
            return Err(invalid());
        };
        if chooser != controller
            || library != destination
            || !decoder.resolves_region(*library, RegionKind::Library, Some(*controller))
        {
            return Err(invalid());
        }
        let count = decoder.integer(*count)?;
        if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&count) {
            return Err(invalid());
        }
        output.text(format!(" Scry {count}."));
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
