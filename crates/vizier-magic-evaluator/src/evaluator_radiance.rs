//! Magic's color sharing is intersection, never transitive closure or colorless equality.
use super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, object_set_value, target_value,
};
use crate::state::{ObjectReference, TargetRef};
use vizier_content_magic::ManaColor;
use vizier_rules::{Register, SelectorKind};

pub(super) fn select(
    queries: &dyn RuntimeQueries,
    objects: Register,
    target: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let selector = SelectorKind::ObjectsInSetTargetOrSharedColor;
    let missing = || EvaluationError::MissingSelectorQuery(selector);
    let target = target_value(registers, target.index)?;
    let mut colors = Vec::new();
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ] {
        if queries
            .target_has_colors(target, &[color])
            .ok_or_else(missing)?
        {
            colors.push(color);
        }
    }
    let mut selected = Vec::new();
    for object in object_set_value(registers, objects.index)? {
        let mut include =
            matches!((object, target), (ObjectReference::Live(a), TargetRef::Object(b)) if a == b);
        for color in &colors {
            include |= queries
                .object_has_color(object, *color)
                .ok_or_else(missing)?;
        }
        if include {
            selected.push(object.clone());
        }
    }
    if selected.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: selected.len(),
            maximum,
        });
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

#[cfg(any(test, feature = "test-support"))]
#[path = "evaluator_radiance_tests.rs"]
pub mod tests;
