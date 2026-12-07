//! Decode the complete ordered fixed draw/life-loss program.
use super::{
    fragments::{TokenBuilder, ability_activation_prefix, activation_suffix},
    token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken},
    trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{CaptureKind, CaptureSpec, Operation, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("ordered fixed controller draw and life loss");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let targeted = !ability.targets.is_empty();
    let operations = match (targeted, ability.trigger.is_some()) {
        (true, _) => {
            let Some((
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                rest,
            )) = program.operations.split_first()
            else {
                return Err(invalid());
            };
            if target != player || !program.captures.is_empty() {
                return Err(invalid());
            }
            rest
        }
        (false, true) => {
            let [
                CaptureSpec {
                    tag,
                    kind: CaptureKind::ControllerAtCreation,
                    value_type: ValueType::Player,
                },
            ] = program.captures.as_slice()
            else {
                return Err(invalid());
            };
            let Some((Operation::Capture { capture_tag, value }, rest)) =
                program.operations.split_first()
            else {
                return Err(invalid());
            };
            if capture_tag != tag || value != player {
                return Err(invalid());
            }
            rest
        }
        (false, false) => {
            if !program.captures.is_empty() {
                return Err(invalid());
            }
            program.operations.as_slice()
        }
    };
    let [
        Operation::ConstInt {
            out: count,
            value: cards,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
        Operation::ConstInt {
            out: amount,
            value: loss,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: life,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || count.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || player == count
        || count == amount
        || draw.as_slice() != [*player, *count]
        || life.as_slice() != [*player, *amount]
        || *cards < 0
        || *loss > 0
        || (targeted && ability.targets.len() != 1)
    {
        return Err(invalid());
    }
    let loss = loss.checked_neg().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        let context = append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
        if !matches!(
            context,
            SimpleTriggerContext::SourceEnters
                | SimpleTriggerContext::SourceDies
                | SimpleTriggerContext::SourceAttacks
                | SimpleTriggerContext::ControllerUpkeep
                | SimpleTriggerContext::EachUpkeep
        ) {
            return Err(invalid());
        }
        output.text(if targeted {
            ", target player draws "
        } else {
            ", you draw "
        });
    } else {
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text(if targeted {
            "Target player draws "
        } else {
            "You draw "
        });
    }
    if *cards == 1 {
        output.text("a card");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(*cards),
            style: NumberStyle::Word,
        }));
        output.text(" cards");
    }
    output.text(if targeted {
        " and loses "
    } else {
        " and you lose "
    });
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(loss),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
