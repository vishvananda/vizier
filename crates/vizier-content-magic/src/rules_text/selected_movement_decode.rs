//! Decode the canonical guarded movement of a resolution-selected object set.
use super::token::RulesTextErrorKind;
use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProposalKind,
    QueryKind, RegionKind, ValueType,
};
fn invalid<T>(message: &'static str) -> Result<T, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(message))
}
pub(super) fn validate(
    program: &Program,
    source_region: RegionKind,
    shuffle: bool,
) -> Result<(), RulesTextErrorKind> {
    if battlefield_arrives_tapped(program, source_region, shuffle)? {
        return invalid("selected movement must use ordinary arrival");
    }
    Ok(())
}

pub(super) fn battlefield_arrives_tapped(
    program: &Program,
    source_region: RegionKind,
    shuffle: bool,
) -> Result<bool, RulesTextErrorKind> {
    let [controller, objects] = program.parameters.as_slice() else {
        return invalid("optional hand movement parameters");
    };
    let movement = if shuffle {
        let [
            prefix @ ..,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return invalid("selected movement shuffle");
        };
        if inputs.as_slice() != [*controller] {
            return invalid("selected movement shuffle owner");
        }
        prefix
    } else {
        let [prefix @ .., Operation::Return] = program.operations.as_slice() else {
            return invalid("selected movement return");
        };
        prefix
    };
    let [
        Operation::ResolveRegion {
            out: source,
            kind: source_kind,
            owner: Some(source_owner),
        },
        Operation::ResolveRegion {
            out: destination,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: simultaneous,
        },
    ] = movement
    else {
        return invalid("optional hand movement program");
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: nested,
        },
    ] = simultaneous.as_slice()
    else {
        return invalid("optional hand movement iteration");
    };
    let [
        Operation::Query {
            out: present,
            kind: QueryKind::ObjectInRegion,
            inputs: present_inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = nested.as_slice()
    else {
        return invalid("optional hand movement guard");
    };
    let [
        Operation::AsTarget {
            out: target,
            input: target_input,
        },
        arrival @ ..,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
    ] = then_operations.as_slice()
    else {
        return invalid("optional hand movement proposal");
    };
    if *source_kind != source_region
        || controller.value_type != ValueType::Player
        || objects.value_type != ValueType::ObjectSet
        || source_owner != controller
        || collection != objects
        || item.value_type != ValueType::Object
        || present.value_type != ValueType::Bool
        || condition != present
        || !else_operations.is_empty()
        || present_inputs.as_slice() != [*item, *source]
        || target_input != item
        || target.value_type != ValueType::Target
    {
        return invalid("optional hand movement operands");
    }
    match arrival {
        [] if move_inputs.as_slice() == [*target, *destination, *controller] => Ok(false),
        [Operation::ConstBool { out, value: true }]
            if out.value_type == ValueType::Bool
                && move_inputs.as_slice() == [*target, *destination, *controller, *out] =>
        {
            Ok(true)
        }
        _ => invalid("selected movement arrival operands"),
    }
}
