use crate::{
    AbilityAst, AbilityZone, EffectSpec, ResolutionNumberExpression, SourceTapCondition, TokenSpec,
    TriggerControllerScope, TriggerStep, TriggerSubject,
};

pub(crate) fn trigger(minimum: u32) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::CreateToken {
                    count: ResolutionNumberExpression::Constant(1),
                    token: TokenSpec {
                        mana_cost: None,
                        entry_mode: crate::TokenEntryMode::Standard,
                        transform_into: None,
                        name: "Copy Token".to_owned(),
                        copy_target: true,
                        colors: Vec::new(),
                        supertypes: Vec::new(),
                        permanent_types: vec![crate::PermanentType::Artifact],
                        subtypes: Vec::new(),
                        power: 0,
                        toughness: 0,
                        keywords: Vec::new(),
                        abilities: Vec::new(),
                        abilities_as_sentence: false,
                        self_reference_is_creature: false,
                    },
                },
                EffectSpec::WinIfArtifactNameGroupAtLeast { minimum },
            ],
            duration: None,
        },
        "trigger.attached_artifact_copy_name_group_win",
        "trigger.attached_artifact_copy_name_group_win",
    )
}

#[cfg(test)]
#[path = "attached_upkeep_copy_win_tests.rs"]
pub(crate) mod tests;
