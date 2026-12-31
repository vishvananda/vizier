//! "The Army you amassed": the creature that the amass chose, or the Army it
//! made (rule 701.47c). The amass is then an ordinary selection and action, so
//! a later instruction reads the chosen object and the new token.
//!
//! Work: one pass over the later instructions, then at run time two scans of
//! the battlefield.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate,
    Operation, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

use super::bindings::Scope;

/// Remember that a later instruction names what this amass chose.
pub(super) fn note_readers(
    scope: &mut Scope,
    result: u32,
    operation: &ir::Operation,
    later: &[ir::Instruction],
) {
    super::play_grant::note_countered(scope, result, operation, later);
    let amass = matches!(
        operation,
        ir::Operation::Keyword {
            action: ir::KeywordAction::Amass { .. },
            ..
        }
    );
    scope.amass_read = (amass
        && serde_json::to_value(later).is_ok_and(|later| names(&later, result)))
    .then_some(result);
}

/// Whether an object reference of the tree names `result`.
fn names(node: &serde_json::Value, result: u32) -> bool {
    match node {
        serde_json::Value::Object(fields) => {
            let here = fields
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|kind| kind == "Result" || kind == "Recorded")
                && fields
                    .get("args")
                    .and_then(|args| args.get("result"))
                    .and_then(serde_json::Value::as_u64)
                    == Some(u64::from(result));
            here || fields.values().any(|field| names(field, result))
        }
        serde_json::Value::Array(items) => items.iter().any(|item| names(item, result)),
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::String(_) => false,
    }
}

/// Emit the amass as a selection and an action, so that the instruction cursor
/// pauses at the choice of the Army and the earlier instructions are committed
/// first (rule 608.2c). Bind the amassed Army to `result`, when a later
/// instruction names it. `counters` says that the amass puts at least one
/// counter.
pub(super) fn emit(
    scope: &mut Scope,
    result: Option<u32>,
    (player, amount, subtype): (Register, Register, Register),
    counters: bool,
) -> bool {
    if !scope.emitter.capture_available(SELECTED_OBJECTS_CAPTURE) {
        return false;
    }
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    for capability in [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
    ] {
        scope.emitter.require(capability);
    }
    for kind in [ActionKind::Amass, ActionKind::ObjectSelection] {
        scope.emitter.require(Capability::CoreAction(kind));
        for capability in kind.contract().required_capabilities {
            scope.emitter.require(*capability);
        }
    }
    let slot = scope.emitter.continuation();
    let (operations, armies, chosen) =
        super::staged_actions::amass(&mut scope.emitter, player, (amount, subtype), slot);
    for operation in operations {
        scope.emitter.push(operation);
    }
    scope.amass_staged = true;
    let Some(result) = result else {
        return true;
    };
    // The amass puts its counters on one Army only, also when two tokens were
    // made for it.
    let battlefield = scope.emitter.register(ValueType::Region);
    let permanents = scope.emitter.register(ValueType::ObjectSet);
    let army = scope.emitter.register(ValueType::Subtype);
    let amassed = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::ResolveRegion {
        out: battlefield,
        kind: RegionKind::Battlefield,
        owner: None,
    });
    scope.emitter.push(Operation::Select {
        out: permanents,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![battlefield],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::ConstSubtype {
        out: army,
        value: "Army".to_owned(),
    });
    let mut made = vec![ObjectPredicate::Not(Box::new(ObjectPredicate::InSet {
        input: 3,
    }))];
    if counters {
        made.push(ObjectPredicate::HasCounter);
    }
    scope.emitter.push(Operation::SelectMatching {
        out: amassed,
        objects: permanents,
        predicate: ObjectPredicate::All(vec![
            super::staged_actions::controlled_army(),
            ObjectPredicate::Any(vec![
                ObjectPredicate::InSet { input: 2 },
                ObjectPredicate::All(made),
            ]),
        ]),
        inputs: vec![player, army, chosen, armies],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.selections.insert(result, (amassed, 1));
    scope.chosen_results.insert(result);
    true
}
