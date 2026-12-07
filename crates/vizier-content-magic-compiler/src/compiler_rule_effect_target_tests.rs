use super::*;

pub(super) fn triggered_rule_effect_validates_its_target_and_declares_the_contract() {
    let effect = crate::EffectSpec::CreateRuleEffect {
        rule: CapturedRuleKind::CantBlock,
        recipient: crate::EffectRecipient::Target,
        duration: crate::EffectDuration::UntilEndOfTurn,
    };
    let program = lower_effect(&effect, crate::AbilityKind::Triggered).unwrap();
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    assert_eq!(
        program.operations.first(),
        Some(&Operation::ValidateTarget {
            target: program.parameters[0],
            target_spec: 1,
        })
    );
    assert!(
        program
            .required_capabilities
            .contains(&Capability::TargetValidation)
    );
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    let spell = lower_effect(&effect, crate::AbilityKind::Spell).unwrap();
    assert_eq!(spell.kind, ProgramKind::Resolution);
    assert!(
        !spell
            .required_capabilities
            .contains(&Capability::TargetValidation)
    );
}
