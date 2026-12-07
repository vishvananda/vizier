//! Recover the bounded predicate tree from its ordered selector instructions.

use vizier_rules::{
    CardProperty, IntegerComparison, MAXIMUM_OBJECT_SUBSETS, Operation, Register, SelectorKind,
};

use crate::bound_library_search::{ManaValueBound, ManaValueComparison, decode_mana_value};
use crate::{ManaColor, Supertype};

use super::{InspectionFilter, InspectionPredicate, MAXIMUM_FILTER_NESTING};

struct Step {
    input: Register,
    output: Register,
    predicate: InspectionPredicate,
    depth: usize,
}

pub(crate) fn decode(
    mut body: &[Operation],
    observed: Register,
) -> Option<(InspectionFilter, &[Operation])> {
    let mut steps = Vec::new();
    loop {
        if let [
            Operation::Select {
                out,
                selector: SelectorKind::UnionOfOrderedObjectSubsets,
                inputs,
                ..
            },
            rest @ ..,
        ] = body
        {
            let (input, arms) = inputs.split_first()?;
            if !(2..=MAXIMUM_OBJECT_SUBSETS).contains(&arms.len()) {
                return None;
            }
            let mut alternatives = Vec::with_capacity(arms.len());
            let mut depth = 0;
            for arm in arms.iter().rev() {
                let (filter, arm_depth) = take_path(&mut steps, *input, *arm)?;
                if filter.0.is_empty() {
                    return None;
                }
                depth = depth.max(arm_depth + 1);
                alternatives.push(filter);
            }
            if depth > MAXIMUM_FILTER_NESTING {
                return None;
            }
            alternatives.reverse();
            steps.push(Step {
                input: *input,
                output: *out,
                predicate: InspectionPredicate::Any(alternatives),
                depth,
            });
            body = rest;
        } else if let Some((step, rest)) = leaf(body) {
            steps.push(step);
            body = rest;
        } else {
            break;
        }
    }
    let output = steps.last().map_or(observed, |step| step.output);
    let (filter, _) = take_path(&mut steps, observed, output)?;
    steps.is_empty().then_some((filter, body))
}

fn take_path(
    steps: &mut Vec<Step>,
    input: Register,
    mut output: Register,
) -> Option<(InspectionFilter, usize)> {
    let mut predicates = Vec::new();
    let mut depth = 0;
    while input != output {
        let step = steps.pop()?;
        if step.output != output {
            return None;
        }
        output = step.input;
        depth = depth.max(step.depth);
        predicates.push(step.predicate);
    }
    predicates.reverse();
    Some((InspectionFilter(predicates), depth))
}

fn leaf(body: &[Operation]) -> Option<(Step, &[Operation])> {
    use InspectionPredicate as Predicate;
    let (input, output, predicate, rest) = match body {
        [
            Operation::ConstInt { value, .. },
            Operation::Select {
                out,
                selector:
                    selector @ (SelectorKind::ObjectsInSetByCardType
                    | SelectorKind::ObjectsInSetWithoutCardType),
                inputs,
                ..
            },
            rest @ ..,
        ] => (
            *inputs.first()?,
            *out,
            Predicate::CardTypes {
                mask: u8::try_from(*value).ok()?,
                exclude: *selector == SelectorKind::ObjectsInSetWithoutCardType,
            },
            rest,
        ),
        [
            Operation::ConstInt { value, .. },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetWithSupertype,
                inputs,
                ..
            },
            rest @ ..,
        ] => (
            *inputs.first()?,
            *out,
            Predicate::Supertype(Supertype::from_runtime_tag(*value)?),
            rest,
        ),
        [
            Operation::ConstInt { value, .. },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetWithColor,
                inputs,
                ..
            },
            rest @ ..,
        ] => (
            *inputs.first()?,
            *out,
            Predicate::Color(ManaColor::from_runtime_bit(u8::try_from(*value).ok()?)?),
            rest,
        ),
        [
            Operation::ConstInt { value, .. },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetWithCardProperty,
                inputs,
                ..
            },
            rest @ ..,
        ] => (
            *inputs.first()?,
            *out,
            Predicate::CardProperty(CardProperty::from_runtime_tag(*value)?),
            rest,
        ),
        [
            Operation::ConstSubtype { value, .. },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs,
                ..
            },
            rest @ ..,
        ] => (
            *inputs.first()?,
            *out,
            Predicate::Subtype(value.clone()),
            rest,
        ),
        [
            Operation::ConstInt {
                value: comparison, ..
            },
            Operation::ConstInt { value: bound, .. },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetByPower,
                inputs,
                ..
            },
            rest @ ..,
        ] => (
            *inputs.first()?,
            *out,
            Predicate::Power(
                IntegerComparison::from_tag(u8::try_from(*comparison).ok()?)?,
                *bound,
            ),
            rest,
        ),
        body => {
            let (mana, rest) = decode_mana_value(body, None)?;
            let mana = mana?;
            let [
                ManaValueComparison {
                    comparison: IntegerComparison::LessThanOrEqual,
                    bound: ManaValueBound::Constant(value),
                },
            ] = mana.comparisons.as_slice()
            else {
                return None;
            };
            let Operation::Select { out, inputs, .. } = body.get(body.len() - rest.len() - 1)?
            else {
                return None;
            };
            if mana.any {
                return None;
            }
            (
                *inputs.first()?,
                *out,
                Predicate::MaximumManaValue(*value),
                rest,
            )
        }
    };
    Some((
        Step {
            input,
            output,
            predicate,
            depth: 0,
        },
        rest,
    ))
}
