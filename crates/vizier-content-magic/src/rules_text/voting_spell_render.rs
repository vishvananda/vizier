//! Decode spell payoffs from their vote captures, selectors and typed actions.
use super::{RulesTextErrorKind, RulesTextToken, TokenBuilder, invalid};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, Program, SelectorKind, VoteDomain};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if !matches!(
        program.operations.first(),
        Some(Operation::AsObjectSet { .. })
    ) {
        return None;
    }
    Some(render_program(catalog, face, ability, program))
}
fn render_program(
    _catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [
        Operation::AsObjectSet {
            out: objects,
            input: source,
        },
        Operation::ConstVoteDomain {
            out: domain,
            value: VoteDomain::Named(names),
        },
        Operation::ApplyAction {
            kind: ActionKind::ConductVote,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        tail @ ..,
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if names.len() != 2
        || inputs.len() != 3
        || inputs[1] != *objects
        || inputs[2] != *domain
        || !program.parameters.contains(source)
        || ability.trigger.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text(format!(
        "Council's dilemma — Starting with you, each player votes for {} or {}. ",
        names[0], names[1]
    ));
    let flat = flatten(tail);
    if has_action(&flat, ActionKind::BatchSacrifice) {
        if !has_action(&flat, ActionKind::ObjectSelection)
            || !has_action(&flat, ActionKind::TargetHandDiscardByChooser)
            || !flat.iter().any(|op| {
                matches!(
                    op,
                    Operation::Select {
                        selector: SelectorKind::ObjectsInSetControlledByPlayer,
                        ..
                    }
                )
            })
        {
            return Err(invalid());
        }
        let subject = selection_text(&flat)?;
        output.text(format!("Each opponent sacrifices a {subject} of their choice for each {} vote and discards a card for each {} vote.", names[0], names[1]));
    } else if has_action(&flat, ActionKind::GrantExtraTurn)
        && has_action(&flat, ActionKind::CreateContinuousEffect)
    {
        if !has_action(&flat, ActionKind::ObjectSelection)
            || !flat.iter().any(|op| {
                matches!(
                    op,
                    Operation::Select {
                        selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                        ..
                    }
                )
            })
            || !flat.iter().any(|op| {
                matches!(
                    op,
                    Operation::ConstDuration {
                        value: vizier_rules::DurationKind::Permanent,
                        ..
                    }
                )
            })
        {
            return Err(invalid());
        }
        let subject = selection_text(&flat)?;
        output.text(format!("For each {} vote, take an extra turn after this one. For each {} vote, choose a {subject} owned by the voter and gain control of it.", names[0], names[1]));
        if let Some(Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            ..
        }) = tail.last()
        {
            output.text(" Exile ");
            output.token(RulesTextToken::CardName(face.card_name));
            output.text(".");
        }
    } else {
        return Err(invalid());
    }
    Ok(output.finish())
}
fn flatten(operations: &[Operation]) -> Vec<&Operation> {
    let mut flat = Vec::new();
    for operation in operations {
        flat.push(operation);
        match operation {
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                flat.extend(flatten(operations));
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                flat.extend(flatten(then_operations));
                flat.extend(flatten(else_operations));
            }
            _ => {}
        }
    }
    flat
}
fn has_action(ops: &[&Operation], kind: ActionKind) -> bool {
    ops.iter()
        .any(|op| matches!(op, Operation::ApplyAction { kind: found, .. } if *found == kind))
}
fn selection_text(operations: &[&Operation]) -> Result<String, RulesTextErrorKind> {
    let Some(inputs) = operations.iter().find_map(|op| match op {
        Operation::Select {
            selector: SelectorKind::ObjectsInSetByCardType,
            inputs,
            ..
        } => Some(inputs),
        _ => None,
    }) else {
        return Ok("permanent".into());
    };
    let mask_register = inputs.get(1).ok_or_else(invalid)?;
    let mask = operations
        .iter()
        .find_map(|op| match op {
            Operation::ConstInt { out, value } if out == mask_register => Some(*value),
            _ => None,
        })
        .ok_or_else(invalid)?;
    if mask <= 0 || mask & !31 != 0 {
        return Err(invalid());
    }
    let words = [
        "artifact",
        "creature",
        "enchantment",
        "land",
        "planeswalker",
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(index, word)| (mask & (1 << index) != 0).then_some(word))
    .collect::<Vec<_>>();
    Ok(words.join(" or "))
}
