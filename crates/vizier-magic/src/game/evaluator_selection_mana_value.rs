use vizier_rules::{IntegerComparison, MAXIMUM_MANA_VALUE_COMPARISONS, Register, SelectorKind};

use super::super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, bool_value, int_value,
    object_set_value,
};

pub(super) fn select(
    queries: &dyn RuntimeQueries,
    candidates: Register,
    any: Register,
    tests: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let missing = || EvaluationError::MissingSelectorQuery(SelectorKind::ObjectsInSetByManaValue);
    let (tests, remainder) = tests.as_chunks::<2>();
    if !remainder.is_empty() || !(1..=MAXIMUM_MANA_VALUE_COMPARISONS).contains(&tests.len()) {
        return Err(missing());
    }
    let candidates = object_set_value(registers, candidates.index)?;
    if candidates.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: candidates.len(),
            maximum,
        });
    }
    let any = bool_value(registers, any.index)?;
    let comparisons = tests
        .iter()
        .map(|[comparison, bound]| {
            let tag =
                u8::try_from(int_value(registers, comparison.index)?).map_err(|_| missing())?;
            let comparison = IntegerComparison::from_tag(tag).ok_or_else(missing)?;
            Ok((comparison, int_value(registers, bound.index)?))
        })
        .collect::<Result<Vec<_>, EvaluationError>>()?;
    let mut selected = Vec::new();
    for candidate in candidates {
        let value = queries.object_mana_value(candidate).ok_or_else(missing)?;
        let mut matches = comparisons
            .iter()
            .map(|(comparison, bound)| comparison.holds(value, *bound));
        let eligible = if any {
            matches.any(|matched| matched)
        } else {
            matches.all(|matched| matched)
        };
        if eligible {
            selected.push(candidate.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(selected))
}
