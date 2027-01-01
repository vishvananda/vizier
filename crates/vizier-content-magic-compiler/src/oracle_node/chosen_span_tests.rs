//! Unordered pair reads require the same selection and reversed operands.
use super::*;

fn difference(a: u32, b: u32, second_result: u32) -> ir::Expr {
    let property = |index, result| {
        Box::new(ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Result {
                result: ir::ResultId(result),
                index,
                phase: ir::ObjectPhase::After,
            },
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        })
    };
    ir::Expr::Subtract(property(a, 5), property(b, second_result))
}

#[test]
fn unordered_range_requires_a_pair_of_the_same_selection() {
    let mut scope = Scope::default();
    let chosen = scope.emitter.register(vizier_rules::ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: chosen,
        capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
    });
    scope.selections.insert(5, (chosen, 2));
    let first = difference(0, 1, 5);
    let other = difference(1, 0, 5);
    assert!(chosen_span(&mut scope, &first, &other).is_none());
    scope.chosen_results.insert(5);
    assert!(chosen_span(&mut scope, &first, &first).is_none());
    assert!(chosen_span(&mut scope, &first, &difference(1, 0, 7)).is_none());
    scope.selections.insert(5, (chosen, 3));
    assert!(chosen_span(&mut scope, &first, &other).is_none());
    scope.selections.insert(5, (chosen, 2));
    let result = chosen_span(&mut scope, &first, &other).unwrap();
    assert!(matches!(scope.emitter.current_block(), [
        Operation::LoadCapture { .. },
        Operation::AggregateObjects {
            objects, out: high, reduction: ObjectReduction::Maximum, ..
        },
        Operation::AggregateObjects {
            objects: same, out: low, reduction: ObjectReduction::Minimum, ..
        },
        Operation::CheckedSubtract { left, right, out }
    ] if *objects == chosen && objects == same && high == left && low == right && *out == result));
}
