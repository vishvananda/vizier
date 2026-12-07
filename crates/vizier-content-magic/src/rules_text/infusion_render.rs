//! Infusion presentation is derived from the typed life-gain guard.
use super::{RulesTextErrorKind, RulesTextToken, decode::ProgramDecoder, fragments::TokenBuilder};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("infusion life-gain guard")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mechanic = &catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id;
    let mut tokens = if mechanic == "infusion.static" {
        let renderer = super::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None);
        super::static_render::render_static_operation(&renderer, catalog, face, ability)?
    } else if ability.trigger.is_some() {
        trigger(catalog, face, ability)?
    } else {
        spell(catalog, ability)?
    };
    if mechanic.starts_with("infusion.") {
        if ability.trigger.is_none() && mechanic != "infusion.static" {
            let text = tokens
                .iter_mut()
                .find_map(|token| match token {
                    RulesTextToken::Text(text) if text.contains("\nIf ") => Some(text),
                    _ => None,
                })
                .ok_or_else(invalid)?;
            *text = text.replacen("\nIf ", "\nInfusion — If ", 1);
        } else {
            tokens.insert(0, RulesTextToken::Text("Infusion — ".to_owned()));
        }
    }
    Ok(tokens)
}

fn trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::Query {
            out,
            kind: QueryKind::PlayerGainedLifeThisTurn,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [controller] = inputs.as_slice() else {
        return Err(invalid());
    };
    if out != condition
        || out.value_type != ValueType::Bool
        || controller.value_type != ValueType::Player
        || !program.parameters.contains(controller)
        || !else_operations.is_empty()
    {
        return Err(invalid());
    }
    let mut inner = program.clone();
    inner.operations.clone_from(then_operations);
    inner.operations.push(Operation::Return);
    let change = ProgramDecoder::new(&inner)?.counter_change()?;
    let NumberExpr::Constant(amount) = change.amount.ok_or_else(invalid)? else {
        return Err(invalid());
    };
    if amount <= 0 {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        ability.trigger.as_ref().ok_or_else(invalid)?,
    )?;
    output.text(", put ");
    if amount == 1 {
        output.text("a ");
    } else {
        output.token(RulesTextToken::Number(super::NumberToken {
            expression: NumberExpr::Constant(amount),
            style: super::NumberStyle::Word,
        }));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(change.counter));
    output.text(if amount == 1 {
        " on it if you gained life this turn."
    } else {
        "s on it if you gained life this turn."
    });
    Ok(output.finish())
}

fn spell(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [target, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: affected,
            kind: QueryKind::TargetController,
            inputs: target_inputs,
        },
        Operation::ConstBool {
            out: regeneration,
            value: allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Query {
            out: holds,
            kind: QueryKind::PlayerGainedLifeThisTurn,
            inputs: player_inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if validated != target
        || target_inputs.as_slice() != [*target]
        || destroy_inputs.as_slice() != [*target, *regeneration]
        || player_inputs.as_slice() != [*controller]
        || condition != holds
        || !else_operations.is_empty()
    {
        return Err(invalid());
    }
    let [
        Operation::ConstInt { out: delta, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [*affected, *delta] || *value >= 0 {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Destroy target ");
    let [group] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    output.extend(super::fragments::target_phrase(catalog, group)?);
    output.text(if *allowed {
        ".\n"
    } else {
        ". It can't be regenerated.\n"
    });
    output.text(format!(
        "If you gained life this turn, that creature's controller loses {} life.",
        value.checked_neg().ok_or_else(invalid)?
    ));
    Ok(output.finish())
}

pub(super) fn condition(
    condition: &crate::PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if condition.quantifier != crate::PermanentSetQuantifier::SourceControllerGainedLifeThisTurn {
        return None;
    }
    Some(
        if condition.predicate == crate::PermanentSetPredicate::default() {
            Ok(vec![RulesTextToken::Text(
                if condition.negated {
                    "you haven't gained life this turn"
                } else {
                    "you gained life this turn"
                }
                .to_owned(),
            )])
        } else {
            Err(invalid())
        },
    )
}
