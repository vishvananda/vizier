//! CR 710: flipping changes a permanent's status, never transforms it back.
use crate::{AbilityAst, EffectSpec, GrantedKeyword};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn lower(kind: ProgramKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(ActionKind::FlipObject)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::FlipObject,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn activation(
    activation: crate::ActivationSpec,
    costs: impl IntoIterator<Item = crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::ability_spec::activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::FlipSource],
        None,
    );
    if let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    {
        additional_costs.extend(costs);
    }
    (ast, "activated.flip_source", "layout.flip")
}

pub(crate) fn keyword_state(keyword: GrantedKeyword) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::StateTrigger;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Any;
    trigger.observation_condition = Some(crate::TriggerObservationCondition::SourceHasKeyword(
        keyword,
    ));
    (
        crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::FlipSource]),
        "trigger.state_keyword_flip_source",
        "layout.flip_keyword_state",
    )
}

/// Observe the threshold when the state trigger is collected. It is not an
/// intervening-if condition: life may change before the flip resolves.
pub(crate) fn life_state(minimum: i64) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::StateTrigger;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Any;
    trigger.observation_condition = Some(crate::TriggerObservationCondition::PermanentSet(
        crate::EffectCondition::Not(Box::new(
            crate::EffectCondition::SourceControllerLifeAtMost(minimum.checked_sub(1)?),
        )),
    ));
    Some((
        crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::FlipSource]),
        "trigger.state_life_flip_source",
        "layout.flip_life_state",
    ))
}

pub(crate) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    if *effect != EffectSpec::FlipSource {
        return None;
    }
    let kind = match kind {
        crate::AbilityKind::Activated | crate::AbilityKind::Spell => ProgramKind::Resolution,
        crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
        crate::AbilityKind::Static => return None,
    };
    Some(lower(kind))
}
