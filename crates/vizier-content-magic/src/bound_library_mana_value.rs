//! Numeric predicates applied to a set before a library selection is offered.

use vizier_rules::{
    IntegerComparison, MAXIMUM_MANA_VALUE_COMPARISONS, Operation, Register, SelectorKind, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaValueBound {
    Constant(i64),
    ChosenX,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManaValueComparison {
    pub comparison: IntegerComparison,
    pub bound: ManaValueBound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaValueFilter {
    pub any: bool,
    pub comparisons: Vec<ManaValueComparison>,
}

impl ManaValueFilter {
    #[must_use]
    pub fn uses_chosen_x(&self) -> bool {
        self.comparisons
            .iter()
            .any(|test| test.bound == ManaValueBound::ChosenX)
    }

    pub(crate) fn select_bounded(
        &self,
        first: u16,
        candidates: Register,
        chosen_x: Option<Register>,
        maximum: u16,
        operations: &mut Vec<Operation>,
    ) -> Option<Register> {
        if !(1..=MAXIMUM_MANA_VALUE_COMPARISONS).contains(&self.comparisons.len()) {
            return None;
        }
        first.checked_add(1 + 2 * u16::try_from(self.comparisons.len()).ok()?)?;
        let any = Register::new(first, ValueType::Bool);
        let mut inputs = vec![candidates, any];
        operations.push(Operation::ConstBool {
            out: any,
            value: self.any,
        });
        let mut index = first + 1;
        for test in &self.comparisons {
            let comparison = Register::new(index, ValueType::Int);
            operations.push(Operation::ConstInt {
                out: comparison,
                value: i64::from(test.comparison.tag()),
            });
            let bound = match test.bound {
                ManaValueBound::Constant(value) => {
                    let bound = Register::new(index + 1, ValueType::Int);
                    operations.push(Operation::ConstInt { out: bound, value });
                    bound
                }
                ManaValueBound::ChosenX => chosen_x?,
            };
            inputs.extend([comparison, bound]);
            index += 2;
        }
        let out = Register::new(index, ValueType::ObjectSet);
        operations.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetByManaValue,
            inputs,
            maximum,
        });
        Some(out)
    }
}

pub(crate) fn decode(
    operations: &[Operation],
    chosen_x: Option<Register>,
) -> Option<(Option<ManaValueFilter>, &[Operation])> {
    let [Operation::ConstBool { value: any, .. }, rest @ ..] = operations else {
        return Some((None, operations));
    };
    let count = rest
        .iter()
        .take_while(|operation| matches!(operation, Operation::ConstInt { .. }))
        .count();
    let (constants, tail) = rest.split_at(count);
    let [
        Operation::Select {
            selector: SelectorKind::ObjectsInSetByManaValue,
            inputs,
            ..
        },
        rest @ ..,
    ] = tail
    else {
        return Some((None, operations));
    };
    let [_, _, inputs @ ..] = inputs.as_slice() else {
        return None;
    };
    let (pairs, remainder) = inputs.as_chunks::<2>();
    if !remainder.is_empty() || !(1..=MAXIMUM_MANA_VALUE_COMPARISONS).contains(&pairs.len()) {
        return None;
    }
    let mut constants = constants.iter();
    let mut comparisons = Vec::with_capacity(pairs.len());
    for [_, bound] in pairs {
        let Operation::ConstInt { value: tag, .. } = constants.next()? else {
            return None;
        };
        let comparison = IntegerComparison::from_tag(u8::try_from(*tag).ok()?)?;
        let bound = if chosen_x == Some(*bound) {
            ManaValueBound::ChosenX
        } else {
            let Operation::ConstInt { value, .. } = constants.next()? else {
                return None;
            };
            ManaValueBound::Constant(*value)
        };
        comparisons.push(ManaValueComparison { comparison, bound });
    }
    Some((
        Some(ManaValueFilter {
            any: *any,
            comparisons,
        }),
        rest,
    ))
}
