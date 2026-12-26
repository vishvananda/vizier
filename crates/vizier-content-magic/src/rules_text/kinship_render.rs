//! Decode the kinship envelope and its ordinary life and card-flow operands.
use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerStep,
};
use vizier_rules::{
    ActionKind, IterationAuthority, Operation, ProposalKind, QueryKind, Register, SelectorKind,
    ValueType,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("kinship")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, ");
    output.text(decode_kinship_payoff(program)?);
    Ok(output.finish())
}

/// Decode only complete payoff programs whose player and amount operands
/// the rules text can establish from the inspection binding.
///
/// # Errors
/// Returns an invalid-program error if the inspection sequence, player
/// binding or complete payoff cannot be decoded.
pub fn decode_kinship_payoff(
    program: &vizier_rules::Program,
) -> Result<String, RulesTextErrorKind> {
    let prefix = crate::kinship::prefix();
    if !program.operations.starts_with(&prefix) {
        return Err(invalid());
    }
    let body = &program.operations[prefix.len()..];
    let player = Register::new(1, ValueType::Player);
    if let [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
        Operation::Return,
    ] = body
    {
        if *value < 0 || inputs.as_slice() != [player, *amount] {
            return Err(invalid());
        }
        return Ok(format!("you gain {value} life."));
    }
    group(body, player)
}

fn group(body: &[Operation], controller: Register) -> Result<String, RulesTextErrorKind> {
    let (constant, body) = if let [Operation::ConstInt { out, value }, rest @ ..] = body {
        (Some((*out, *value)), rest)
    } else {
        (None, body)
    };
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: selection_inputs,
            maximum,
        },
        iteration,
        Operation::Return,
    ] = body
    else {
        return Err(invalid());
    };
    // A shared amount and one simultaneous group move all opponents'
    // cards together. Older programs batch each library independently.
    let simultaneous = matches!(iteration, Operation::Simultaneous { .. });
    let iteration = match iteration {
        Operation::Simultaneous {
            operations,
            maximum: bound,
        } if bound == maximum => operations.as_slice(),
        op => std::slice::from_ref(op),
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: loop_max,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = iteration
    else {
        return Err(invalid());
    };
    if !selection_inputs.is_empty()
        || players != collection
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || loop_max != maximum
    {
        return Err(invalid());
    }
    let [
        Operation::Query {
            out: opponent,
            kind: QueryKind::PlayersAreOpponents,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [controller, *item]
        || opponent != condition
        || !else_operations.is_empty()
    {
        return Err(invalid());
    }
    if simultaneous {
        return mill(then_operations, *item, Some(constant.ok_or_else(invalid)?));
    }
    if let (
        Some((amount, value)),
        [
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            },
        ],
    ) = (constant, then_operations.as_slice())
    {
        if value >= 0 || inputs.as_slice() != [*item, amount] {
            return Err(invalid());
        }
        return Ok(format!(
            "each opponent loses {} life.",
            value.checked_neg().ok_or_else(invalid)?
        ));
    }
    if constant.is_some() {
        return Err(invalid());
    }
    if let [
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            inputs,
            continuation_slot: Some(_),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
    ] = then_operations.as_slice()
    {
        if inputs.as_slice() != [*item, *item] {
            return Err(invalid());
        }
        return Ok("each opponent discards a card.".to_owned());
    }
    mill(then_operations, *item, None)
}

fn mill(
    body: &[Operation],
    player: Register,
    shared: Option<(Register, i64)>,
) -> Result<String, RulesTextErrorKind> {
    use vizier_rules::RegionKind;
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(a),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(b),
        },
        rest @ ..,
    ] = body
    else {
        return Err(invalid());
    };
    let (amount, value, selection, moves) = match (shared, rest) {
        (
            None,
            [
                Operation::ConstInt { out, value },
                select,
                Operation::Simultaneous {
                    operations,
                    maximum,
                },
            ],
        ) if *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS => {
            (*out, *value, select, operations.as_slice())
        }
        (Some((out, value)), [select, each]) => (out, value, select, std::slice::from_ref(each)),
        _ => return Err(invalid()),
    };
    let Operation::Select {
        out: cards,
        selector: SelectorKind::TopObjectsInRegion,
        inputs,
        maximum,
    } = selection
    else {
        return Err(invalid());
    };
    if *a != player
        || *b != player
        || inputs.as_slice() != [*library, amount, player]
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || value <= 0
    {
        return Err(invalid());
    }
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: inner_max,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = moves
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if collection != cards
        || inner_max != maximum
        || input != item
        || inputs.as_slice() != [*target, *graveyard, player]
    {
        return Err(invalid());
    }
    // Oracle numbers one through nine in mill instructions use words.
    let number = match value {
        1 => "a".to_owned(),
        2 => "two".to_owned(),
        3 => "three".to_owned(),
        4 => "four".to_owned(),
        5 => "five".to_owned(),
        6 => "six".to_owned(),
        7 => "seven".to_owned(),
        8 => "eight".to_owned(),
        9 => "nine".to_owned(),
        n => n.to_string(),
    };
    Ok(format!(
        "each opponent mills {number} card{}.",
        if value == 1 { "" } else { "s" }
    ))
}
