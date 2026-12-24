//! "This escapes with ...": counters and tapping that apply to the entry of a
//! permanent only when it escaped (rules 614.1c and 702.138c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, ObjectStateFact, Operation, ProgramKind};

use super::super::bindings::{Bindings, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{NodeAbility, flow, group};

/// The source's own entry, only when it escaped.
pub(super) fn own_entry(objects: &ir::ObjectFilter) -> bool {
    let escaped = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::State(ir::ObjectState::Escaped))
    };
    let source = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    };
    matches!(objects, ir::ObjectFilter::AllOf(parts)
        if matches!(parts.as_slice(), [a, b]
            if (escaped(a) && source(b)) || (source(a) && escaped(b))))
}

/// "This escapes with ...": the changes apply to the entry of a spell that
/// was cast with escape (rules 614.1c and 702.138c). The condition program
/// reads the cast method of the entering spell. A card that enters without a
/// cast did not escape.
pub(super) fn entry(lowering: &mut Lowering, body: &ir::Program) -> Lowered<NodeAbility> {
    if body.instructions.is_empty() {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no escape entry change but counters or tapping"),
        ));
    }
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.entering_source = true;
    scope.bindings = Bindings::with_source();
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse("Program", body, NodeCapability::Binding("entering source"))
    })?;
    scope.controller();
    let holds = flow::object_matches(
        lowering,
        &mut scope,
        source,
        ObjectPredicate::State(ObjectStateFact::Escaped),
        Vec::new(),
    )?;
    scope.emitter.push(flow::conditional(
        holds,
        false,
        Vec::new(),
        vec![Operation::Fail { code: 1 }],
    ));
    let program = scope.emitter.finish(ProgramKind::TriggerCondition);
    let mut parts = Vec::new();
    for instruction in &body.instructions {
        let Some(change @ (ir::EventChange::SetTapped(true) | ir::EventChange::AddCounters { .. })) =
            super::modification(instruction)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("no escape entry change but counters or tapping"),
            ));
        };
        let change = lowering.field("operation", |lowering| {
            super::entry_change(lowering, change)
        })?;
        parts.push(group::NodePart {
            condition: Some(program.clone()),
            ..group::part(NodeAbility::Replacement(change), group::PartRole::Printed)
        });
    }
    Ok(group::printed_parts(parts))
}
