//! CR 719: Case framing composes ordinary typed abilities with a solved gate.
use crate::{EffectCondition, EffectRecipient, EffectSpec};
use vizier_rules::Program;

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
