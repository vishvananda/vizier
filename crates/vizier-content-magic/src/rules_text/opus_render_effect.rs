//! Exact ordinary instruction shapes inside a casting-payment branch.
use super::RulesTextErrorKind;
use super::invalid;
use vizier_rules::{
    ActionKind, IntegerComparison, IterationAuthority, Operation, ProposalKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType,
};

pub(super) fn render(
    ops: &[Operation],
    parameters: &[Register],
    targeted: bool,
) -> Result<String, RulesTextErrorKind> {
    let parameter = |r: &Register, ty| r.value_type == ty && parameters.contains(r);
    match ops {
        [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs,
            },
        ] if *value > 0
            && matches!(inputs.as_slice(), [p, n] if parameter(p, ValueType::Player) && n == out) =>
        {
            Ok(if *value == 1 {
                "draw a card.".into()
            } else {
                format!("draw {} cards.", cardinal(*value))
            })
        }
        [
            Operation::ApplyAction {
                kind: ActionKind::DiscardChosen,
                inputs,
                continuation_slot: Some(_),
                item_bound,
            },
        ] if *item_bound == vizier_rules::MAXIMUM_BOUNDED_ITEMS
            && matches!(inputs.as_slice(), [p,q] if p == q && parameter(p, ValueType::Player)) =>
        {
            Ok("discard a card.".into())
        }
        [
            Operation::ConstInt { out: amount, value },
            Operation::ConstInt {
                out: counter,
                value: kind,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            },
        ] if *value > 0
            && matches!(inputs.as_slice(), [p,k,n] if parameter(p, ValueType::Target) && k == counter && n == amount)
            && !targeted =>
        {
            let kind = crate::CounterKind::from_runtime_tag(*kind).ok_or_else(invalid)?;
            let phrase = kind.source_name();
            Ok(if *value == 1 {
                format!("put a {phrase} counter on this creature.")
            } else {
                format!(
                    "put {} {phrase} counters on this creature.",
                    cardinal(*value)
                )
            })
        }
        _ => mill(ops, parameters, targeted).or_else(|_| mana(ops, parameters)),
    }
}

fn mill(
    ops: &[Operation],
    parameters: &[Register],
    targeted: bool,
) -> Result<String, RulesTextErrorKind> {
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(player),
        },
        Operation::ResolveRegion {
            out: grave,
            kind: RegionKind::Graveyard,
            owner: Some(owner),
        },
        Operation::ConstInt { out: amount, value },
        Operation::Select {
            out: cards,
            selector: SelectorKind::TopObjectsInRegion,
            inputs,
            maximum,
        },
        Operation::Simultaneous {
            maximum: batch,
            operations,
        },
    ] = ops
    else {
        return Err(invalid());
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: each,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget {
            out: object_target,
            input,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: movement,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if !targeted
        || !parameters.contains(player)
        || target != player
        || player != owner
        || *value < 0
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || maximum != batch
        || batch != each
        || inputs != &[*library, *amount, *player]
        || collection != cards
        || input != item
        || movement != &[*object_target, *grave, *player]
    {
        return Err(invalid());
    }
    Ok(format!("target player mills {} cards.", cardinal(*value)))
}

fn mana(ops: &[Operation], parameters: &[Register]) -> Result<String, RulesTextErrorKind> {
    let [
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectPower,
            inputs,
        },
        Operation::ConstInt {
            out: resource,
            value,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: positive,
            left,
            right,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = ops
    else {
        return Err(invalid());
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: output,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    let color = match *value {
        0 => "W",
        1 => "U",
        2 => "B",
        3 => "R",
        4 => "G",
        5 => "C",
        _ => return Err(invalid()),
    };
    if !matches!(inputs.as_slice(), [p] if parameters.contains(p) && p.value_type == ValueType::Object)
        || left != amount
        || right != zero
        || positive != condition
        || !else_operations.is_empty()
        || !matches!(output.as_slice(), [p,k,n] if parameters.contains(p) && p.value_type == ValueType::Player && k == resource && n == amount)
    {
        return Err(invalid());
    }
    Ok(format!(
        "add an amount of {{{color}}} equal to this creature's power."
    ))
}

/// Use the common number renderer for cardinal quantities in Oracle instructions.
pub(super) fn cardinal(value: i64) -> String {
    let mut output = String::new();
    super::super::token::write_number(
        &mut output,
        &super::super::token::NumberToken {
            expression: crate::NumberExpr::Constant(value),
            style: super::super::token::NumberStyle::Word,
        },
    );
    output
}
