//! Source-blind decoding of general effects printed by loyalty exemplars.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, PermanentType,
    StaticOperation, decode_static_operation,
};
use vizier_rules::{
    ActionKind, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind,
    RegionKind, SelectorKind, ValueType,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("bounded controller or untap program")
}

pub(super) fn control(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [ability_parameter, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [target_spec] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs,
            maximum,
        },
        Operation::AsTarget {
            out: player_target,
            input,
        },
        Operation::ForEach {
            collection,
            item: target,
            maximum: bound,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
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
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: create,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    if ability_parameter.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || input != controller
        || target_spec.minimum != 0
        || target_spec.maximum != *maximum
        || maximum != bound
        || inputs.as_slice() != [*ability_parameter]
        || collection != targets
        || captured_target != target
        || captured_controller != player_target
        || create.as_slice() != [*ability_parameter, *duration]
        || decode_static_operation(catalog.program(*contribution).ok_or_else(invalid)?)
            != Ok(StaticOperation::SetCapturedController {
                target_capture: 0,
                controller_capture: 1,
            })
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Gain control of up to ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(*maximum)),
        style: NumberStyle::Word,
    }));
    output.text(" target ");
    output.extend(target_phrase(catalog, target_spec)?);
    output.text("s.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [ability_parameter, player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt { out: mask, value },
        Operation::Select {
            out: typed,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: type_inputs,
            maximum: type_bound,
        },
        Operation::Select {
            out: controlled,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: controllers,
            maximum: control_bound,
        },
        Operation::ConstBool {
            out: tapped,
            value: false,
        },
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: action,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability_parameter.value_type != ValueType::Ability
        || player.value_type != ValueType::Player
        || !ability.targets.is_empty()
        || !program.captures.is_empty()
        || *value != i64::from(PermanentType::Creature.runtime_bit())
        || type_inputs.as_slice() != [*region, *mask]
        || controllers.as_slice() != [*typed, *player]
        || *maximum != MAXIMUM_BOUNDED_ITEMS
        || maximum != type_bound
        || maximum != control_bound
        || collection != controlled
        || input != item
        || action.as_slice() != [*target, *tapped]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Untap all creatures you control.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn pump_scry(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [_, _, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let decoder = super::decode::ProgramDecoder::new(program)?;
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
    if count <= 0 {
        return Err(invalid());
    }
    let mut result = super::action_render::render_combined_pump_keyword(catalog, face, ability)?;
    result.push(RulesTextToken::Text(format!(" Scry {count}.")));
    Ok(result)
}

pub(super) fn each_player_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("each-player draw program");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let (amount, expression, body) =
        match (program.parameters.as_slice(), program.operations.as_slice()) {
            ([], [Operation::ConstInt { out, value }, body @ ..])
                if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
            {
                (*out, NumberExpr::Constant(*value), body)
            }
            ([amount], body) => (
                *amount,
                NumberExpr::Variable(crate::NumberVariable::ChosenX),
                body,
            ),
            _ => return Err(invalid()),
        };
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs,
            maximum,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: bound,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = body
    else {
        return Err(invalid());
    };
    let [
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if amount.value_type != ValueType::Int
        || !program.captures.is_empty()
        || !ability.targets.is_empty()
        || !inputs.is_empty()
        || collection != players
        || *maximum != MAXIMUM_BOUNDED_ITEMS
        || bound != maximum
        || draw.as_slice() != [*item, amount]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(trigger) = &ability.trigger {
        use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
        if !matches!(
            append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?,
            SimpleTriggerContext::SourceEnters
                | SimpleTriggerContext::SourceDies
                | SimpleTriggerContext::ControllerUpkeep
        ) {
            return Err(invalid());
        }
        output.text(", each player draws ");
    } else {
        output.text("Each player draws ");
    }
    if expression == NumberExpr::Constant(1) {
        output.text("a card.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression,
            style: NumberStyle::Word,
        }));
        output.text(" cards.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
