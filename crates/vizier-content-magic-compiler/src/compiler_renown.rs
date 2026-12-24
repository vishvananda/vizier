//! CR 702.112, lowered as a source combat-damage trigger with an intervening if.
#[cfg(test)]
use crate::AbilityAst;
use crate::{
    AbilityKind, AbilitySpec, EffectSpec, TargetSpecPredicate, TriggerConditionSpec,
    TriggerEventKind, TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[cfg(test)]
pub(crate) fn renown(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_triggers::damage_trigger_ast(
        TriggerSubject::SourceCombatDamage,
        Some(TargetSpecPredicate::Player),
        EffectSpec::Renown { amount },
    );
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.intervening_condition = Some(TriggerConditionSpec::SourceNotRenowned);
    }
    (ast, "keyword.renown", "keyword.renown")
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Renown { amount }] = spec.effects.as_slice() else {
        return None;
    };
    let trigger = spec.trigger.as_ref()?;
    (spec.kind == AbilityKind::Triggered
        && spec.targets.is_empty()
        && *amount >= 0
        && trigger.event == TriggerEventKind::Damage
        && trigger.subject == TriggerSubject::SourceCombatDamage
        && trigger.object_filter == Some(TargetSpecPredicate::Player)
        && trigger.intervening_condition == Some(TriggerConditionSpec::SourceNotRenowned))
    .then_some(())?;
    let source = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let quantity = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Renown),
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: quantity,
                value: *amount,
            },
            Operation::ApplyAction {
                kind: ActionKind::Renown,
                inputs: vec![source, quantity],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Renown { amount } = effect else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::objects::EFFECT_RENOWN);
    hash.i64(*amount);
    true
}

#[cfg(test)]
pub(crate) mod tests;
