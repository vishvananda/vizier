//! An isolated optional payment of counters distributed among controlled creatures.

use super::{
    ActionKind, Capability, Extent, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, Operation, Payment,
    Resolution, Scope, ValueType, accepted_payment, branch, conditional, ir, objects,
};
use vizier_rules::{CaptureKind, CaptureSpec, PERFORMED_COUNTERS_TAKEN_CAPTURE};

/// Accept only a single component with the actor, domain and counter kind fixed.
fn holders(cost: &ir::Cost) -> Option<&ir::ObjectSet> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [ir::CostPart::RemoveCounters { removals }] = cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients:
                ir::Recipients::Objects(
                    set @ ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ir::ObjectKind::Permanent,
                        filter: ir::ObjectFilter::AllOf(filters),
                    },
                ),
            kind: Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1)),
            amount: ir::CounterAmount::AmongThem(ir::Count::AnyNumber),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let [first, second] = filters.as_slice() else {
        return None;
    };
    let creature =
        |f: &ir::ObjectFilter| matches!(f, ir::ObjectFilter::CardType(CardType::Creature));
    let controlled = |f: &ir::ObjectFilter| {
        matches!(
            f,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    ((creature(first) && controlled(second)) || (controlled(first) && creature(second)))
        .then_some(set)
}

/// Only this exact receipt and source placement is admitted. Rewriting the
/// recipient to a live battlefield set lets payment proceed after source departure.
fn continuation(pair: &Payment<'_>) -> Option<ir::Program> {
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = pair.then.instructions.as_slice()
    else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    if placement.selection.is_some()
        || !matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(1, 1)
        )
        || !matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return None;
    }
    let ir::Expr::Multiply(left, right) = &placement.amount else {
        return None;
    };
    if !matches!(left.as_ref(), ir::Expr::Constant(2))
        || !matches!(right.as_ref(), ir::Expr::PaidCountersRemoved { payment: ir::PaymentRef::Resolution(id), component } if id.0 == pair.receipt && component == &[0])
    {
        return None;
    }
    let mut program = pair.then.clone();
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = program.instructions.as_mut_slice()
    else {
        return None;
    };
    placements[0].recipients = ir::Recipients::Objects(ir::ObjectSet::InZone {
        objects: Box::new(ir::ObjectSet::One(ir::ObjectRef::Source)),
        zone: ir::EventZone::Battlefield,
    });
    Some(program)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    sole: bool,
) -> Option<Lowered<()>> {
    let set = holders(pair.cost)?;
    let reward = continuation(pair)?;
    if !sole
        || !pair.last
        || !pair.optional
        || pair.negated
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || !pair.otherwise.instructions.is_empty()
        || scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || scope.bindings.announces()
        || !scope.bindings.has_source()
        || !scope.emitter.body_is_empty()
        || scope.optional_resolution
        || scope.payment.is_some()
        || scope.removed_counter_count.is_some()
    {
        return None;
    }
    Some((|| {
        let player = scope.controller();
        let accepted = accepted_payment::ask(scope, player);
        scope.emitter.open_block();
        let result = (|| {
            let (objects, maximum) = objects::lower_objects(lowering, scope, set)?.into_set(scope);
            let kind = scope
                .emitter
                .constant(crate::CounterKind::PlusOnePlusOne.runtime_tag());
            let minimum = scope.emitter.constant(0);
            let limit = scope.emitter.constant(i64::MAX);
            let tag = PERFORMED_COUNTERS_TAKEN_CAPTURE;
            scope.emitter.capture(CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            });
            scope.emitter.require(Capability::StateQuery);
            let before = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::LoadCapture {
                out: before,
                capture_tag: tag,
            });
            super::super::operation::apply(
                scope,
                ActionKind::RemoveChosenCountersOfKind,
                vec![player, objects, kind, minimum, limit],
                maximum.min(MAXIMUM_BOUNDED_ITEMS),
            );
            let after = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::LoadCapture {
                out: after,
                capture_tag: tag,
            });
            let delta = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedSubtract {
                out: delta,
                left: after,
                right: before,
            });
            scope.removed_counter_count = Some((pair.receipt, Some(delta)));
            let lowered = branch(lowering, scope, "then", &reward);
            scope.removed_counter_count = None;
            for operation in lowered? {
                scope.emitter.push(operation);
            }
            Ok(())
        })();
        let consequence = scope.emitter.close_block();
        result?;
        scope
            .emitter
            .push(conditional(accepted, false, consequence, Vec::new()));
        Ok(())
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::bindings::Bindings;
    use crate::oracle_node::body::lower_program;

    fn input() -> serde_json::Value {
        serde_json::from_str(r#"{"instructions":[{"args":{"operation":{"args":{"cost":{"parts":[{"RemoveCounters":{"removals":[{"amount":{"AmongThem":"AnyNumber"},"kind":{"PowerToughness":[1,1]},"player":{"kind":"AbilityController"},"recipients":{"args":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"Objects"},"selection":null}]}}]},"optional":true,"player":{"kind":"AbilityController"}},"kind":"PayCost"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":0,"kind":"PaymentChosen"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"args":{"placements":[{"amount":{"args":[{"args":2,"kind":"Constant"},{"args":{"component":[0],"payment":{"Resolution":0}},"kind":"PaidCountersRemoved"}],"kind":"Multiply"},"kind":{"PowerToughness":[1,1]},"recipients":{"args":{"args":{"kind":"Source"},"kind":"One"},"kind":"Objects"},"selection":null}]},"kind":"PutCounters"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"}]}"#).unwrap()
    }

    fn compile(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            source_event: true,
            ..Scope::default()
        };
        lower_program(&mut Lowering::default(), &mut scope, &program).map_err(|_| ())?;
        Ok(scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution))
    }

    #[test]
    fn distributed_counter_payment_snapshots_only_the_accepted_action() {
        let program = compile(input()).unwrap();
        assert!(
            program
                .captures
                .iter()
                .any(|capture| capture.tag == PERFORMED_COUNTERS_TAKEN_CAPTURE)
        );
        let paid = program
            .operations
            .iter()
            .find_map(|operation| {
                if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = operation
                {
                    assert!(else_operations.is_empty());
                    Some(then_operations)
                } else {
                    None
                }
            })
            .expect("payment conditional");
        let index = paid
            .iter()
            .position(|operation| {
                matches!(operation, Operation::ApplyAction {
            kind: ActionKind::RemoveChosenCountersOfKind, inputs, continuation_slot: Some(_), ..
        } if inputs.len() == 5)
            })
            .expect("counter choice action");
        let Operation::LoadCapture {
            out: before,
            capture_tag: a,
        } = paid[index - 1]
        else {
            panic!("before");
        };
        let Operation::LoadCapture {
            out: after,
            capture_tag: b,
        } = paid[index + 1]
        else {
            panic!("after");
        };
        assert_eq!(
            (a, b),
            (
                PERFORMED_COUNTERS_TAKEN_CAPTURE,
                PERFORMED_COUNTERS_TAKEN_CAPTURE
            )
        );
        assert!(
            matches!(paid[index + 2], Operation::CheckedSubtract { left, right, .. } if left == after && right == before)
        );
        assert!(paid.iter().any(|op| matches!(
            op,
            Operation::ForEach { .. } | Operation::Simultaneous { .. }
        )));
    }

    #[test]
    fn distributed_counter_payment_refuses_unrelated_receipts_and_costs() {
        let original = input();
        for (pointer, replacement) in [
            (
                "/instructions/0/args/operation/args/cost/parts/0/RemoveCounters/removals/0/player/kind",
                serde_json::json!("Active"),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/RemoveCounters/removals/0/amount/AmongThem",
                serde_json::json!({"Exactly":{"kind":"Constant","args":1}}),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/placements/0/amount/args/1/args/component",
                serde_json::json!([1]),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/placements/0/amount/args/1/args/payment/Resolution",
                serde_json::json!(9),
            ),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(pointer).unwrap() = replacement;
            assert!(compile(changed).is_err(), "{pointer}");
        }
    }
}
