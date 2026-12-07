//! Decode the selected-subtype conditional life gain after a resource payment.
use super::token::RulesTextErrorKind;
use vizier_rules::{
    IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind, RegionKind,
    Register, SelectorKind,
};

pub(super) fn decode(
    operations: &[Operation],
    player: Register,
) -> Result<String, RulesTextErrorKind> {
    if operations.is_empty() {
        return Ok(String::new());
    }
    let (names, amount) = branch(operations, player)?;
    Ok(format!(
        " If you control a {}, you gain {amount} life.",
        names.join(" or ")
    ))
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("conditional selected-subtype life gain")
}

fn branch(
    operations: &[Operation],
    player: Register,
) -> Result<(Vec<String>, i64), RulesTextErrorKind> {
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: all,
            selector: SelectorKind::ObjectsInRegion,
            inputs: in_region,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: controlled,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: controllers,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstSubtype {
            out: subtype,
            value: name,
        },
        Operation::Select {
            out: selected,
            selector: SelectorKind::ObjectsInSetWithSubtype,
            inputs: subtypes,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: size,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations
    else {
        return Err(invalid());
    };
    if in_region.as_slice() != [*region]
        || controllers.as_slice() != [*all, player]
        || subtypes.as_slice() != [*controlled, *subtype]
        || size.as_slice() != [*selected]
        || left != count
        || right != zero
        || condition != holds
    {
        return Err(invalid());
    }
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [player, *amount] || *value < 0 {
        return Err(invalid());
    }
    let mut names = vec![name.clone()];
    if !else_operations.is_empty() {
        let (others, gain) = branch(else_operations, player)?;
        if gain != *value {
            return Err(invalid());
        }
        names.extend(others);
    }
    Ok((names, *value))
}
