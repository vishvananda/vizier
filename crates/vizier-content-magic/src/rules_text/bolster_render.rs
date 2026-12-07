//! Decode Bolster from the canonical typed action, never from source text.
use super::fragments::{TokenBuilder, ability_activation_prefix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bolster action");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if controller.value_type != ValueType::Player
        || !program.captures.is_empty()
        || program.kind
            != match ability.kind {
                AbilityKind::Triggered => ProgramKind::TriggerResolution,
                AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
                AbilityKind::Static => return Err(invalid()),
            }
    {
        return Err(invalid());
    }
    let (life, tail) = match program.operations.as_slice() {
        [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            },
            rest @ ..,
        ] if *value > 0 && inputs.as_slice() == [*controller, *out] => (Some(*value), rest),
        rest => (None, rest),
    };
    let [
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::Bolster,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = tail
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [*controller, *out]
        || out.value_type != ValueType::Int
        || u16::try_from(*value).is_err()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Activated => output.extend(ability_activation_prefix(catalog, face, ability)?),
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
            output.text(", ");
        }
        AbilityKind::Spell => {}
        AbilityKind::Static => return Err(invalid()),
    }
    if let Some(life) = life {
        output.text("You gain ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(life),
            style: NumberStyle::Digits,
        }));
        output.text(" life. ");
    }
    output.text(if ability.kind == AbilityKind::Triggered {
        "bolster "
    } else {
        "Bolster "
    });
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(*value),
        style: NumberStyle::Digits,
    }));
    output.text(".");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    if mechanic.external_id.ends_with(".reminder") {
        output.text(
            " (Choose a creature with the least toughness among creatures you control and put ",
        );
        if *value == 1 {
            output.text("a");
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(*value),
                style: NumberStyle::Word,
            }));
        }
        output.text(if *value == 1 {
            " +1/+1 counter on it.)"
        } else {
            " +1/+1 counters on it.)"
        });
    }
    Ok(output.finish())
}
