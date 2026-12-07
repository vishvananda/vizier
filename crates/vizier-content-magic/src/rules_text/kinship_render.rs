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
    let prefix = crate::kinship::prefix();
    if !program.operations.starts_with(&prefix) {
        return Err(invalid());
    }
    let body = &program.operations[prefix.len()..];
    let player = Register::new(1, ValueType::Player);
    let mut output = TokenBuilder::default();
    output.text("Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, ");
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
        output.text(format!("you gain {value} life."));
    } else {
        output.text(group(body, player)?);
    }
    Ok(output.finish())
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
        Operation::ForEach {
            collection,
            item,
            maximum: loop_max,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = body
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
    mill(then_operations, *item)
}

fn mill(body: &[Operation], player: Register) -> Result<String, RulesTextErrorKind> {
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
        Operation::ConstInt { out: amount, value },
        Operation::Select {
            out: cards,
            selector: SelectorKind::TopObjectsInRegion,
            inputs,
            maximum,
        },
        Operation::Simultaneous {
            operations,
            maximum: batch_max,
        },
    ] = body
    else {
        return Err(invalid());
    };
    if *a != player
        || *b != player
        || inputs.as_slice() != [*library, *amount]
        || i64::from(*maximum) != *value
        || maximum != batch_max
        || *value <= 0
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
    ] = operations.as_slice()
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
    let number = match *value {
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
        if *value == 1 { "" } else { "s" }
    ))
}
