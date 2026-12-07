//! Magic's initial day designation and subsequent day/night change subscription.
use crate::{AbilityAst, EffectSpec, StaticRuleEffect};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn initialize_day() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::InitializeDayAsEnters,
        )),
        "static.initialize_day_as_enters",
        "day_night.entry",
    )
}

pub(crate) fn program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::InitializeDayAsEnters,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::InitializeDayAsEnters,
                inputs: vec![incoming],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn day_night_change_trigger() -> crate::TriggerSpec {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::DayNightChanged;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Any;
    trigger
}

pub(crate) fn draw_on_day_night_change() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            day_night_change_trigger(),
            vec![EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(1),
                recipient: crate::EffectRecipient::AbilityController,
            })],
        ),
        "trigger.day_night_change_draw",
        "trigger.day_night_change_draw",
    )
}

#[cfg(test)]
#[path = "compiler_day_entry_tests.rs"]
pub(crate) mod tests;
