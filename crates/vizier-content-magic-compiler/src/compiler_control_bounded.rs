//! Permanent control of a bounded group of creature targets.
use crate::{
    AbilityAst, AbilitySpec, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec,
    PermanentType, TargetSpecPredicate,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, DurationKind, IterationAuthority, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

pub(crate) fn gain_control(maximum: u16) -> (AbilityAst, &'static str, &'static str) {
    let mut target = crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    target.minimum = 0;
    target.maximum = maximum;
    (
        crate::ability_spec::spell_effects(
            vec![target],
            vec![EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: EffectPlayer::AbilityController,
            }],
            Some(EffectDuration::Permanent),
        ),
        "spell.bounded_gain_control",
        "continuous.bounded_gain_control",
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 0
        || target_spec.maximum == 0
        || spec.duration != Some(EffectDuration::Permanent)
        || spec.effects.as_slice()
            != [EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: EffectPlayer::AbilityController,
            }]
    {
        return None;
    }
    let maximum = target_spec.maximum;
    let ability = Register::new(0, ValueType::Ability);
    let controller = Register::new(1, ValueType::Player);
    let targets = Register::new(2, ValueType::TargetSet);
    let controller_target = Register::new(3, ValueType::Target);
    let target = Register::new(4, ValueType::Target);
    let duration = Register::new(5, ValueType::Duration);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, controller],
        captures: crate::compiler_continuous_captures::target_controller_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            },
            Operation::AsTarget {
                out: controller_target,
                input: controller,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Capture {
                        capture_tag: 0,
                        value: target,
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: controller_target,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::Permanent,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    })
}
