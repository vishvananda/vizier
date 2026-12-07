//! CR 719: Case framing composes ordinary typed abilities with a solved gate.
use crate::{AbilityAst, EffectCondition, EffectRecipient, EffectSpec, TriggerConditionSpec};
use vizier_rules::Program;

type Parsed = (AbilityAst, &'static str, &'static str);
pub(super) fn solve(condition: EffectCondition) -> Option<Parsed> {
    let mut ast = crate::ability_spec::trigger_ast(
        crate::ability_spec::step_trigger_spec(
            crate::TriggerStep::End,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
        ),
        vec![solve_effect()],
    );
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.intervening_condition =
            Some(TriggerConditionSpec::CaseUnsolved(Box::new(condition)));
    }
    // Refuse a condition that cannot be represented by the existing guard owner.
    // The unsolved marker alone must never erase the printed condition.
    crate::compiler_trigger_condition::program(&crate::AbilitySpec::from_ast(&ast))?;
    Some((ast, "case.to_solve", "case.solve"))
}
fn solve_effect() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
        designation: crate::ObjectDesignation::Solved,
        recipient: EffectRecipient::Source,
        optional: false,
    })
}
pub(super) fn type_count(count: u32, types: Vec<crate::PermanentType>) -> EffectCondition {
    let mut selector = crate::compiler_object_set::creature_selector(
        None,
        Some(EffectRecipient::AbilityController),
    );
    selector.permanent_types = types;
    EffectCondition::ObjectSetCountAtLeast {
        selector: Box::new(selector),
        count,
    }
}
pub(super) fn count_condition(condition: &EffectCondition) -> Option<Program> {
    let EffectCondition::ObjectSetCountAtLeast { selector, count } = condition else {
        return None;
    };
    Some(vizier_content_magic::case_program::count_condition(
        selector
            .permanent_types
            .iter()
            .fold(0, |bits, kind| bits | kind.runtime_bit()),
        *count,
    ))
}
pub(super) fn lower_effect(spec: &crate::AbilitySpec) -> Option<Program> {
    (spec.effects == [solve_effect()]).then(vizier_content_magic::case_program::solve)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if *effect != solve_effect() {
        return false;
    }
    hash.bytes(b"case-solve-v1");
    true
}
