//! CR 701.65: Airbend triggers share the same typed resolution action.
use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};
#[path = "compiler_airbend_lower.rs"]
mod lowering;
pub(super) use lowering::lower;

pub(crate) fn source_entry(
    trigger: TriggerSpec,
    targets: Vec<crate::TargetSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            targets,
            vec![EffectSpec::Airbend { optional: false }],
        ),
        "trigger.source_enters_airbend",
        "airbend",
    )
}

pub(crate) fn optional_targeted_subject(
    predicate: crate::TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.step = None;
    trigger.event = TriggerEventKind::BecomesTarget;
    trigger.subject = TriggerSubject::Any;
    trigger.exclude_source = true;
    trigger.object_filter = Some(predicate);
    (
        crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::Airbend { optional: true }]),
        "trigger.targeted_subject_airbend",
        "airbend",
    )
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Airbend { optional } = effect else {
        return false;
    };
    hash.bytes(b"airbend-v1");
    hash.bool(*optional);
    true
}
