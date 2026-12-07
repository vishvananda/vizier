use vizier_rules::{
    ActionKind, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, CardTypeChangeMode, DefinitionCatalog, NumberExpr,
    PermanentType, StaticOperation, decode_static_operation,
};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::object_set_decode::{Selection, selection};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

struct Animation {
    selection: Selection,
    power: i64,
    toughness: i64,
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let animation = decode_resolution(catalog, ability)?;
    if animation.selection.types != [PermanentType::Land]
        || animation.selection.subtypes.len() != 1
        || animation.selection.subtypes[0].0 != "Forest"
        || !animation.selection.subtypes[0].1
        || !animation.selection.controlled()
        || animation.selection.nontoken
        || animation.selection.tapped.is_some()
        || animation.selection.expansion.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controlled Forest selection",
        ));
    }
    decode_characteristic_axes(catalog, ability)?;
    let activation = super::complex_render::activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Forests you control become ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(animation.power),
        style: NumberStyle::Digits,
    }));
    output.text("/");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(animation.toughness),
        style: NumberStyle::Digits,
    }));
    output.text(" creatures until end of turn. They're still lands.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn decode_resolution(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Animation, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation resolution",
        ))?;
    if program.kind != ProgramKind::Resolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation resolution kind",
        ));
    }
    let [controller, ability_register] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation parameters",
        ));
    };
    if controller.value_type != ValueType::Player
        || ability_register.value_type != ValueType::Ability
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation parameter types",
        ));
    }
    let mut operations = program.operations.as_slice();
    let (selection, selected) = selection(&mut operations, *controller).ok_or(
        RulesTextErrorKind::InvalidProgramShape("object-set animation selection"),
    )?;
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: body,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation iteration",
        ));
    };
    if *collection != selected || item.value_type != ValueType::Object {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation iteration collection",
        ));
    }
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: power_register,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_register,
            value: toughness,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target_capture,
        },
        Operation::Capture {
            capture_tag: 1,
            value: power_capture,
        },
        Operation::Capture {
            capture_tag: 2,
            value: toughness_capture,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = body.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation body",
        ));
    };
    if *input != *item
        || target.value_type != ValueType::Target
        || power_register.value_type != ValueType::Int
        || toughness_register.value_type != ValueType::Int
        || target_capture.value_type != ValueType::Target
        || power_capture.value_type != ValueType::Int
        || toughness_capture.value_type != ValueType::Int
        || duration_register.value_type != ValueType::Duration
        || inputs.as_slice() != [*ability_register, *duration_register]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation operands",
        ));
    }
    Ok(Animation {
        selection,
        power: *power,
        toughness: *toughness,
    })
}

fn decode_characteristic_axes(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let mut power_toughness = None;
    let mut card_types = None;
    for program_id in &ability.programs.continuous {
        let program =
            catalog
                .program(*program_id)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "object-set animation contribution",
                ))?;
        match decode_static_operation(program)
            .map_err(|_| RulesTextErrorKind::InvalidProgramShape("object-set animation axis"))?
        {
            StaticOperation::SetCapturedBasePowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: Some(2),
            } if power_toughness.replace(()).is_none() => {}
            StaticOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types: types,
                subtype: None,
                type_change: CardTypeChangeMode::RetainExisting,
            } if types == [Some(PermanentType::Creature), None, None, None]
                && card_types.replace(()).is_none() => {}
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "object-set animation axes",
                ));
            }
        }
    }
    if power_toughness.is_some() && card_types.is_some() {
        Ok(())
    } else {
        Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set animation characteristic axes",
        ))
    }
}
