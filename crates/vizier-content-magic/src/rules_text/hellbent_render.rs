//! Decode the hand-size guard and render the ordinary typed resolution effect.
use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{IntegerComparison, Operation, ProgramKind, QueryKind, ValueType};

pub(super) fn activation_body_mechanic(mechanic: &str) -> Option<&str> {
    mechanic.strip_prefix("hellbent.activation.")
}

pub(super) fn has_activation_word(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| activation_body_mechanic(&mechanic.external_id).is_some())
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("hellbent intervening condition")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [controller] = condition.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: count,
            kind: QueryKind::PlayerHandSize,
            inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::Equal,
        },
        Operation::If {
            condition: tested,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = condition.operations.as_slice()
    else {
        return Err(invalid());
    };
    if condition.kind != ProgramKind::TriggerCondition
        || controller.value_type != ValueType::Player
        || inputs.as_slice() != [*controller]
        || (*left, *right, *tested) != (*count, *zero, *holds)
        || !then_operations.is_empty()
        || !matches!(else_operations.as_slice(), [Operation::Fail { code: 1 }])
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .trigger
        .as_mut()
        .ok_or_else(invalid)?
        .condition_program = None;
    let mut output = TokenBuilder::default();
    output.text("Hellbent — ");
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        &ordinary,
        ordinary.trigger.as_ref().ok_or_else(invalid)?,
    )?;
    output.text(", if you have no cards in hand, ");
    let mut body = if super::action_render::decode_pump(catalog, &ordinary).is_ok() {
        super::action_render::render_pump(catalog, face, &ordinary)?
    } else {
        super::numeric_render::render_draw(catalog, face, &ordinary, false)?
    };
    // Trigger instructions follow a comma and use lower-case initial text.
    for token in &mut body {
        if let RulesTextToken::Text(text) = token {
            if let Some(initial) = text.get_mut(..1) {
                initial.make_ascii_lowercase();
            }
            break;
        }
    }
    output.extend(body);
    Ok(output.finish())
}
