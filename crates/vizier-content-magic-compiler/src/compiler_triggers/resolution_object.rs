use crate::{
    AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate, TriggerControllerScope,
    TriggerEffect, TriggerPlayer,
};

pub(crate) fn sacrifice_land_conditional_damage(
    subtype: String,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        super::step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            None,
            Some(crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
                controller: TriggerPlayer::AbilityController,
                chooser: crate::ResolutionSacrificeChooser::Controller,
                exclude_source: false,
                source_only: false,
                minimum: 1,
                effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
            }),
            EffectSpec::Conditional {
                condition: crate::EffectCondition::ResolutionObjectHasSubtype(subtype),
                effect: Box::new(EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount,
                    },
                }),
                otherwise: None,
            },
        ),
        "trigger.upkeep_sacrifice_permanent_conditional_subtype_effect",
        "trigger.resolution_sacrifice_object_condition",
    )
}
