use super::{Lowered, Lowering, NodeCapability, Scope, ir};
/// Collect each operation independently before finishing the bounded group procedure.
pub(super) fn counter_control_operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    use super::super::bindings::CounterControl as Stage;
    let next = if let (
        Some(Stage::Announced { counters, control }),
        ir::Operation::PutCounters { placements },
    ) = (scope.counter_control, operation)
    {
        if !matches!(placements.as_slice(), [p] if p.selection.is_none()
            && matches!(p.amount, ir::Expr::Constant(1))
            && matches!(p.kind, oracle_ir::counter::CounterKind::PowerToughness(1, 1))
            && matches!(&p.recipients, ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) if slot.0 == counters))
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("counter placement operands"),
            ));
        }
        Stage::Counters { control }
    } else if let (
        Some(Stage::Control { control }),
        ir::Operation::SetTapped {
            objects,
            tapped: false,
        },
    ) = (scope.counter_control, operation)
    {
        if !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) if slot.0 == control)
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("untap recipient"),
            ));
        }
        Stage::Untapped { control }
    } else if matches!(
        scope.counter_control,
        Some(Stage::Counters { .. } | Stage::Untapped { .. })
    ) {
        super::super::continuous::counter_control_change(scope, operation).ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("counter and control continuous operand"),
            )
        })?
    } else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("counter and control operands"),
        ));
    };
    if matches!(next, Stage::Counters { .. }) {
        scope.keyword_actions.insert("Support");
    }
    if next == Stage::Complete {
        // The runtime procedure selects each legal group separately and applies
        // counter proposals simultaneously before the control and untap.
        let program = vizier_content_magic::support_temporary_control_program::program();
        let mut emitter = super::super::emit::Emitter::default();
        if !emitter.install_unbound_sole_program(program) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("counter and control program"),
            ));
        }
        scope.emitter = emitter;
        scope.continuous = vec![
            crate::compiler_continuous_effect::captured_controller_contribution(
                crate::compiler_continuous_captures::target_controller_effect_captures(),
            ),
            crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                crate::GrantedKeyword::Haste,
                crate::compiler_continuous_captures::target_effect_captures()[0],
            ),
        ];
        scope.keywords.push(crate::GrantedKeyword::Haste);
    }
    scope.counter_control = Some(next);
    Ok(())
}

/// Support zero has no recipients and emits no counter change.
pub(super) fn consume_empty_group(scope: &mut Scope, placement: &ir::CounterPlacement) -> bool {
    if let Some(slot) = scope.bindings.empty_creature_group
        && matches!(&placement.recipients, ir::Recipients::Objects(ir::ObjectSet::Targets(group)) if group.0 == slot)
        && placement.selection.is_none()
        && matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(1, 1)
        )
        && matches!(placement.amount, ir::Expr::Constant(1))
    {
        scope.bindings.empty_creature_group = None;
        scope.keyword_actions.insert("Support");
        return true;
    }
    false
}

#[cfg(test)]
mod counter_control_tests {
    use super::{Lowering, Scope, counter_control_operation, ir};
    use crate::oracle_node::bindings::CounterControl;

    #[test]
    fn counter_control_refuses_changed_counter_and_recipient() {
        let original = serde_json::json!({
            "kind": "PutCounters", "args": {"placements": [{
                "amount": {"kind":"Constant", "args":1},
                "kind": {"PowerToughness":[1,1]},
                "recipients": {"kind":"Objects", "args":{"kind":"Targets", "args":0}},
                "selection": null
            }]}
        });
        for (pointer, replacement) in [
            ("/args/placements/0/amount/args", serde_json::json!(2)),
            (
                "/args/placements/0/kind/PowerToughness/1",
                serde_json::json!(0),
            ),
            (
                "/args/placements/0/recipients/args/args",
                serde_json::json!(1),
            ),
        ] {
            let mut input = original.clone();
            *input.pointer_mut(pointer).unwrap() = replacement;
            let operation: ir::Operation = serde_json::from_value(input).unwrap();
            let mut scope = Scope {
                counter_control: Some(CounterControl::Announced {
                    counters: 0,
                    control: 1,
                }),
                ..Scope::default()
            };
            assert!(
                counter_control_operation(&mut Lowering::default(), &mut scope, &operation)
                    .is_err(),
                "{pointer}"
            );
            assert_eq!(
                scope.counter_control,
                Some(CounterControl::Announced {
                    counters: 0,
                    control: 1
                })
            );
        }
    }
}
