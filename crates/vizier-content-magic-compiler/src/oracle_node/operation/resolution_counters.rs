//! "Distribute N counters among any number of objects": the controller
//! chooses the objects and their shares while the object resolves (rules
//! 608.2c and 608.2d).

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS};

use super::apply;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::objects::{Objects, lower_objects};
use crate::oracle_node::{values, vocabulary};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    kind: &oracle_ir::counter::CounterKind,
    amount: &ir::Expr,
) -> Lowered<()> {
    let kind = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    let Objects::Set(candidates, _) = lowering.field("objects", |lowering| {
        lower_objects(lowering, scope, objects)
    })?
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Slot("one object to distribute counters among"),
        ));
    };
    let total = values::nonnegative(lowering, scope, amount)?;
    let chooser = scope.controller();
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(kind));
    let counter = scope.emitter.constant(kind.runtime_tag());
    scope.emitter.require(Capability::CounterChangeProposal);
    apply(
        scope,
        ActionKind::DistributeCountersAtResolution,
        vec![chooser, candidates, counter, total],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}
