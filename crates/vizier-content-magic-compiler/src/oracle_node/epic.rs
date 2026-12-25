//! Epic (rule 702.50a). The spell program says nothing: the companion ability
//! of the face carries the copy at each upkeep, and the engine arms it as the
//! spell resolves.
//!
//! Work: one test of the instruction.

use oracle_ir_grammar::model::ir;

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::keyword_action::controller_acts;
use crate::{
    AbilityAst, AbilityZone, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if scope.resolution != Resolution::Spell
        || !scope.final_step
        || scope.keyword_actions.contains("Epic")
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("epic other than once as the last step of its spell"),
        ));
    }
    scope.keyword_actions.insert("Epic");
    Ok(())
}

/// The ability that the engine reads from the face of an epic spell.
pub(super) fn companion_ast() -> AbilityAst {
    let mut trigger = super::trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    trigger.step = Some(TriggerStep::Upkeep);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![AbilityZone::Stack],
        targets: Vec::new(),
        mode_choice: None,
        effects: Vec::new(),
        duration: None,
    }
}
