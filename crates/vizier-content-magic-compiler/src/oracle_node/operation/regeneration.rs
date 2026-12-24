//! Regeneration shields (rule 701.19). A shield is made for one permanent, so
//! a group gets one shield for each member.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, IterationAuthority, Operation, ValueType};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering};
use super::super::objects;
use super::{act_on_object, single_object_action};

pub(super) fn regenerate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    // Only a permanent takes a shield, so a group of cards is not one.
    if matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            ..
        }
    ) {
        regenerate_each(lowering, scope, objects)?;
    } else {
        single_object_action(lowering, scope, objects, ActionKind::RegenerateObject, None)?;
    }
    // Rule 701.19c: the shield also heals the creature, which the
    // "Heal" keyword metadata names.
    scope.keyword_actions.insert("Regenerate");
    scope.keyword_actions.insert("Heal");
    Ok(())
}

/// The group is selected once, as the instruction is performed (rule 608.2h).
/// The work is one action for each member.
fn regenerate_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    group: &ir::ObjectSet,
) -> Lowered<()> {
    let selected = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, group)
    })?;
    let (set, maximum) = match selected {
        objects::Objects::One(object) => {
            let target = objects::as_target(scope, object);
            act_on_object(scope, ActionKind::RegenerateObject, target, None);
            return Ok(());
        }
        objects::Objects::Set(set, maximum) => (set, maximum),
    };
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let target = objects::as_target(scope, item);
    act_on_object(scope, ActionKind::RegenerateObject, target, None);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}
