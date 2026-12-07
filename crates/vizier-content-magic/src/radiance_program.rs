//! Typed envelope for a Magic color-relative group. Ordinary effects keep their owners.
use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, RegionKind,
    Register, SelectorKind, ValueType,
};

/// Snapshot the target and every same-type permanent sharing any of its colors,
/// then execute the ordinary payoff once for each member, without targeting it.
#[must_use]
pub fn expand(mut ordinary: Program, mask: u8, first: u16) -> Option<Program> {
    let target = *ordinary
        .parameters
        .iter()
        .find(|r| r.value_type == ValueType::Target)?;
    if ordinary
        .parameters
        .iter()
        .filter(|r| r.value_type == ValueType::Target)
        .count()
        != 1
    {
        return None;
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        body @ ..,
        Operation::Return,
    ] = ordinary.operations.as_slice()
    else {
        return None;
    };
    if *validated != target {
        return None;
    }
    let body = body.to_vec();
    let outer = Register::new(first, ValueType::Target);
    let region = Register::new(first.checked_add(1)?, ValueType::Region);
    let types = Register::new(first.checked_add(2)?, ValueType::Int);
    let candidates = Register::new(first.checked_add(3)?, ValueType::ObjectSet);
    let selected = Register::new(first.checked_add(4)?, ValueType::ObjectSet);
    let item = Register::new(first.checked_add(5)?, ValueType::Object);
    *ordinary.parameters.iter_mut().find(|r| **r == target)? = outer;
    let mut payoff = vec![Operation::AsTarget {
        out: target,
        input: item,
    }];
    payoff.extend(body);
    ordinary.operations = vec![
        Operation::ValidateTarget {
            target: outer,
            target_spec: 1,
        },
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: types,
            value: i64::from(mask),
        },
        Operation::Select {
            out: candidates,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![region, types],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: selected,
            selector: SelectorKind::ObjectsInSetTargetOrSharedColor,
            inputs: vec![candidates, outer],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ForEach {
            collection: selected,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: payoff,
        },
        Operation::Return,
    ];
    ordinary
        .required_capabilities
        .extend([Capability::RegionQuery, Capability::CandidateSelection]);
    Some(ordinary)
}

/// Decode only the exact envelope emitted by `expand`, retaining the ordinary
/// payoff for its own decoder to validate. No Oracle text is retained.
#[must_use]
pub fn ordinary(program: &Program, mask: u8) -> Option<Program> {
    let [
        Operation::ValidateTarget { target: outer, .. },
        _,
        _,
        _,
        _,
        Operation::ForEach { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [Operation::AsTarget { out: target, .. }, body @ ..] = operations.as_slice() else {
        return None;
    };
    let mut ordinary = program.clone();
    *ordinary.parameters.iter_mut().find(|r| **r == *outer)? = *target;
    ordinary.operations = vec![Operation::ValidateTarget {
        target: *target,
        target_spec: 1,
    }];
    ordinary.operations.extend_from_slice(body);
    ordinary.operations.push(Operation::Return);
    if expand(ordinary.clone(), mask, outer.index)? != *program {
        return None;
    }
    Some(ordinary)
}
