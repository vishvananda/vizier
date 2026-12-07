use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticOperation, TargetPredicate,
    decode_static_operation,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken};
use vizier_rules::{ActionKind, DurationKind, Operation, ProgramKind, QueryKind, ValueType};

pub(super) fn render_set_base_toughness_to_target_power(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one base toughness contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered base toughness contribution",
            ))?;
    let StaticOperation::SetCapturedBaseToughness {
        target_capture,
        toughness_capture,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed base toughness contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured base toughness contribution",
        ));
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "base toughness resolution program",
        ))?;
    let [source, target, ability_register] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "base toughness resolution parameters",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || source.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || ability_register.value_type != ValueType::Ability
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed base toughness resolution parameters",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated_target,
            target_spec: 1,
        },
        Operation::Query {
            out: target_power,
            kind: QueryKind::TargetPower,
            inputs,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::CheckedAdd {
            out: toughness,
            left,
            right,
        },
        Operation::Capture {
            capture_tag: source_capture,
            value: captured_source,
        },
        Operation::Capture {
            capture_tag: captured_toughness,
            value: captured_value,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: effect_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "base toughness resolution operations",
        ));
    };
    if validated_target != target
        || inputs.as_slice() != [*target]
        || *left != *target_power
        || *right != *amount
        || *source_capture != target_capture
        || *captured_source != *source
        || *captured_toughness != toughness_capture
        || *captured_value != *toughness
        || effect_inputs.as_slice() != [*ability_register, *duration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "base toughness resolution operands",
        ));
    }
    let [target_group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one base toughness target",
        ));
    };
    if target_group.predicate != TargetPredicate::CreatureBlockingOrBlockedBySource {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-related creature target",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Change ");
    output.extend(object_subject(catalog, face, false));
    output.text("'s base toughness to 1 plus the power of target ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(". (This effect lasts indefinitely.)");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
