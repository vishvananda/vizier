use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

#[cfg(test)]
use crate::AbilityAst;
use crate::{EffectDuration, EffectRecipient, EffectSpec, ReplacementEffectSpec};

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::ReplacementEffect(
            ReplacementEffectSpec::UntapDuringControllersUntapStep {
                recipient: EffectRecipient::Target,
            }
        )]
    ) && spec.duration.is_none()
    {
        return Some(lower_next_step_restriction(spec.kind));
    }
    if !matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::SetTapped {
                tapped: true,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::ReplacementEffect(ReplacementEffectSpec::UntapDuringControllersUntapStep {
                recipient: EffectRecipient::Target,
            },),
        ]
    ) || spec.duration != Some(EffectDuration::WhileSourceRemainsTapped)
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let tapped = Register::new(2, ValueType::Bool);
    let duration = Register::new(3, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: vec![CaptureSpec {
            tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Capture {
                capture_tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::WhileSourceRemainsTapped,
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

pub(super) fn source_shroud_tap_resolution(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::GrantKeyword {
            keyword: crate::GrantedKeyword::Shroud,
            recipient: EffectRecipient::Source,
        },
        EffectSpec::ReplacementEffect(ReplacementEffectSpec::UntapDuringControllersUntapStep {
            recipient: EffectRecipient::Source,
        }),
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::Source,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.duration == Some(EffectDuration::UntilEndOfTurn)).then_some(())?;
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let source_target = Register::new(2, ValueType::Target);
    let tapped = Register::new(3, ValueType::Bool);
    let shroud_duration = Register::new(4, ValueType::Duration);
    let untap_duration = Register::new(5, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: vec![CaptureSpec {
            tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
        ]),
        operations: vec![
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![source_target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Capture {
                capture_tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                value: source,
            },
            Operation::ConstDuration {
                out: shroud_duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, shroud_duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstDuration {
                out: untap_duration,
                value: DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep,
                },
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, untap_duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

fn lower_next_step_restriction(kind: crate::AbilityKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::RestrictObjectUntap),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION,
            },
            Operation::ApplyAction {
                kind: ActionKind::RestrictObjectUntap,
                inputs: vec![target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PermanentType, TargetSpecPredicate};

    #[test]
    fn target_untap_restriction_composes_target_duration_and_actions() {
        crate::compiler_tap_next_untap::tests::compiles_and_renders_tap_restriction_with_riders_and_activation();
        assert_next_untap_restriction_uses_one_shot_duration();
        assert_nonflying_attacking_target_preserves_target_qualifiers();
    }

    fn assert_next_untap_restriction_uses_one_shot_duration() {
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "{1}: Target creature doesn't untap during its controller's next untap step.",
            "Artifact",
        );
        let program = &compiled.abilities[0].program;
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ConstDuration {
                value: DurationKind::UntilNextStep { .. },
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RestrictObjectUntap,
                ..
            }
        )));
    }

    fn assert_nonflying_attacking_target_preserves_target_qualifiers() {
        let source = include_str!("../../../fixtures/cards/sets/ICE/candidates.jsonl")
            .lines()
            .find(|line| line.contains("\"name\":\"Ice Floe\""))
            .expect("Ice Floe fixture");
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("Ice Floe");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("Ice Floe activation");
        assert!(matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects { targets, .. }
                if matches!(
                    &targets[0].predicate,
                    crate::TargetSpecPredicate::AttackingSourceControllerCreature {
                        excluded_keywords,
                    }
                    if excluded_keywords == &[crate::GrantedKeyword::Flying]
                )
        ));
    }

    #[test]
    fn full_card_compiles_without_source_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000520","name":"Generic Gremlin","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Gremlin","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Tap target artifact. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("generic card compiles");
        assert_eq!(compiled.abilities.len(), 2);
        let ability = &compiled.abilities[1];
        assert!(matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects { targets, effects, duration, .. }
                if matches!(&targets[0].predicate, TargetSpecPredicate::PermanentTypes(types)
                    if types == &[PermanentType::Artifact])
                    && matches!(effects.as_slice(), [
                        EffectSpec::SetTapped { tapped: true, recipient: EffectRecipient::Target },
                        EffectSpec::ReplacementEffect(
                            ReplacementEffectSpec::UntapDuringControllersUntapStep {
                                recipient: EffectRecipient::Target,
                            },
                        ),
                    ])
                    && duration == &Some(EffectDuration::WhileSourceRemainsTapped)
        ));
        assert!(
            compiled.abilities[1]
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::CreateReplacementEffect))
        );
    }
}
