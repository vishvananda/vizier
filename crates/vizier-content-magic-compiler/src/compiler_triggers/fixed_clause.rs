//! Typed constructors for linked-exile return and upkeep payment.
use super::{
    AbilityAst, EffectRecipient, EffectSpec, ManaCostExpr, PermanentType,
    ResolutionPaymentCostSpec, ResolutionPaymentSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerPlayer, TriggerStep, step_trigger_with_resolution_ast,
};

pub(crate) fn return_exiled_after_sacrificing_source() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
                recipient: EffectRecipient::Source,
                kind: crate::LinkedExileProcedureKind::SacrificeSourceAndReturn,
            }),
        ),
        "trigger.upkeep_may_sacrifice_source_and_return_linked_exiles",
        "trigger.upkeep_may_sacrifice_source_return_linked",
    )
}

pub(crate) fn upkeep_pay_or_opponent_chosen_land(
    cost: ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::Fixed(cost),
                payer: TriggerPlayer::AbilityController,
                effect_on: crate::ResolutionPaymentOutcome::Declined,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            }),
            Some(crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
                controller: TriggerPlayer::AbilityController,
                chooser: crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController,
                exclude_source: false,
                source_only: false,
                minimum: 1,
                effect_on: crate::ResolutionSacrificeOutcome::Always,
            }),
            EffectSpec::SetTapped {
                tapped: true,
                recipient: crate::EffectRecipient::Source,
            },
        ),
        "trigger.upkeep_pay_or_opponent_chosen_land_sacrifice",
        "trigger.resolution_payment_then_opponent_choice",
    )
}
