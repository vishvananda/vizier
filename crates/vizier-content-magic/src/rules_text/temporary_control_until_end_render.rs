use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, PermanentType,
    StaticOperation, TargetPredicate, decode_static_operation,
};
use vizier_rules::{ActionKind, DurationKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("temporary control until end of turn");
    let [target] = ability.targets.as_slice() else {
        return Err(error);
    };
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or_else(|| error.clone())?;
    if ability.kind != AbilityKind::Activated
        || ability.activation.is_none()
        || target.predicate != TargetPredicate::PermanentTypes(vec![creature])
    {
        return Err(error);
    }

    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [target_parameter, ability_parameter, controller_parameter] = program.parameters.as_slice()
    else {
        return Err(error);
    };
    let [
        Operation::ValidateTarget {
            target: validated_target,
            target_spec: 1,
        },
        Operation::AsTarget {
            out: controller_target,
            input: controller,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_controller,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(error);
    };
    if program.kind != ProgramKind::Resolution
        || program.captures.len() != 2
        || target_parameter.value_type != ValueType::Target
        || ability_parameter.value_type != ValueType::Ability
        || controller_parameter.value_type != ValueType::Player
        || validated_target != target_parameter
        || controller != controller_parameter
        || captured_target != target_parameter
        || captured_controller != controller_target
        || inputs.as_slice() != [*ability_parameter, *duration]
    {
        return Err(error);
    }
    decoder.require_validated_target(*target_parameter)?;
    decoder.require_capture(0, ValueType::Target)?;
    decoder.require_capture(1, ValueType::Target)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;

    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(error);
    };
    let contribution = catalog
        .program(*contribution)
        .ok_or_else(|| error.clone())?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(error);
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Gain control of target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" until end of turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
