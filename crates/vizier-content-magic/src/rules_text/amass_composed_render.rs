use crate::counter_payment::CounterPaymentAmount;
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ResolutionNumberExpression};
use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProposalKind, Register, ValueType,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, append_power_toughness_modifier, target_phrase};
use super::super::misc_render::{TokenQuantity, append_token_creation};
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    mechanic: &str,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if action_index(program, ActionKind::RevealHandDiscardByChooser).is_some() {
        return super::super::hand_discard_render::render_prefix(ability, program).map(Some);
    }
    if let Some(prefix) = render_pump(catalog, ability, program)? {
        return Ok(Some(prefix));
    }
    if let Some(prefix) = render_counter(catalog, ability, program)? {
        return Ok(Some(prefix));
    }
    if let Some(index) = action_index(program, ActionKind::RelocateObject) {
        let mut prefix = program.clone();
        prefix.operations.truncate(index + 1);
        prefix.operations.push(Operation::Return);
        return super::super::action_render::render_zone_move_with_decoder(
            catalog,
            face,
            ability,
            &ProgramDecoder::new(&prefix)?,
        )
        .map(Some);
    }
    render_treasure(catalog, face, ability, program, mechanic)
}

fn render_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &Program,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some((source, duration)) = action_inputs(program, ActionKind::CreateContinuousEffect)
    else {
        return Ok(None);
    };
    let invalid = || RulesTextErrorKind::InvalidProgramShape("pump followed by amass");
    if source.value_type != ValueType::Ability || !program.parameters.contains(&source) {
        return Err(invalid());
    }
    let decoder = ProgramDecoder::new(program)?;
    if decoder.duration(duration)? != DurationKind::UntilEndOfTurn {
        return Err(invalid());
    }
    let [target_definition] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let target = program
        .parameters
        .iter()
        .copied()
        .find(|parameter| parameter.value_type == ValueType::Target)
        .ok_or_else(invalid)?;
    decoder.require_validated_target(target)?;
    let target_capture = captured_register(program, 0).ok_or_else(invalid)?;
    if target_capture != target {
        return Err(invalid());
    }
    let power = decoder.number(captured_register(program, 1).ok_or_else(invalid)?)?;
    let toughness = decoder.number(captured_register(program, 2).ok_or_else(invalid)?)?;

    let mut output = TokenBuilder::default();
    output.text("Target ");
    output.extend(target_phrase(catalog, target_definition)?);
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" until end of turn.");
    Ok(Some(output.finish()))
}

fn render_counter(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &Program,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(action_index) = action_index(program, ActionKind::CounterTargetUnlessControllerPays)
    else {
        return Ok(None);
    };
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("counter-payment spell followed by amass");
    let Some((_, amass_player)) = amass_player(program) else {
        return Err(invalid());
    };
    let mut prefix = program.clone();
    prefix.operations.truncate(action_index + 1);
    prefix.operations.push(Operation::Return);
    prefix
        .parameters
        .retain(|parameter| *parameter != amass_player);
    let decoder = ProgramDecoder::new(&prefix)?;
    let (amount, tap, empty) = decoder.counter_payment()?;
    let CounterPaymentAmount::Mana(amount) = amount else {
        return Err(invalid());
    };
    if tap || empty {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    output.text("Counter target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" unless its controller pays {");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Digits,
    }));
    output.text("}.");
    Ok(Some(output.finish()))
}

fn render_treasure(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    mechanic: &str,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some((operation_index, _)) =
        program
            .operations
            .iter()
            .enumerate()
            .find(|(_, operation)| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::CreateToken,
                        ..
                    }
                )
            })
    else {
        return Ok(None);
    };
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Treasure creation followed by amass");
    let mut prefix = program.clone();
    prefix.operations.truncate(operation_index + 1);
    prefix.operations.push(Operation::Return);
    let decoder = ProgramDecoder::new(&prefix)?;
    if decoder.create_token_count()? != ResolutionNumberExpression::Constant(1) {
        return Err(invalid());
    }
    let treasure_id = catalog
        .registries
        .subtypes
        .id_for("Treasure")
        .ok_or_else(invalid)?;
    let mut treasures = ability.token_definitions.iter().filter_map(|id| {
        catalog
            .token(*id)
            .filter(|token| token.type_line.subtypes.contains(&treasure_id))
    });
    let token = treasures.next().ok_or_else(invalid)?;
    if treasures.next().is_some() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    append_token_creation(
        &mut output,
        catalog,
        face,
        TokenQuantity::Fixed(1),
        token,
        true,
        true,
    )?;
    output.text(".");
    let rendered = output.finish();
    if mechanic.starts_with("object.amass.treasure_reminder") {
        let mut token_ability = ability.clone();
        token_ability.token_definitions = vec![token.id];
        return super::super::misc_draw_token_render::append_treasure_reminder(
            catalog,
            face,
            &token_ability,
            rendered,
            false,
        )
        .map(Some);
    }
    Ok(Some(rendered))
}

fn action_inputs(program: &Program, kind: ActionKind) -> Option<(Register, Register)> {
    let index = action_index(program, kind)?;
    let Operation::ApplyAction { inputs, .. } = &program.operations[index] else {
        return None;
    };
    let [first, second] = inputs.as_slice() else {
        return None;
    };
    Some((*first, *second))
}

fn action_index(program: &Program, kind: ActionKind) -> Option<usize> {
    let mut actions = program.operations.iter().enumerate().filter(|(_, operation)| {
        matches!(operation, Operation::ApplyAction { kind: actual, .. } if *actual == kind)
    });
    let (index, _) = actions.next()?;
    actions.next().is_none().then_some(index)
}

fn captured_register(program: &Program, tag: u16) -> Option<Register> {
    let mut captures = program.operations.iter().filter_map(|operation| {
        if let Operation::Capture { capture_tag, value } = operation
            && *capture_tag == tag
        {
            return Some(*value);
        }
        None
    });
    let register = captures.next()?;
    captures.next().is_none().then_some(register)
}

fn amass_player(program: &Program) -> Option<(usize, Register)> {
    let index = action_index(program, ActionKind::Amass)?;
    let Operation::ApplyAction { inputs, .. } = &program.operations[index] else {
        return None;
    };
    let player = *inputs.first()?;
    (player.value_type == ValueType::Player && program.parameters.contains(&player))
        .then_some((index, player))
}
