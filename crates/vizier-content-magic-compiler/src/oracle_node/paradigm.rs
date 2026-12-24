//! Paradigm (rule 702.192a). The resolving spell exiles itself, and the first
//! such spell of its name arms a copy cast at each of its controller's first
//! main phases for the rest of the game. The spell program says nothing: the
//! companion ability of the face carries both parts, and its program is the
//! cast of a copy of an exiled card that cipher uses.
//!
//! Work: one test of the instruction.

use oracle_ir_grammar::model::ir;

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::keyword_action::controller_acts;
use crate::{
    AbilityAst, AbilityZone, EffectSpec, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject,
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
        || scope.keyword_actions.contains("Paradigm")
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("paradigm other than once as the last step of its spell"),
        ));
    }
    scope.keyword_actions.insert("Paradigm");
    Ok(())
}

/// The ability that the engine reads from the face of a paradigm spell.
pub(super) fn companion_ast() -> AbilityAst {
    let mut trigger = super::trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    trigger.step = Some(TriggerStep::FirstMainPhase);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![AbilityZone::Stack],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::CipherCastCopy],
        duration: None,
    }
}
