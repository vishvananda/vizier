//! What the bound parts of one program can hold beside each other.

use oracle_ir_grammar::model::ir;

use super::Frame;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{group, next_spell, payment_input};

/// Refuse a program whose grant, scheduled part or cost object has no slot
/// beside the others.
pub(super) fn check_cost_bindings(
    lowering: &mut Lowering,
    frame: Frame,
    scope: &Scope,
    targets: &[crate::TargetSpec],
    program: &ir::Program,
) -> Lowered<()> {
    if scope.bindings.empty_creature_group.is_some() {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unused empty target group"),
        ));
    }
    if !scope.continuous_grants.is_empty()
        && (scope.land_return.is_some()
            || scope.keyword_actions.contains("Cloak")
            || scope
                .scheduled
                .as_ref()
                .is_some_and(|part| !matches!(part.role, group::PartRole::Scheduled)))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("distinct grant and scheduled companion"),
        ));
    }
    if !next_spell::granted_trigger_kept(scope) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("linked spell trigger"),
        ));
    }
    // The return of an earthbent land is found by its ordinal, and a created
    // ability by the role of its link.
    if scope.scheduled.as_ref().is_some_and(|part| {
        scope.land_return.is_some()
            && part.role != group::PartRole::Scheduled
            && part.created_role().is_none()
            || scope.keyword_actions.contains("Cloak")
    }) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("multiple internal abilities"),
        ));
    }
    if let Some(payment_input::PaidObject::RandomDiscard(component)) = scope.payment_input
        && let Some(paid) = scope.paid_object
    {
        let valid_frame = matches!(frame, Frame::Activated {
            payment_input: Some(payment_input::PaidObject::RandomDiscard(index)),
            ..
        } if index == component);
        let inputs = scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::Resolution);
        let mut sets = inputs
            .parameters
            .iter()
            .filter(|input| input.value_type == vizier_rules::ValueType::ObjectSet);
        if !valid_frame
            || scope.object_choice.is_some()
            || sets.next() != Some(&paid)
            || sets.next().is_some()
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("ambiguous random discard payment result"),
            ));
        }
    }
    if let Some(payment_input::PaidObject::ReturnedActivation(component)) = scope.payment_input
        && let Some(paid) = scope.paid_object
    {
        let valid_frame = matches!(frame, Frame::Activated {
            cost_object: true,
            payment_input: Some(payment_input::PaidObject::ReturnedActivation(index)),
            ..
        } if index == component);
        let program_inputs = scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::Resolution);
        let source = scope.bindings.bound_source_object();
        let controller = scope.bindings.bound_controller();
        let valid_inputs = source.is_some_and(|source| {
            source != paid
                && program_inputs
                    .parameters
                    .iter()
                    .filter(|input| **input == source)
                    .count()
                    == 1
                && program_inputs
                    .parameters
                    .iter()
                    .filter(|input| **input == paid)
                    .count()
                    == 1
                && program_inputs
                    .parameters
                    .iter()
                    .all(|input| *input == source || *input == paid || Some(*input) == controller)
        });
        if !valid_frame
            || !targets.is_empty()
            || scope.object_choice.is_some()
            || !valid_inputs
            || !scope
                .emitter
                .capture_available(super::super::emit::EXPLICIT_SOURCE.tag)
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("returned activation object"),
            ));
        }
    }
    let casting_mana = frame == Frame::Spell
        && targets.is_empty()
        && matches!(
            scope.payment_input,
            Some(payment_input::PaidObject::Casting | payment_input::PaidObject::CastingSacrifice)
        )
        && scope.mana_productions == 1
        && scope.number_choice.as_ref().is_none_or(|choice| {
            matches!(
                choice.maximum,
                crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
            )
        });
    let activation_mana = matches!(
        frame,
        Frame::Activated {
            payment_input: Some(payment_input::PaidObject::Activation(_)),
            ..
        }
    ) && targets.is_empty()
        && scope.mana_productions == 1
        && scope.number_choice.is_none();
    if scope.paid_object.is_some()
        && scope.mana_productions != 0
        && !casting_mana
        && !activation_mana
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("cost object in mana production"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod returned_activation_tests {
    use super::*;
    use vizier_rules::ValueType;

    #[test]
    fn returned_input_requires_the_unique_activation_object_binding() {
        let program = ir::Program {
            instructions: vec![],
        };
        let mut scope = Scope {
            payment_input: Some(payment_input::PaidObject::ReturnedActivation(1)),
            ..Scope::default()
        };
        scope.bindings = crate::oracle_node::bindings::Bindings::with_source();
        let paid = payment_input::returned_activation_before(&mut scope).unwrap();
        let source = scope.bindings.bound_source_object().unwrap();
        let frame = Frame::Activated {
            variable_x: false,
            cost_object: true,
            payment_input: scope.payment_input,
            source_stays: false,
        };
        assert!(
            check_cost_bindings(&mut Lowering::default(), frame, &scope, &[], &program).is_ok()
        );
        assert!(
            check_cost_bindings(
                &mut Lowering::default(),
                Frame::Spell,
                &scope,
                &[],
                &program
            )
            .is_err()
        );
        super::super::captures::capture_resolution_source(
            &mut Lowering::default(),
            frame,
            &mut scope,
            &program,
        )
        .unwrap();
        let emitted = scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::Resolution);
        let marker = super::super::super::emit::EXPLICIT_SOURCE;
        assert!(emitted.captures.contains(&marker));
        assert!(emitted.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::Capture { capture_tag, value }
                if *capture_tag == marker.tag && *value == source && *value != paid
        )));
        // A marker collision and unrelated inputs are refused.
        assert!(
            check_cost_bindings(&mut Lowering::default(), frame, &scope, &[], &program).is_err()
        );
        let mut scope = Scope {
            payment_input: Some(payment_input::PaidObject::ReturnedActivation(1)),
            ..Scope::default()
        };
        scope.bindings = crate::oracle_node::bindings::Bindings::with_source();
        payment_input::returned_activation_before(&mut scope).unwrap();
        for value_type in [ValueType::Object, ValueType::ObjectSet, ValueType::Int] {
            let mut extra = Scope {
                payment_input: scope.payment_input,
                ..Scope::default()
            };
            extra.bindings = crate::oracle_node::bindings::Bindings::with_source();
            payment_input::returned_activation_before(&mut extra).unwrap();
            extra.emitter.parameter(value_type);
            assert!(
                check_cost_bindings(&mut Lowering::default(), frame, &extra, &[], &program)
                    .is_err()
            );
        }
    }
}
