use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, ValueType,
};

use crate::{
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, EffectRecipient,
    EffectSpec,
};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::All,
            recipient: EffectRecipient::AbilityController,
            source: DamageSourceSpec::UnblockedCombatCreatures,
            outcome: DamageReplacementOutcome::RedirectToSource,
        })
    ) {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    let duration = Register::new(1, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateReplacementEffect,
        )]),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
