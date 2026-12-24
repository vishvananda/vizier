use std::collections::BTreeSet;

use crate::{EffectDuration, EffectSpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    match effect {
        EffectSpec::PutCounterSetBasicLandType { counter, land_type } => {
            let counter_tag = counter.runtime_tag();
            let target = Register::new(0, ValueType::Target);
            let counter = Register::new(1, ValueType::Int);
            let land_type_register = Register::new(2, ValueType::Int);
            Some(Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: ProgramKind::Resolution,
                parameters: vec![target],
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([
                    Capability::TargetValidation,
                    Capability::CoreAction(ActionKind::MarkLandWithCounteredBasicLandType),
                ]),
                operations: vec![
                    Operation::ValidateTarget {
                        target,
                        target_spec: 1,
                    },
                    Operation::ConstInt {
                        out: counter,
                        value: counter_tag,
                    },
                    Operation::ConstInt {
                        out: land_type_register,
                        value: i64::from(land_type.runtime_bit()),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::MarkLandWithCounteredBasicLandType,
                        inputs: vec![target, counter, land_type_register],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
            })
        }
        EffectSpec::ArmCounterCleanup { counter } if kind == crate::AbilityKind::Triggered => {
            let counter_tag = counter.runtime_tag();
            let counter = Register::new(0, ValueType::Int);
            Some(Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: ProgramKind::TriggerResolution,
                parameters: Vec::new(),
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([Capability::CoreAction(
                    ActionKind::CreateMarkedLandCounterCleanup,
                )]),
                operations: vec![
                    Operation::ConstInt {
                        out: counter,
                        value: counter_tag,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateMarkedLandCounterCleanup,
                        inputs: vec![counter],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, Operation};

    use crate::{ActivationTiming, default_ruleset};

    #[test]
    fn cyclopean_shape_compiles_without_card_identity_dispatch() {
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000152","name":"Any Mire Marker","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Put a mire counter on target non-Swamp land. That land is a Swamp for as long as it has a mire counter on it. Activate only during your upkeep.\nWhen this artifact is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all mire counters from a land that a mire counter was put onto with this artifact but that a mire counter has not been removed from with this artifact."}"#,
            &ruleset,
        )
        .expect("mire marker");
        assert_eq!(
            compiled.abilities[0]
                .spec
                .activation
                .as_ref()
                .unwrap()
                .timing,
            ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
        );
        assert!(compiled.abilities.iter().all(|ability| {
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        }));
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::MarkLandWithCounteredBasicLandType,
                        ..
                    }
                ))
        );
        assert!(
            compiled.abilities[1]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateMarkedLandCounterCleanup,
                        ..
                    }
                ))
        );
    }
}

pub(super) fn lower_until_source_leaves_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::SetBasicLandTypeUntilSourceLeaves {
        land_type,
        until_controller_untap: false,
        duration: None,
    } = effect
    else {
        return None;
    };
    Some(
        crate::compiler_continuous_effect::basic_land_type_resolution(
            *land_type,
            EffectDuration::WhileSource,
        ),
    )
}

pub(super) fn lower_permanent_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::SetBasicLandTypeUntilSourceLeaves {
        land_type,
        until_controller_untap: false,
        duration: Some(EffectDuration::Permanent),
    } = effect
    else {
        return None;
    };
    Some(
        crate::compiler_continuous_effect::basic_land_type_resolution(
            *land_type,
            EffectDuration::Permanent,
        ),
    )
}

#[cfg(test)]
mod liege_tests {

    #[test]
    fn clauses_compile_without_card_identity_dispatch() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Any Forest Liege","layout":"normal","mana_cost":"{3}{G}{G}{G}","type_line":"Creature — Avatar","oracle_text":"As long as Any Forest Liege isn't attacking, its power and toughness are each equal to the number of Forests you control. As long as Any Forest Liege is attacking, its power and toughness are each equal to the number of Forests defending player controls.\n{T}: Target land becomes a Forest until this creature leaves the battlefield.","power":"*","toughness":"*"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("Gaea ruleset"))
                .expect("Gaea clauses");
        assert_eq!(compiled.abilities.len(), 2);
        let count = crate::CharacteristicExpression::Count(
            crate::CharacteristicCount::SourceControllerOrAttackingDefenderForests,
        );
        assert_eq!(
            crate::decode_static_operation(&compiled.abilities[0].program),
            Ok(crate::StaticOperation::DefinePowerToughness {
                power: Some(count.clone()),
                toughness: Some(count),
            })
        );
        let ability = &compiled.abilities[1];
        assert!(matches!(
            ability.program.parameters.as_slice(),
            [target, definition]
                if target.value_type == vizier_rules::ValueType::Target
                    && definition.value_type == vizier_rules::ValueType::Ability
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        assert!(
            !ability
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert_eq!(
            ability
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>(),
            [Ok(crate::StaticOperation::SetCapturedBasicLandType {
                target_capture: 0,
                land_type_capture: 1,
                until_controller_untap: false,
            })]
        );
    }
}
